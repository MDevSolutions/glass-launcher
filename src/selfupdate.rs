//! Launcher self-update from GitHub Releases (`MDevSolutions/glass-launcher`).
//! The release carries one self-contained executable per platform (see [`asset_name`]). The download goes through the same network
//! channel as the rest of the app, the file is verified with SHA-256 (from GitHub's `digest` field or a `.sha256`
//! asset in the release), and the swap is reversible: the old exe stays as `*.old` and is restored if anything fails.
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::net::DlOpts;

pub const REPO: &str = "MDevSolutions/glass-launcher";
/// Name of the release asset for the platform this build runs on (the matching `.sha256` sits next to it).
pub fn asset_name() -> &'static str {
    if cfg!(all(windows, feature = "pocket")) {
        "GlassLauncher-Pocket.exe"
    } else if cfg!(windows) {
        "GlassLauncher.exe"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "GlassLauncher-macos-arm64"
        } else {
            "GlassLauncher-macos-x86_64"
        }
    } else if cfg!(target_arch = "aarch64") {
        "GlassLauncher-linux-aarch64"
    } else {
        "GlassLauncher-linux-x86_64"
    }
}

/// Does the file start like a native executable of this platform (PE / ELF / Mach-O)?
pub fn is_native_executable(head: &[u8]) -> bool {
    if cfg!(windows) {
        head.starts_with(b"MZ")
    } else if cfg!(target_os = "macos") {
        // Mach-O 64-bit (either byte order) or a universal binary
        head.starts_with(&[0xCF, 0xFA, 0xED, 0xFE]) || head.starts_with(&[0xFE, 0xED, 0xFA, 0xCF]) || head.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE])
    } else {
        head.starts_with(b"\x7fELF")
    }
}

/// Names of files we may have left behind as `*.old` / `*.new` (the rest of the folder – the player's data – is never touched).
fn known_names() -> Vec<String> {
    let mut v: Vec<String> = vec!["GlassLauncher.exe".into(), "GlassLauncher".into(), asset_name().into(), "WebView2Loader.dll".into()];
    if let Ok(e) = std::env::current_exe() {
        if let Some(n) = strip_update_suffix(&e).file_name() {
            v.push(n.to_string_lossy().to_string());
        }
    }
    v
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub notes: String,
    pub page: String,
    pub size: u64,
    /// Whether the release has an installable file (asset + checksum).
    pub installable: bool,
    /// This version was already installed by this running process – only a restart is missing.
    pub pending_restart: bool,
}

/// Version installed by this process but not running yet (the old exe keeps running until a restart).
static PENDING_RESTART: std::sync::Mutex<Vec<(PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

pub struct Release {
    pub info: Info,
    pub asset_url: Option<String>,
    pub digest: Option<String>,
    pub digest_url: Option<String>,
}

/// "v2.5.0" / "2.5" → (2, 5, 0). Pre-release versions (with "-beta" etc.) return None.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    if s.is_empty() || s.contains(['-', '+']) {
        return None;
    }
    let mut it = s.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next().map(|x| x.parse().ok()).unwrap_or(Some(0))?;
    let c = it.next().map(|x| x.parse().ok()).unwrap_or(Some(0))?;
    if it.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

fn release_url(ctx: &Ctx) -> String {
    format!("{}/repos/{REPO}/releases/latest", ctx.ep.github_api.trim_end_matches('/'))
}

fn allowed_download(ctx: &Ctx, url: &str) -> bool {
    url.starts_with(ctx.ep.update_download_prefix.as_str())
}

pub async fn fetch_release(ctx: &Ctx) -> Result<Release> {
    let v = ctx
        .http
        .get_json(ctx, &release_url(ctx), &[("Accept", "application/vnd.github+json")])
        .await
        .map_err(|e| match &e {
            Error::Msg(m) if m.contains("404") => Error::msg("The launcher repository has no releases yet."),
            _ => e,
        })?;
    let tag = v["tag_name"].as_str().unwrap_or("").to_string();
    let latest = parse_version(&tag).ok_or_else(|| Error::msg(format!("Invalid release version number: \"{tag}\".")))?;
    let cur = parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0));
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let asset = assets.iter().find(|a| a["name"].as_str() == Some(asset_name()));
    let sidecar = assets.iter().find(|a| a["name"].as_str() == Some(&format!("{}.sha256", asset_name())));
    let asset_url = asset.and_then(|a| a["browser_download_url"].as_str()).map(String::from).filter(|u| allowed_download(ctx, u));
    let digest = asset.and_then(|a| a["digest"].as_str()).and_then(|d| d.strip_prefix("sha256:")).map(|d| d.to_lowercase());
    let digest_url = sidecar.and_then(|a| a["browser_download_url"].as_str()).map(String::from).filter(|u| allowed_download(ctx, u));
    let installable = asset_url.is_some() && (digest.is_some() || digest_url.is_some());
    let info = Info {
        current: env!("CARGO_PKG_VERSION").to_string(),
        latest: format!("{}.{}.{}", latest.0, latest.1, latest.2),
        available: latest > cur,
        notes: v["body"].as_str().unwrap_or("").trim().chars().take(4000).collect(),
        page: v["html_url"].as_str().unwrap_or("").to_string(),
        size: asset.and_then(|a| a["size"].as_u64()).unwrap_or(0),
        installable,
        pending_restart: PENDING_RESTART.lock().map(|p| p.iter().any(|(k, v)| k == &ctx.paths.root && *v == format!("{}.{}.{}", latest.0, latest.1, latest.2))).unwrap_or(false),
    };
    Ok(Release { info, asset_url, digest, digest_url })
}

pub fn sha256_file(p: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn find_file(root: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let p = e.path();
        if p.is_file() && e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            return Some(p);
        }
    }
    if depth > 0 {
        for e in std::fs::read_dir(root).ok()?.flatten() {
            if e.path().is_dir() {
                if let Some(f) = find_file(&e.path(), name, depth - 1) {
                    return Some(f);
                }
            }
        }
    }
    None
}

fn old_name(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".old");
    PathBuf::from(s)
}
fn new_name(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".new");
    PathBuf::from(s)
}

/// Replaces the launcher files in `dir` with those from `src_dir`. Reversible: on failure the previous files are restored.
/// A running .exe can only be renamed, which is why the old files end up as `*.old`.
pub fn swap_files(dir: &Path, src_dir: &Path, name: &str) -> Result<Vec<String>> {
    // 1. stage copies next to the targets (nothing is changed yet)
    let mut staged: Vec<(PathBuf, PathBuf)> = vec![];
    for name in [name] {
        let Some(src) = find_file(src_dir, name, 2) else {
            return Err(Error::msg(format!("The update does not contain {name}.")));
        };
        let dest = dir.join(name);
        let tmp = new_name(&dest);
        std::fs::copy(&src, &tmp).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            Error::msg(format!("Cannot write {} (is the launcher folder read-only?): {e}", tmp.display()))
        })?;
        staged.push((dest, tmp));
    }
    // 2. swap with the ability to roll back
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = vec![];
    for (dest, tmp) in &staged {
        let old = old_name(dest);
        let _ = std::fs::remove_file(&old);
        let had_old = dest.exists();
        let step: std::io::Result<()> = (|| {
            if had_old {
                std::fs::rename(dest, &old)?;
            }
            std::fs::rename(tmp, dest)
        })();
        match step {
            Ok(()) => done.push((dest.clone(), had_old.then_some(old))),
            Err(e) => {
                if had_old && !dest.exists() {
                    let _ = std::fs::rename(&old, dest);
                }
                for (d, o) in done.iter().rev() {
                    let _ = std::fs::remove_file(d);
                    if let Some(o) = o {
                        let _ = std::fs::rename(o, d);
                    }
                }
                for (_, t) in &staged {
                    let _ = std::fs::remove_file(t);
                }
                return Err(Error::msg(format!("Could not replace the launcher files (the previous version was restored): {e}")));
            }
        }
    }
    Ok(done.iter().map(|(d, _)| d.file_name().unwrap_or_default().to_string_lossy().to_string()).collect())
}

/// Cleans up leftovers of a previous update (`*.old`, `*.new`). Called at startup.
pub fn cleanup_old(dir: &Path) {
    // also the loader DLL that older (zip-based) releases shipped next to the exe
    for name in known_names() {
        let p = dir.join(name);
        let _ = std::fs::remove_file(old_name(&p));
        let _ = std::fs::remove_file(new_name(&p));
    }
}

/// Downloads, verifies and installs the release. Returns the installed version number.
pub async fn install(ctx: &Ctx, exe: &Path) -> Result<String> {
    let rel = fetch_release(ctx).await?;
    if rel.info.pending_restart {
        return Err(Error::msg("This version is already installed – restart the launcher to start using it."));
    }
    if !rel.info.available {
        return Err(Error::msg("You already have the latest launcher version."));
    }
    let url = rel.asset_url.clone().ok_or_else(|| Error::msg(format!("This release has no {} for this system.", asset_name())))?;
    let dir = exe.parent().ok_or_else(|| Error::msg("Cannot determine the launcher folder."))?.to_path_buf();
    // check write permission before downloading anything
    let probe = dir.join(".glass-write-test");
    std::fs::write(&probe, b"x").map_err(|e| Error::msg(format!("The launcher cannot write to its own folder ({}): {e}. Move it somewhere you have write access.", dir.display())))?;
    let _ = std::fs::remove_file(&probe);

    let tmp = ctx.paths.tmp.join("selfupdate");
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    tokio::fs::create_dir_all(&tmp).await?;
    let res = async {
        // expected checksum
        let expected = match (&rel.digest, &rel.digest_url) {
            (Some(d), _) => d.clone(),
            (None, Some(u)) => {
                let f = tmp.join("pkg.sha256");
                ctx.http.download(ctx, u, &f, &DlOpts { retries: 2, ..Default::default() }).await?;
                let t = tokio::fs::read_to_string(&f).await?;
                t.split_whitespace().next().unwrap_or("").to_lowercase()
            }
            _ => return Err(Error::msg("The release has no checksum – refusing to install an unverified file.")),
        };
        if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::msg("The release has an invalid checksum – refusing to install."));
        }
        let ex = tmp.join("x");
        tokio::fs::create_dir_all(&ex).await?;
        // the new file takes the name of the running one (on Linux/macOS the user may have renamed the binary)
        let target_name = exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| asset_name().to_string());
        let newexe = ex.join(&target_name);
        ctx.report(0.02, "Downloading the new version…");
        let sub = ctx.sub(0.02, 0.85);
        let size = rel.info.size;
        let on_progress: std::sync::Arc<dyn Fn(u64, u64) + Send + Sync> = std::sync::Arc::new(move |done, total| {
            let t = if total > 0 { total } else { size.max(1) };
            sub.report(done as f64 / t as f64, "Downloading the new version…");
        });
        ctx.http.download(ctx, &url, &newexe, &DlOpts { size: (size > 0).then_some(size), retries: 3, on_progress: Some(on_progress), ..Default::default() }).await?;
        ctx.report(0.86, "Verifying checksum…");
        let z = newexe.clone();
        let got = tokio::task::spawn_blocking(move || sha256_file(&z)).await??;
        if got != expected {
            return Err(Error::msg("The checksum of the downloaded file does not match – the file is corrupted or has been tampered with. Nothing was installed."));
        }
        let mut head = [0u8; 4];
        std::fs::File::open(&newexe).and_then(|mut f| f.read_exact(&mut head)).map_err(|_| Error::msg(format!("The downloaded {} is empty.", asset_name())))?;
        if !is_native_executable(&head) {
            return Err(Error::msg("The downloaded file is not a launcher program for this system – aborting."));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&newexe, std::fs::Permissions::from_mode(0o755))?;
        }
        ctx.check()?;
        ctx.report(0.95, "Replacing files…");
        let (d2, e2, n2) = (dir.clone(), ex.clone(), target_name.clone());
        let files = tokio::task::spawn_blocking(move || swap_files(&d2, &e2, &n2)).await??;
        crate::linfo!("✓ Launcher updated to {} (files: {}).", rel.info.latest, files.join(", "));
        ctx.report(1.0, "Done");
        if let Ok(mut p) = PENDING_RESTART.lock() {
            p.retain(|(k, _)| k != &ctx.paths.root);
            p.push((ctx.paths.root.clone(), rel.info.latest.clone()));
        }
        Ok(rel.info.latest.clone())
    }
    .await;
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    res
}

/// Path of the launcher exe that a restart must start.
/// On Windows a running exe can be renamed but keeps running, and `current_exe()` then reports the NEW name
/// (`GlassLauncher.exe.old`). Restarting that path would start the old version again, so the suffix is stripped.
pub fn installed_exe() -> std::io::Result<PathBuf> {
    Ok(strip_update_suffix(&std::env::current_exe()?))
}

pub fn strip_update_suffix(p: &Path) -> PathBuf {
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let lower = name.to_lowercase();
    for suf in [".old", ".new"] {
        if lower.ends_with(suf) && lower.len() > suf.len() {
            return p.with_file_name(&name[..name.len() - suf.len()]);
        }
    }
    p.to_path_buf()
}
