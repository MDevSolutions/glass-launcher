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
//! pointer file and create/refresh the desktop shortcut. Player data (`data/`) is never touched by install/update/repair.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::{Error, Result};
use crate::selfupdate::parse_version;

pub const EXE_NAME: &str = "GlassLauncher.exe";
pub const INFO_FILE: &str = "install.json";
/// Top-level entries that belong to the launcher (everything else in its folder is not ours).
const OWNED_TOP: [&str; 6] = ["GlassLauncher.exe", "WebView2Loader.dll", "README.txt", "CZYTAJ.txt", "install.json", "data"];
pub const SHORTCUT_NAME: &str = "Glass Launcher.lnk";

/// Where the OS-specific bits live. Injectable so tests do not touch the real profile or desktop.
#[derive(Clone, Debug)]
pub struct Env {
    /// `%LOCALAPPDATA%` – parent of the default install folder and home of the location pointer file.
    pub local_app_data: PathBuf,
    /// When false the desktop shortcut step is skipped (tests, non-Windows).
    pub shortcuts: bool,
}

impl Env {
    pub fn system() -> Env {
        let lad = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
            .unwrap_or_else(|| PathBuf::from("."));
        Env { local_app_data: lad, shortcuts: cfg!(windows) }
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

/// Creates or refreshes the desktop shortcut (Windows only, through the built-in Windows Script Host).
pub fn create_shortcut(exe: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = "$d=[Environment]::GetFolderPath('Desktop'); $s=(New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $d $env:GL_LNK)); \
            $s.TargetPath=$env:GL_EXE; $s.WorkingDirectory=(Split-Path $env:GL_EXE); $s.IconLocation=$env:GL_EXE; $s.Description='Glass Launcher'; $s.Save()";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
            .env("GL_EXE", exe)
            .env("GL_LNK", SHORTCUT_NAME)
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output()
            .map_err(|e| Error::msg(format!("Could not create the desktop shortcut: {e}")))?;
        if !out.status.success() {
            return Err(Error::msg(format!("Could not create the desktop shortcut: {}", String::from_utf8_lossy(&out.stderr).trim())));
        }
    }
    #[cfg(not(windows))]
    let _ = exe;
    Ok(())
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub exe: String,
    pub dir: String,
    /// The shortcut could not be created (the install itself succeeded).
    pub shortcut_error: Option<String>,
}

/// Install / update / repair into `dir` (see the module docs). `src_exe` is the running setup exe.
pub fn perform(env: &Env, src_exe: &Path, dir: &Path, shortcut: bool) -> Result<Outcome> {
    validate_dir(dir)?;
    let dir = effective_dir(dir);
    std::fs::create_dir_all(&dir).map_err(|e| Error::msg(format!("Cannot create the folder {}: {e}", dir.display())))?;
    let exe = place_exe(src_exe, &dir)?;
    write_info(&dir, env!("CARGO_PKG_VERSION")).map_err(|e| Error::msg(format!("Cannot write {INFO_FILE}: {e}")))?;
    write_pointer(env, &dir);
    let mut shortcut_error = None;
    if shortcut && env.shortcuts {
        if let Err(e) = create_shortcut(&exe) {
            shortcut_error = Some(e.to_string());
        }
    }
    Ok(Outcome { exe: exe.to_string_lossy().into(), dir: dir.to_string_lossy().into(), shortcut_error })
}

/// Called by an installed launcher at start: keeps `install.json` and the pointer in sync with reality
/// (after a self-update, or after the folder was moved by hand).
pub fn refresh_install_info(env: &Env, exe: &Path) {
    let Some(dir) = exe.parent() else { return };
    if let Some(info) = read_info(dir) {
        if info.version != env!("CARGO_PKG_VERSION") || Path::new(&info.path) != dir {
            let _ = write_info(dir, env!("CARGO_PKG_VERSION"));
            write_pointer(env, dir);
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

pub fn is_inside(child: &Path, parent: &Path) -> bool {
    let (c, p) = (std::fs::canonicalize(child).unwrap_or_else(|_| child.to_path_buf()), std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf()));
    c.starts_with(&p)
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

/// Finishes a move in the new location: info file, pointer, shortcut.
pub fn finish_move(env: &Env, new_dir: &Path) -> Option<String> {
    let _ = write_info(new_dir, env!("CARGO_PKG_VERSION"));
    write_pointer(env, new_dir);
    if env.shortcuts {
        // refresh only the shortcut that points at the launcher (always created – it is the entry point after a move)
        if let Err(e) = create_shortcut(&new_dir.join(EXE_NAME)) {
            return Some(e.to_string());
        }
    }
    None
}
