//! Installer / updater / repair / move of the launcher folder in a temporary folder; the registry part uses its own test key.
use std::path::{Path, PathBuf};

use glass_launcher::installer::*;
use tempfile::TempDir;

const BOTH: Choices = Choices { desktop: true, start_menu: true };

struct Fx {
    _root: TempDir,
    env: Env,
    downloaded_exe: PathBuf,
}

fn fx() -> Fx {
    let root = tempfile::tempdir().unwrap();
    let lad = root.path().join("Local");
    std::fs::create_dir_all(&lad).unwrap();
    let dl = root.path().join("Downloads");
    std::fs::create_dir_all(&dl).unwrap();
    let exe = dl.join("GlassLauncher.exe");
    std::fs::write(&exe, b"MZ-THIS-VERSION").unwrap();
    Fx { env: Env { local_app_data: lad, ..Default::default() }, downloaded_exe: exe, _root: root }
}

fn write_installed(dir: &Path, version: &str) {
    std::fs::create_dir_all(dir.join("data/instances/x")).unwrap();
    std::fs::write(dir.join(EXE_NAME), b"MZ-OLD").unwrap();
    std::fs::write(dir.join("data/config.json"), b"{\"keep\":true}").unwrap();
    std::fs::write(dir.join("data/instances/x/mods.txt"), b"mods").unwrap();
    std::fs::write(dir.join(INFO_FILE), format!("{{\"version\":\"{version}\",\"path\":\"x\"}}")).unwrap();
}

#[test]
fn setup_mode_only_for_exe_without_data_or_install_info() {
    let f = fx();
    assert!(is_setup_mode(&f.downloaded_exe), "a freshly downloaded exe starts the installer");
    std::fs::create_dir_all(f.downloaded_exe.parent().unwrap().join("data")).unwrap();
    assert!(!is_setup_mode(&f.downloaded_exe), "existing portable users (data/ next to the exe) keep working");
    let d2 = f._root.path().join("Inst");
    std::fs::create_dir_all(&d2).unwrap();
    std::fs::write(d2.join(EXE_NAME), b"x").unwrap();
    assert!(is_setup_mode(&d2.join(EXE_NAME)));
    write_info(&d2, "1.0.0").unwrap();
    assert!(!is_setup_mode(&d2.join(EXE_NAME)), "an installed copy runs as the launcher");
}

#[test]
fn state_install_update_repair_newer() {
    let f = fx();
    let cur = env!("CARGO_PKG_VERSION");
    assert_eq!(setup_state(&f.env).mode, Mode::Install);
    assert_eq!(setup_state(&f.env).dir, f.env.default_dir().to_string_lossy());
    write_installed(&f.env.default_dir(), "0.0.1");
    let s = setup_state(&f.env);
    assert_eq!((s.mode, s.installed.as_deref(), s.has_data), (Mode::Update, Some("0.0.1"), true));
    write_info(&f.env.default_dir(), cur).unwrap();
    assert_eq!(setup_state(&f.env).mode, Mode::Repair);
    write_info(&f.env.default_dir(), "999.0.0").unwrap();
    assert_eq!(setup_state(&f.env).mode, Mode::Newer);
}

#[test]
fn install_into_default_creates_exe_info_and_no_pointer() {
    let f = fx();
    let out = perform(&f.env, &f.downloaded_exe, &f.env.default_dir(), BOTH).unwrap();
    let dir = f.env.default_dir();
    assert_eq!(std::fs::read(dir.join(EXE_NAME)).unwrap(), b"MZ-THIS-VERSION");
    assert_eq!(read_info(&dir).unwrap().version, env!("CARGO_PKG_VERSION"));
    assert!(!f.env.pointer().exists(), "the default folder is found without a pointer");
    assert!(out.warning.is_none());
    assert_eq!(setup_state(&f.env).mode, Mode::Repair);
}

#[test]
fn install_into_custom_dir_is_remembered() {
    let f = fx();
    let dir = f._root.path().join("Games").join("Glass");
    perform(&f.env, &f.downloaded_exe, &dir, BOTH).unwrap();
    assert!(dir.join(EXE_NAME).is_file());
    let loc = locate(&f.env).unwrap();
    assert_eq!(loc.dir, dir);
    assert_eq!(loc.version, env!("CARGO_PKG_VERSION"));
}

#[test]
fn update_and_repair_keep_player_data() {
    let f = fx();
    let dir = f.env.default_dir();
    write_installed(&dir, "0.0.1");
    perform(&f.env, &f.downloaded_exe, &dir, BOTH).unwrap();
    assert_eq!(std::fs::read(dir.join(EXE_NAME)).unwrap(), b"MZ-THIS-VERSION");
    assert_eq!(std::fs::read(dir.join("data/config.json")).unwrap(), b"{\"keep\":true}");
    assert_eq!(std::fs::read(dir.join("data/instances/x/mods.txt")).unwrap(), b"mods");
    assert!(!dir.join("GlassLauncher.exe.new").exists());
    // repair = same thing again
    std::fs::write(dir.join(EXE_NAME), b"BROKEN").unwrap();
    perform(&f.env, &f.downloaded_exe, &dir, BOTH).unwrap();
    assert_eq!(std::fs::read(dir.join(EXE_NAME)).unwrap(), b"MZ-THIS-VERSION");
}

#[test]
fn rejects_bad_folders_and_does_not_mix_with_foreign_files() {
    let f = fx();
    assert!(perform(&f.env, &f.downloaded_exe, Path::new("relative/dir"), BOTH).is_err());
    assert!(perform(&f.env, &f.downloaded_exe, Path::new("C:\\Program Files\\Glass"), BOTH).is_err() || cfg!(not(windows)));
    // an existing non-empty folder that is not ours → files go to a subfolder
    let docs = f._root.path().join("Documents");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(docs.join("thesis.docx"), b"important").unwrap();
    let out = perform(&f.env, &f.downloaded_exe, &docs, BOTH).unwrap();
    assert_eq!(PathBuf::from(&out.dir), docs.join("GlassLauncher"));
    assert!(!docs.join(EXE_NAME).exists());
    assert_eq!(std::fs::read(docs.join("thesis.docx")).unwrap(), b"important");
}

#[test]
fn move_copies_verified_and_skips_foreign_files() {
    let f = fx();
    // the launcher lives on a "Desktop" next to unrelated files
    let desk = f._root.path().join("Desktop");
    write_installed(&desk, "1.0.0");
    std::fs::write(desk.join("holiday.jpg"), b"photo").unwrap();
    std::fs::create_dir_all(desk.join("data/webview2")).unwrap();
    std::fs::write(desk.join("data/webview2/cache"), b"junk").unwrap();
    let dst = f._root.path().join("New");
    let n = copy_launcher_folder(&desk, &dst, &|_, _| {}, &|| false).unwrap();
    assert!(n >= 4);
    assert_eq!(std::fs::read(dst.join("data/instances/x/mods.txt")).unwrap(), b"mods");
    assert!(!dst.join("holiday.jpg").exists(), "foreign files are never copied");
    assert!(!dst.join("data/webview2").exists(), "the rebuilt WebView2 profile is not copied");
    // nested targets are refused
    assert!(copy_launcher_folder(&desk, &desk.join("sub"), &|_, _| {}, &|| false).is_err());
    assert!(copy_launcher_folder(&desk.join("data"), &desk, &|_, _| {}, &|| false).is_err());
}

#[test]
fn cancelled_move_removes_the_partial_copy() {
    let f = fx();
    let src = f._root.path().join("Src");
    write_installed(&src, "1.0.0");
    let dst = f._root.path().join("Dst");
    let r = copy_launcher_folder(&src, &dst, &|_, _| {}, &|| true);
    assert!(r.is_err());
    assert!(!dst.exists());
    assert!(src.join("data/config.json").exists());
}

#[test]
fn removing_the_old_folder_only_deletes_launcher_files() {
    let f = fx();
    let desk = f._root.path().join("Desktop");
    write_installed(&desk, "1.0.0");
    std::fs::write(desk.join("holiday.jpg"), b"photo").unwrap();
    let new = f._root.path().join("New");
    std::fs::create_dir_all(&new).unwrap();
    remove_old_folder(&desk, &new).unwrap();
    assert!(!desk.join("data").exists() && !desk.join(EXE_NAME).exists() && !desk.join(INFO_FILE).exists());
    assert_eq!(std::fs::read(desk.join("holiday.jpg")).unwrap(), b"photo", "foreign files stay, so does their folder");
    // a dedicated folder disappears entirely
    let own = f._root.path().join("Own");
    write_installed(&own, "1.0.0");
    remove_old_folder(&own, &new).unwrap();
    assert!(!own.exists());
    // overlapping / non-launcher folders are refused
    assert!(remove_old_folder(&new, &new.join("x")).is_err());
    assert!(remove_old_folder(f._root.path(), &new).is_err());
}

#[test]
fn installed_launcher_refreshes_its_info_after_a_self_update() {
    let f = fx();
    let dir = f._root.path().join("Custom");
    write_installed(&dir, "0.0.1");
    refresh_install_info(&f.env, &dir.join(EXE_NAME));
    assert_eq!(read_info(&dir).unwrap().version, env!("CARGO_PKG_VERSION"));
    assert_eq!(std::fs::read_to_string(f.env.pointer()).unwrap(), dir.to_string_lossy());
}

#[test]
fn a_running_launcher_is_neither_replaced_nor_uninstalled() {
    let f = fx();
    let dir = f.env.default_dir();
    write_installed(&dir, "0.0.1");
    let lock = std::fs::File::create(dir.join("data/.lock")).unwrap();
    assert!(!is_running(&dir), "a left-over lock file means nothing");
    lock.lock().unwrap();
    assert!(is_running(&dir));
    assert!(perform(&f.env, &f.downloaded_exe, &dir, BOTH).is_err());
    assert!(uninstall(&f.env, &dir, true).is_err());
    assert_eq!(std::fs::read(dir.join(EXE_NAME)).unwrap(), b"MZ-OLD");
    assert!(dir.join("data/config.json").exists());
}

#[test]
fn uninstall_keeps_player_data_unless_asked() {
    let f = fx();
    let dir = f._root.path().join("Games").join("Glass");
    perform(&f.env, &f.downloaded_exe, &dir, BOTH).unwrap();
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("data/config.json"), b"mine").unwrap();
    std::fs::write(dir.join("notes.txt"), b"not ours").unwrap();
    uninstall(&f.env, &dir, false).unwrap();
    assert!(!dir.join(EXE_NAME).exists() && !dir.join(INFO_FILE).exists() && !f.env.pointer().exists());
    assert_eq!(std::fs::read(dir.join("data/config.json")).unwrap(), b"mine");
    // installing again finds the data, and the second time it goes away on request – foreign files never do
    perform(&f.env, &f.downloaded_exe, &dir, BOTH).unwrap();
    uninstall(&f.env, &dir, true).unwrap();
    assert!(!dir.join("data").exists());
    assert_eq!(std::fs::read(dir.join("notes.txt")).unwrap(), b"not ours");
    assert!(uninstall(&f.env, &dir, true).is_err(), "a folder without an installed launcher is refused");
}

#[cfg(windows)]
#[test]
fn windows_integration_is_created_and_removed() {
    let f = fx();
    let root = format!("Software\\GlassLauncherTest-{}", std::process::id());
    let (desktop, start) = (f._root.path().join("Desk ż"), f._root.path().join("Start"));
    let env = Env { desktop: Some(desktop.clone()), start_menu: Some(start.clone()), registry: Some(root.clone()), ..f.env.clone() };
    let query = |key: String| std::process::Command::new("reg").args(["query", &format!("HKCU\\{key}"), "/s"]).output().unwrap();

    let dir = f._root.path().join("Glass Install");
    let out = perform(&env, &f.downloaded_exe, &dir, BOTH).unwrap();
    assert_eq!(out.warning, None);
    let links = [desktop.join(SHORTCUT_NAME), start.join(SHORTCUT_NAME)];
    assert!(links.iter().all(|l| std::fs::read(l).is_ok_and(|b| b.starts_with(&[0x4c, 0, 0, 0]))), "real .lnk files");
    let exe = dir.join(EXE_NAME);
    assert_eq!(registered_exe(&env), Some(exe.clone()));
    let text = String::from_utf8_lossy(&query(protocol_key(&root)).stdout).to_string();
    assert!(text.contains("URL Protocol") && text.contains("--url \"%1\""), "{text}");
    let text = String::from_utf8_lossy(&query(uninstall_key(&root)).stdout).to_string();
    assert!(text.contains(env!("CARGO_PKG_VERSION")) && text.contains("--uninstall --quiet"), "{text}");

    // a second working copy does not steal the links; once the first is gone it takes them over
    let other = f._root.path().join("Other");
    write_installed(&other, env!("CARGO_PKG_VERSION"));
    refresh_install_info(&env, &other.join(EXE_NAME));
    assert_eq!(registered_exe(&env), Some(exe));
    std::fs::remove_file(dir.join(EXE_NAME)).unwrap();
    refresh_install_info(&env, &other.join(EXE_NAME));
    assert_eq!(registered_exe(&env), Some(other.join(EXE_NAME)));

    uninstall(&env, &other, false).unwrap();
    assert_eq!(registered_exe(&env), None);
    assert!(!query(uninstall_key(&root)).status.success());
    assert!(links.iter().all(|l| !l.exists()));
    let _ = std::process::Command::new("reg").args(["delete", &format!("HKCU\\{root}"), "/f"]).output();
}
