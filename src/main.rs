#![cfg_attr(windows, windows_subsystem = "windows")]
//! Glass Launcher – program entry: installer / uninstaller modes, `glass://` links, the single-instance lock, the window.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glass_launcher::installer::{self, Env};
use glass_launcher::paths::Paths;
use glass_launcher::{link, linfo, logger, lwarn, native, selfupdate};

#[cfg(feature = "pocket")]
mod web;

const POCKET: bool = cfg!(feature = "pocket");

fn error_box(title: &str, msg: &str) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND};
        let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        MessageBoxW(std::ptr::null_mut(), w(msg).as_ptr(), w(title).as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
    }
    #[cfg(not(windows))]
    {
        eprintln!("{title}: {msg}");
        let _ = rfd::MessageDialog::new().set_title(title).set_description(msg).set_level(rfd::MessageLevel::Error).show();
    }
}

fn crash_log(msg: &str) {
    let line = format!("[{}] {msg}\n", chrono::Local::now().to_rfc3339());
    for f in [logger::file_path(), std::env::temp_dir().join("glass-launcher-crash.log")] {
        if f.as_os_str().is_empty() {
            continue;
        }
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(mut h) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
            use std::io::Write;
            if h.write_all(line.as_bytes()).is_ok() {
                return;
            }
        }
    }
}

/// Installer, updater and uninstaller. Returns true when this start was one of them.
fn setup_modes(args: &[String], exe: &Path) -> bool {
    if POCKET {
        return false;
    }
    let has = |a: &str| args.iter().any(|x| x == a);
    let quiet = has("--quiet");
    let fail = |e: String| {
        if quiet {
            std::process::exit(1);
        }
        error_box("Glass Launcher", &e);
    };
    if has("--uninstall") {
        if let Err(e) = installer::start_uninstaller(exe, quiet) {
            fail(e.to_string());
        }
        return true;
    }
    if let Some(dir) = args.iter().position(|a| a == "--uninstall-from").and_then(|i| args.get(i + 1)).map(PathBuf::from) {
        let res = if quiet { installer::uninstall(&Env::system(), &dir, false).map_err(|e| e.to_string()) } else { native::setup::run_uninstall(dir) };
        installer::remove_own_copy_later();
        if let Err(e) = res {
            fail(e);
        }
        return true;
    }
    // a downloaded exe that is not an installed copy → installer / updater / repair window (a Windows feature; on Linux and
    // macOS the program simply runs where it is)
    if (cfg!(windows) && installer::is_setup_mode(exe)) || std::env::var_os("GLASS_SETUP_PREVIEW").is_some() {
        if let Err(e) = native::setup::run_setup(exe.to_path_buf()) {
            fail(format!("Cannot open the window: {e}"));
        }
        return true;
    }
    false
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    // a start through a glass:// link: nothing else on the command line counts
    let url = link::from_args(&args);
    if url.is_some() {
        args.truncate(1);
    }
    let has = |a: &str| args.iter().any(|x| x == a);
    let exe = selfupdate::installed_exe().unwrap_or_default();
    if setup_modes(&args, &exe) {
        return;
    }
    // after an update the previous process is still shutting down for a moment (the single-instance lock is waited for below)
    let handoff = has("--updated") || has("--moved-from");
    if handoff {
        std::thread::sleep(std::time::Duration::from_millis(if POCKET { 500 } else { 100 }));
    }
    if let Some(d) = exe.parent() {
        selfupdate::cleanup_old(d);
    }
    if !POCKET {
        let exe = exe.clone();
        // disk and registry only – no reason to hold up the window
        std::thread::spawn(move || installer::refresh_install_info(&Env::system(), &exe));
    }
    let paths = Arc::new(Paths::detect());
    if let Err(e) = paths.ensure() {
        crash_log(&format!("No access to the data folder: {e}"));
        error_box("Glass Launcher", &format!("Cannot write to the folder:\n{}\n\nPlace the launcher somewhere you have write access (e.g. Desktop or Documents) and do not run it from inside a ZIP archive preview.\n\n{e}", paths.data.display()));
        return;
    }

    // only one launcher per data folder: a second start hands its link over (or just brings the window to the front)
    let lock_file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(paths.data.join(".lock")).ok();
    if let Some(f) = &lock_file {
        let mut locked = f.try_lock().is_ok();
        for _ in 0..if handoff { 200 } else { 0 } {
            if locked {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            locked = f.try_lock().is_ok();
        }
        if !locked {
            if !link::send(&paths.data, url.as_deref().filter(|u| !u.is_empty()).unwrap_or("glass://")) {
                error_box("Glass Launcher", "The launcher is already running.");
            }
            return;
        }
    }

    logger::init(&paths.logs.join("launcher.log"));
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("panic: {info}");
        crash_log(&msg);
        error_box("Glass Launcher – error", &msg);
    }));

    // after "move the launcher": the old folder is removed once the previous process has exited
    if let (Some(i), true) = (args.iter().position(|a| a == "--moved-from"), has("--delete-old")) {
        if let Some(old) = args.get(i + 1).map(PathBuf::from) {
            let new = paths.root.clone();
            std::thread::spawn(move || {
                for attempt in 1..=30 {
                    match installer::remove_old_folder(&old, &new) {
                        Ok(()) => {
                            linfo!("✓ Old launcher folder removed: {}", old.display());
                            return;
                        }
                        Err(e) if attempt == 30 => lwarn!("{e}"),
                        Err(_) => std::thread::sleep(std::time::Duration::from_millis(1000)),
                    }
                }
            });
        }
    }

    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build().expect("tokio");
    // the Pocket edition still carries the legacy web interface (`--web` / GLASS_UI=web)
    #[cfg(feature = "pocket")]
    if has("--web") || std::env::var("GLASS_UI").as_deref() == Ok("web") {
        web::run(paths, rt);
        return;
    }
    if let Err(e) = native::run(paths, rt, url.as_deref().and_then(link::parse_msg)) {
        crash_log(&format!("native interface: {e}"));
        error_box("Glass Launcher", &e);
    }
}
