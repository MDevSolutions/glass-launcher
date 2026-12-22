//! Install / update / repair of the launcher and moving its folder.
//!
//! The release is a single `GlassLauncher.exe`. When it is started from a place that is not an installed copy
//! (e.g. from Downloads) it shows a small setup window instead of the launcher:
//! * nothing installed yet → install into the default folder (or a folder the player picks),
//! * an older copy is installed → update,
//! * the same version is installed → repair,
//! * a newer copy is installed → offer to just start it (or reinstall this older version).
//!
//! "Install" = create the folder, copy the exe, write `install.json` next to it, remember the location in a small
//! pointer file, create the shortcuts, register `glass://` links and the entry in Windows' list of installed apps (all per
//! user, no administrator rights). Player data (`data/`) is never touched by install/update/repair, and the uninstaller only
//! deletes it when asked to.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{Error, Result};
use crate::selfupdate::parse_version;

/// File name of the program in its folder. The Pocket edition has its own name, so both can live side by side.
pub const EXE_NAME: &str = if cfg!(all(windows, feature = "pocket")) { "GlassLauncher-Pocket.exe" } else { "GlassLauncher.exe" };
pub const INFO_FILE: &str = "install.json";
/// Top-level entries that belong to the launcher (everything else in its folder is not ours).
const OWNED_TOP: [&str; 7] = ["GlassLauncher.exe", "GlassLauncher-Pocket.exe", "WebView2Loader.dll", "README.txt", "CZYTAJ.txt", "install.json", "data"];
pub const SHORTCUT_NAME: &str = "Glass Launcher.lnk";

/// Where the OS-specific bits live. Injectable so tests do not touch the real profile, desktop or registry.
#[derive(Clone, Debug, Default)]
pub struct Env {
    /// `%LOCALAPPDATA%` – parent of the default install folder and home of the location pointer file.
    pub local_app_data: PathBuf,
    /// The player's desktop and Start menu folders (None = no shortcuts there).
    pub desktop: Option<PathBuf>,
    pub start_menu: Option<PathBuf>,
    /// Key under HKEY_CURRENT_USER that plays the role of `Software` (None = nothing is registered).
    pub registry: Option<String>,
}

impl Env {
    pub fn system() -> Env {
        let lad = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
            .unwrap_or_else(|| PathBuf::from("."));
        let pocket = cfg!(feature = "pocket");
        #[cfg(windows)]
        let (desktop, start_menu) = (win::known_folder(&win::FOLDERID_Desktop), win::known_folder(&win::FOLDERID_Programs));
        #[cfg(not(windows))]
        let (desktop, start_menu) = (None, None);
        // the portable edition leaves no traces outside its folder (except a desktop shortcut after "move the launcher")
        Env { local_app_data: lad, desktop, start_menu: start_menu.filter(|_| !pocket), registry: (cfg!(windows) && !pocket).then(|| "Software".to_string()) }
    }
    pub fn default_dir(&self) -> PathBuf {
        self.local_app_data.join("GlassLauncher")
    }
    /// A tiny file remembering where the launcher was installed when it is not in the default folder.
    pub fn pointer(&self) -> PathBuf {
        self.local_app_data.join("GlassLauncher.location")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct InstallInfo {
    pub version: String,
    pub path: String,
}

/// An installed copy found on this computer.
#[derive(Clone, Debug)]
pub struct Installed {
    pub dir: PathBuf,
    pub version: String,
}

pub fn read_info(dir: &Path) -> Option<InstallInfo> {
    serde_json::from_slice(&std::fs::read(dir.join(INFO_FILE)).ok()?).ok()
}

/// Finds an installed copy: the location pointer first, then the default folder.
pub fn locate(env: &Env) -> Option<Installed> {
    let mut candidates = vec![];
    if let Ok(p) = std::fs::read_to_string(env.pointer()) {
        let p = p.trim();
        if !p.is_empty() {
            candidates.push(PathBuf::from(p));
        }
    }
    candidates.push(env.default_dir());
    for dir in candidates {
        if dir.join(EXE_NAME).is_file() {
            let version = read_info(&dir).map(|i| i.version).unwrap_or_default();
            return Some(Installed { dir, version });
        }
    }
    None
}

/// Is this exe an installed/portable launcher (→ run normally) or a freshly downloaded setup (→ show the installer)?
/// A launcher is recognised by `install.json` or a `data` folder next to it (existing portable users keep working).
pub fn is_setup_mode(exe: &Path) -> bool {
    if std::env::var_os("GLASS_FORCE_SETUP").is_some() {
        return true;
    }
    if std::env::var_os("GLASS_PORTABLE_ROOT").is_some() {
        return false;
    }
    let Some(dir) = exe.parent() else { return false };
    !(dir.join(INFO_FILE).is_file() || dir.join("data").is_dir())
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Install,
    Update,
    Repair,
    /// An installed copy is newer than this exe.
    Newer,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    pub mode: Mode,
    pub current: String,
    pub installed: Option<String>,
    pub dir: String,
    pub default_dir: String,
    pub has_data: bool,
}

pub fn setup_state(env: &Env) -> SetupState {
    let current = env!("CARGO_PKG_VERSION").to_string();
    match locate(env) {
        None => SetupState { mode: Mode::Install, current, installed: None, dir: env.default_dir().to_string_lossy().into(), default_dir: env.default_dir().to_string_lossy().into(), has_data: false },
        Some(i) => {
            let mode = match (parse_version(&current), parse_version(&i.version)) {
                (Some(c), Some(v)) if c > v => Mode::Update,
                (Some(c), Some(v)) if c < v => Mode::Newer,
                (Some(_), Some(_)) => Mode::Repair,
                _ => Mode::Update, // unknown installed version (e.g. a manually copied exe) → refresh it
            };
            SetupState { mode, current, installed: Some(i.version.clone()).filter(|v| !v.is_empty()), has_data: i.dir.join("data").is_dir(), dir: i.dir.to_string_lossy().into(), default_dir: env.default_dir().to_string_lossy().into() }
        }
    }
}

/// Validates a folder chosen for the installation.
pub fn validate_dir(dir: &Path) -> Result<()> {
    if !dir.is_absolute() {
        return Err(Error::msg("Choose a full folder path (for example C:\\Games\\GlassLauncher)."));
    }
    if dir.parent().is_none() {
        return Err(Error::msg("Do not install into a drive root – choose a folder (for example C:\\Games\\GlassLauncher)."));
    }
    let s = dir.to_string_lossy().to_lowercase();
    if s.contains("\\program files") || s.contains("\\windows\\") || s.ends_with("\\windows") {
        return Err(Error::msg("This folder needs administrator rights. Choose a folder you can write to, for example one inside your user profile."));
    }
    if dir.exists() && !dir.is_dir() {
        return Err(Error::msg("The chosen path is a file, not a folder."));
    }
    // a non-empty folder that is not a launcher folder is almost certainly a mistake: a subfolder is created for it
    Ok(())
}

/// Resolves the folder files are really written to: if the player picked an existing non-empty folder that is not
/// a launcher folder, a `GlassLauncher` subfolder is used so nothing gets mixed with their files.
pub fn effective_dir(dir: &Path) -> PathBuf {
    let is_launcher = dir.join(EXE_NAME).is_file() || dir.join(INFO_FILE).is_file() || dir.join("data").is_dir();
    let non_empty = std::fs::read_dir(dir).map(|mut r| r.next().is_some()).unwrap_or(false);
    let named = dir.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("GlassLauncher")).unwrap_or(false);
    if non_empty && !is_launcher && !named {
        dir.join("GlassLauncher")
    } else {
        dir.to_path_buf()
    }
}

fn sibling(p: &Path, ext: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(ext);
    PathBuf::from(s)
}

/// Copies `src_exe` to `dir/GlassLauncher.exe` reversibly (stage as `.new`, old one becomes `.old`; rolled back on error).
fn place_exe(src_exe: &Path, dir: &Path) -> Result<PathBuf> {
    let dest = dir.join(EXE_NAME);
    if same_file(src_exe, &dest) {
        return Ok(dest); // started from the installed copy itself – nothing to copy
    }
    let (tmp, old) = (sibling(&dest, ".new"), sibling(&dest, ".old"));
    std::fs::copy(src_exe, &tmp).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::msg(format!("Cannot write to {} ({e}). Pick a folder you have write access to.", dir.display()))
    })?;
    let _ = std::fs::remove_file(&old);
    let had = dest.exists();
    let step: std::io::Result<()> = (|| {
        if had {
            std::fs::rename(&dest, &old)?;
        }
        std::fs::rename(&tmp, &dest)
    })();
    if let Err(e) = step {
        if had && !dest.exists() {
            let _ = std::fs::rename(&old, &dest);
        }
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::msg(format!("Could not replace the installed launcher (is it running? close it and try again): {e}")));
    }
    let _ = std::fs::remove_file(&old); // fails harmlessly while the old exe is still running; cleaned up at next start
    Ok(dest)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

pub fn write_info(dir: &Path, version: &str) -> std::io::Result<()> {
    std::fs::write(dir.join(INFO_FILE), serde_json::to_vec_pretty(&json!({"version": version, "path": dir.to_string_lossy()}))?)
}

/// Remembers the install location (pointer file) – skipped for the default folder, which is found without it.
pub fn write_pointer(env: &Env, dir: &Path) {
    if dir == env.default_dir() {
        let _ = std::fs::remove_file(env.pointer());
    } else {
        let _ = std::fs::create_dir_all(&env.local_app_data);
        let _ = std::fs::write(env.pointer(), dir.to_string_lossy().as_bytes());
    }
}

#[cfg(windows)]
mod win {
    use std::path::{Path, PathBuf};

    use windows::core::{Interface, GUID, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    pub use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Programs};
    use windows::Win32::UI::Shell::{IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT};
    use windows_sys::Win32::System::Registry::*;

    pub fn known_folder(id: &GUID) -> Option<PathBuf> {
        // SAFETY: the returned string is owned by us and freed with CoTaskMemFree, as documented
        unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.as_ptr() as _));
            s.map(PathBuf::from)
        }
    }

    /// Writes a `.lnk`. Runs on its own thread so the COM apartment of the caller does not matter.
    pub fn write_link(lnk: &Path, exe: &Path, args: &str, desc: &str) -> Result<(), String> {
        let (lnk, exe, args, desc) = (lnk.to_path_buf(), exe.to_path_buf(), args.to_string(), desc.to_string());
        std::thread::spawn(move || {
            let make = || -> windows::core::Result<()> {
                // SAFETY: plain COM calls on interfaces created here; all strings outlive the calls
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                    l.SetPath(&HSTRING::from(exe.as_path()))?;
                    l.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(Path::new(""))))?;
                    l.SetIconLocation(&HSTRING::from(exe.as_path()), 0)?;
                    if !args.is_empty() {
                        l.SetArguments(&HSTRING::from(args.as_str()))?;
                    }
                    l.SetDescription(&HSTRING::from(desc.as_str()))?;
                    l.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_path()), true)
                }
            };
            make().map_err(|e| e.message().to_string())
        })
        .join()
        .unwrap_or_else(|_| Err("internal error".into()))
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub enum Val<'a> {
        S(&'a str),
        D(u32),
    }

    /// Creates `HKCU\key` and sets its values ("" = the default value).
    pub fn reg_set(key: &str, values: &[(&str, Val)]) -> Result<(), String> {
        let err = |c: u32| std::io::Error::from_raw_os_error(c as i32).to_string();
        // SAFETY: buffers and sizes match; the key handle is closed below
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            let r = RegCreateKeyExW(HKEY_CURRENT_USER, wide(key).as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, std::ptr::null(), &mut h, std::ptr::null_mut());
            if r != 0 {
                return Err(err(r));
            }
            let mut res = Ok(());
            for (name, v) in values {
                let name = wide(name);
                let r = match v {
                    Val::S(s) => {
                        let w = wide(s);
                        RegSetValueExW(h, name.as_ptr(), 0, REG_SZ, w.as_ptr().cast(), (w.len() * 2) as u32)
                    }
                    Val::D(d) => RegSetValueExW(h, name.as_ptr(), 0, REG_DWORD, (d as *const u32).cast(), 4),
                };
                if r != 0 {
                    res = Err(err(r));
                }
            }
            RegCloseKey(h);
            res
        }
    }

    pub fn reg_get(key: &str, name: &str) -> Option<String> {
        let mut buf = [0u16; 2048];
        let mut len = std::mem::size_of_val(&buf) as u32;
        // SAFETY: `len` is the size of `buf` in bytes; RegGetValueW always terminates the string
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        (r == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    }

    pub fn reg_delete(key: &str) {
        // SAFETY: valid NUL-terminated key name
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) };
    }
}

/// `HKCU` keys of the `glass://` protocol and of the entry in "Installed apps".
pub fn protocol_key(registry: &str) -> String {
    format!("{registry}\\Classes\\{}", crate::link::SCHEME)
}
pub fn uninstall_key(registry: &str) -> String {
    format!("{registry}\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\GlassLauncher")
}

/// Command Windows runs for a `glass://` link.
fn link_command(exe: &Path) -> String {
    format!("\"{}\" --url \"%1\"", exe.display())
}

/// Program that currently handles `glass://` links for this user.
pub fn registered_exe(env: &Env) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let cmd = win::reg_get(&format!("{}\\shell\\open\\command", protocol_key(env.registry.as_deref()?)), "")?;
        Some(PathBuf::from(cmd.trim_start().strip_prefix('"')?.split('"').next()?))
    }
    #[cfg(not(windows))]
    {
        let _ = env;
        None
    }
}

/// Registers `glass://` links and the entry in "Installed apps" for the copy in `dir`.
pub fn register(env: &Env, dir: &Path) -> Result<()> {
    #[cfg(windows)]
    if let Some(root) = &env.registry {
        use win::Val::{D, S};
        let exe = dir.join(EXE_NAME);
        let (exe_s, dir_s) = (exe.to_string_lossy(), dir.to_string_lossy());
        let icon = format!("{exe_s},0");
        let proto = protocol_key(root);
        let size_kb = std::fs::metadata(&exe).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
        let date = chrono::Local::now().format("%Y%m%d").to_string();
        let steps = [
            win::reg_set(&proto, &[("", S("URL:Glass Launcher")), ("URL Protocol", S(""))]),
            win::reg_set(&format!("{proto}\\DefaultIcon"), &[("", S(&icon))]),
            win::reg_set(&format!("{proto}\\shell\\open\\command"), &[("", S(&link_command(&exe)))]),
            win::reg_set(
                &uninstall_key(root),
                &[
                    ("DisplayName", S("Glass Launcher")),
                    ("DisplayVersion", S(env!("CARGO_PKG_VERSION"))),
                    ("Publisher", S("MDevSolutions")),
                    ("DisplayIcon", S(&icon)),
                    ("InstallLocation", S(&dir_s)),
                    ("InstallDate", S(&date)),
                    ("UninstallString", S(&format!("\"{exe_s}\" --uninstall"))),
                    ("QuietUninstallString", S(&format!("\"{exe_s}\" --uninstall --quiet"))),
                    ("URLInfoAbout", S("https://github.com/MDevSolutions/glass-launcher")),
                    ("EstimatedSize", D(size_kb)),
                    ("NoModify", D(1)),
                    ("NoRepair", D(1)),
                ],
            ),
        ];
        for s in steps {
            s.map_err(|e| Error::msg(format!("Could not register the launcher in Windows: {e}")))?;
        }
        if root == "Software" {
            // SAFETY: a documented notification without pointers: Explorer re-reads the protocol handlers
            unsafe { windows_sys::Win32::UI::Shell::SHChangeNotify(0x0800_0000, 0, std::ptr::null(), std::ptr::null()) };
        }
    }
    #[cfg(not(windows))]
    let _ = (env, dir);
    Ok(())
}

/// Creates or refreshes a shortcut in `folder` (Windows only).
pub fn create_shortcut(folder: &Path, exe: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let _ = std::fs::create_dir_all(folder);
        win::write_link(&folder.join(SHORTCUT_NAME), exe, "", "Glass Launcher").map_err(|e| Error::msg(format!("Could not create the shortcut: {e}")))?;
    }
    #[cfg(not(windows))]
    let _ = (folder, exe);
    Ok(())
}

pub fn downloads_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return win::known_folder(&win::FOLDERID_Downloads);
    #[cfg(not(windows))]
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads"))
}

pub fn desktop_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return win::known_folder(&win::FOLDERID_Desktop);
    #[cfg(not(windows))]
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Desktop"))
}

/// A shortcut that starts one instance (see `link::play_args`). Returns the created file.
pub fn create_play_shortcut(folder: &Path, exe: &Path, name: &str, args: &[String]) -> Result<PathBuf> {
    let clean: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
    let clean = clean.trim().trim_end_matches('.');
    // a quote cannot be passed inside quotes and never appears in ids, addresses or world folders on Windows
    let quoted: Vec<String> = args.iter().map(|a| format!("\"{}\"", a.replace('"', "").trim_end_matches('\\'))).collect();
    #[cfg(windows)]
    {
        let f = folder.join(format!("{clean}.lnk"));
        win::write_link(&f, exe, &quoted.join(" "), &format!("Minecraft – {name}")).map_err(|e| Error::msg(format!("Could not create the shortcut: {e}")))?;
        Ok(f)
    }
    #[cfg(not(windows))]
    {
        let _ = (folder, exe, clean, quoted);
        Err(Error::msg("Shortcuts are only available on Windows."))
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub exe: String,
    pub dir: String,
    /// A shortcut or the registration failed (the install itself succeeded).
    pub warning: Option<String>,
}

/// What the player ticked in the installer.
#[derive(Clone, Copy, Debug)]
pub struct Choices {
    pub desktop: bool,
    pub start_menu: bool,
}

/// Is the launcher in `dir` open right now? (It holds a lock on `data/.lock` for as long as it runs.)
pub fn is_running(dir: &Path) -> bool {
    match std::fs::OpenOptions::new().write(true).open(dir.join("data").join(".lock")) {
        Ok(f) => matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
        Err(_) => false,
    }
}

const CLOSE_FIRST: &str = "Glass Launcher is running. Close it and try again.";

/// Install / update / repair into `dir` (see the module docs). `src_exe` is the running setup exe.
pub fn perform(env: &Env, src_exe: &Path, dir: &Path, choices: Choices) -> Result<Outcome> {
    validate_dir(dir)?;
    let dir = effective_dir(dir);
    if is_running(&dir) {
        return Err(Error::msg(CLOSE_FIRST));
    }
    std::fs::create_dir_all(&dir).map_err(|e| Error::msg(format!("Cannot create the folder {}: {e}", dir.display())))?;
    let exe = place_exe(src_exe, &dir)?;
    write_info(&dir, env!("CARGO_PKG_VERSION")).map_err(|e| Error::msg(format!("Cannot write {INFO_FILE}: {e}")))?;
    write_pointer(env, &dir);
    let mut warnings = vec![];
    for folder in [env.desktop.as_ref().filter(|_| choices.desktop), env.start_menu.as_ref().filter(|_| choices.start_menu)].into_iter().flatten() {
        if let Err(e) = create_shortcut(folder, &exe) {
            warnings.push(e.to_string());
        }
    }
    if let Err(e) = register(env, &dir) {
        warnings.push(e.to_string());
    }
    Ok(Outcome { exe: exe.to_string_lossy().into(), dir: dir.to_string_lossy().into(), warning: (!warnings.is_empty()).then(|| warnings.join(" ")) })
}

/// Called by an installed launcher at start: keeps `install.json`, the pointer and the Windows registration in sync with
/// reality (after a self-update – also from versions that did not register anything – or after the folder was moved by hand).
pub fn refresh_install_info(env: &Env, exe: &Path) {
    let Some(dir) = exe.parent() else { return };
    let Some(info) = read_info(dir) else { return };
    let changed = info.version != env!("CARGO_PKG_VERSION") || Path::new(&info.path) != dir;
    if changed {
        let _ = write_info(dir, env!("CARGO_PKG_VERSION"));
        write_pointer(env, dir);
    }
    // another working copy that handles the links keeps them
    let handler = registered_exe(env);
    let foreign = handler.as_ref().is_some_and(|h| h.is_file() && !same_file(h, exe));
    if env.registry.is_some() && !foreign && (changed || handler.is_none_or(|h| h != dir.join(EXE_NAME))) {
        let _ = register(env, dir);
        if let Some(s) = &env.start_menu {
            let _ = create_shortcut(s, &dir.join(EXE_NAME));
        }
    }
}

// ----------------------------------------------------------------------------- uninstalling

/// Removes the launcher from `dir`: program files, shortcuts, `glass://` and the "Installed apps" entry. The player's `data`
/// stays unless `delete_data` is set; files that are not the launcher's own are never touched.
/// Must not run from the exe inside `dir` (Windows cannot delete a running program).
pub fn uninstall(env: &Env, dir: &Path, delete_data: bool) -> Result<()> {
    if dir.parent().is_none() || read_info(dir).is_none() {
        return Err(Error::msg("This folder does not contain an installed Glass Launcher."));
    }
    if is_running(dir) {
        return Err(Error::msg(CLOSE_FIRST));
    }
    let exe = dir.join(EXE_NAME);
    let ours = |p: Option<PathBuf>| p.is_none_or(|h| h == exe);
    let handler = registered_exe(env);
    // the process that started the uninstaller needs a moment to let go of its exe
    for attempt in 0.. {
        match std::fs::remove_file(&exe) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                if attempt >= 40 {
                    return Err(Error::msg(format!("Could not delete {}: {e}", exe.display())));
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            _ => break,
        }
    }
    if delete_data && dir.join("data").is_dir() {
        std::fs::remove_dir_all(dir.join("data")).map_err(|e| Error::msg(format!("Could not delete all player data in {}: {e}", dir.join("data").display())))?;
    }
    for name in OWNED_TOP.iter().filter(|n| !matches!(**n, "data" | "GlassLauncher-Pocket.exe")) {
        let _ = std::fs::remove_file(dir.join(name));
        let _ = std::fs::remove_file(sibling(&dir.join(name), ".old"));
        let _ = std::fs::remove_file(sibling(&dir.join(name), ".new"));
    }
    for folder in [&env.desktop, &env.start_menu].into_iter().flatten() {
        let _ = std::fs::remove_file(folder.join(SHORTCUT_NAME));
    }
    if std::fs::read_to_string(env.pointer()).is_ok_and(|p| Path::new(p.trim()) == dir) {
        let _ = std::fs::remove_file(env.pointer());
    }
    #[cfg(windows)]
    if let (Some(root), true) = (&env.registry, ours(handler)) {
        win::reg_delete(&protocol_key(root));
        win::reg_delete(&uninstall_key(root));
    }
    #[cfg(not(windows))]
    let _ = ours(handler);
    let _ = std::fs::remove_dir(dir); // succeeds only when empty
    Ok(())
}

/// Starts the uninstaller from a temporary copy, because a program cannot delete itself.
pub fn start_uninstaller(exe: &Path, quiet: bool) -> Result<()> {
    let dir = exe.parent().ok_or_else(|| Error::msg("Cannot determine the launcher folder."))?;
    let fail = |e: std::io::Error| Error::msg(format!("Could not start the uninstaller: {e}"));
    let tmp = std::env::temp_dir().join(format!("GlassLauncher-uninstall-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(fail)?;
    let copy = tmp.join("GlassLauncher-Uninstall.exe");
    std::fs::copy(exe, &copy).map_err(fail)?;
    let mut cmd = std::process::Command::new(&copy);
    cmd.arg("--uninstall-from").arg(dir).current_dir(&tmp);
    if quiet {
        cmd.arg("--quiet");
    }
    cmd.spawn().map_err(fail)?;
    Ok(())
}

/// Removes the temporary copy made by [`start_uninstaller`] a few seconds after this process has ended.
pub fn remove_own_copy_later() {
    #[cfg(windows)]
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        let named = dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with("GlassLauncher-uninstall-"));
        if named && is_inside(&dir, &std::env::temp_dir()) {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("cmd")
                .raw_arg("/d /c ping -n 4 127.0.0.1 >nul & rd /s /q \"%GLASS_TMP%\"")
                .env("GLASS_TMP", &dir)
                .current_dir(std::env::temp_dir())
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .spawn();
        }
    }
}

// ----------------------------------------------------------------------------- moving the launcher folder

fn collect(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, u64)>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_lowercase();
        let rel = p.strip_prefix(root).unwrap_or(&p).to_path_buf();
        let top = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).unwrap_or_default();
        // the WebView2 profile and temp files are rebuilt automatically; the lock file belongs to the running process
        if (top == "data" && rel.components().count() >= 2 && matches!(rel.components().nth(1).map(|c| c.as_os_str().to_string_lossy().to_lowercase()).as_deref(), Some("webview2") | Some("tmp"))) || name == ".lock" || name.ends_with(".old") || name.ends_with(".new") {
            continue;
        }
        // only what belongs to the launcher: the folder may be shared with other files (e.g. the Desktop)
        if rel.components().count() == 1 && !OWNED_TOP.iter().any(|o| name == o.to_lowercase()) {
            continue;
        }
        let ft = e.file_type()?;
        if ft.is_dir() {
            collect(root, &p, out)?;
        } else if ft.is_file() {
            out.push((rel, e.metadata()?.len()));
        }
    }
    Ok(())
}

/// Absolute path without links, also for a folder that does not exist yet (its existing part is resolved). On Windows a
/// resolved path looks different (`\\?\C:\…`), so comparing it with an unresolved one would never match.
fn resolve(p: &Path) -> PathBuf {
    for a in p.ancestors() {
        if let Ok(c) = std::fs::canonicalize(a) {
            return p.strip_prefix(a).map(|rest| if rest.as_os_str().is_empty() { c.clone() } else { c.join(rest) }).unwrap_or(c);
        }
    }
    p.to_path_buf()
}

pub fn is_inside(child: &Path, parent: &Path) -> bool {
    resolve(child).starts_with(resolve(parent))
}
/// Copies the whole launcher folder (exe + data) to `dst` and verifies every file by size.
/// `progress(done_bytes, total_bytes)` is called while copying; `cancelled()` aborts (the partial copy is removed).
pub fn copy_launcher_folder(src: &Path, dst: &Path, progress: &dyn Fn(u64, u64), cancelled: &dyn Fn() -> bool) -> Result<usize> {
    if is_inside(dst, src) || is_inside(src, dst) {
        return Err(Error::msg("The new location cannot be inside the current folder (or the other way round)."));
    }
    let mut files = vec![];
    collect(src, src, &mut files).map_err(|e| Error::msg(format!("Cannot read the launcher folder: {e}")))?;
    let total: u64 = files.iter().map(|f| f.1).sum();
    let had_dst = dst.exists();
    std::fs::create_dir_all(dst).map_err(|e| Error::msg(format!("Cannot create {}: {e}", dst.display())))?;
    let mut done = 0u64;
    let res: Result<()> = (|| {
        for (rel, size) in &files {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let (from, to) = (src.join(rel), dst.join(rel));
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p).map_err(|e| Error::msg(format!("Cannot create {}: {e}", p.display())))?;
            }
            std::fs::copy(&from, &to).map_err(|e| Error::msg(format!("Cannot copy {}: {e}", rel.display())))?;
            done += size;
            progress(done, total);
        }
        // verification: every file must exist with the same size
        for (rel, size) in &files {
            let got = std::fs::metadata(dst.join(rel)).map(|m| m.len()).map_err(|_| Error::msg(format!("Verification failed: {} is missing in the new folder.", rel.display())))?;
            if got != *size {
                return Err(Error::msg(format!("Verification failed: {} has a different size in the new folder.", rel.display())));
            }
        }
        Ok(())
    })();
    if let Err(e) = res {
        if !had_dst {
            let _ = std::fs::remove_dir_all(dst); // only a folder we created ourselves
        }
        return Err(e);
    }
    Ok(files.len())
}

/// Deletes the launcher's own files from the old folder after a successful move (exe, dll, readme, install info, `data/`)
/// and the folder itself only if nothing else is left in it. Anything else the player keeps there is never touched.
pub fn remove_old_folder(old: &Path, new: &Path) -> Result<()> {
    if old.parent().is_none() || !old.join(EXE_NAME).is_file() {
        return Err(Error::msg("Refusing to delete a folder that does not look like a launcher folder."));
    }
    if is_inside(new, old) || is_inside(old, new) {
        return Err(Error::msg("Refusing to delete a folder that overlaps with the new location."));
    }
    let mut last: Option<std::io::Error> = None;
    for name in OWNED_TOP {
        let p = old.join(name);
        let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else if p.exists() { std::fs::remove_file(&p) } else { Ok(()) };
        if let Err(e) = r {
            last = Some(e);
        }
    }
    for e in std::fs::read_dir(old).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.ends_with(".old") || n.ends_with(".new") || n == ".glass-write-test" {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let _ = std::fs::remove_dir(old); // succeeds only when empty
    match last {
        Some(e) => Err(Error::msg(format!("Could not delete some files in the old folder {}: {e}", old.display()))),
        None => Ok(()),
    }
}

/// Finishes a move in the new location: info file, pointer, registration, shortcuts.
pub fn finish_move(env: &Env, new_dir: &Path) -> Option<String> {
    let exe = new_dir.join(EXE_NAME);
    let mut problem = None;
    if !cfg!(feature = "pocket") {
        let _ = write_info(new_dir, env!("CARGO_PKG_VERSION"));
        write_pointer(env, new_dir);
        problem = register(env, new_dir).err().map(|e| e.to_string());
    }
    // always created – a shortcut is the entry point after a move
    for folder in [&env.desktop, &env.start_menu].into_iter().flatten() {
        if let Err(e) = create_shortcut(folder, &exe) {
            problem = Some(e.to_string());
        }
    }
    problem
}
