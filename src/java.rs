//! Portable Java (Eclipse Temurin JRE) in data/runtime – no system-wide installation.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::net::DlOpts;
use crate::{linfo, lwarn};

pub fn java_exe(ctx: &Ctx, major: u32) -> PathBuf {
    ctx.paths.runtime.join(format!("java-{major}")).join("bin").join(if cfg!(windows) { "java.exe" } else { "java" })
}

/// Mojang reports e.g. 16 for 1.17 – Temurin has 17 (LTS), which is compatible.
pub fn normalize_major(m: u32) -> u32 {
    if m == 16 {
        17
    } else {
        m
    }
}

fn cmd(exe: &PathBuf) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(exe);
    c.kill_on_drop(true);
    #[cfg(windows)]
    {
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Checks that Java actually starts (`java -version`).
pub async fn java_works(exe: &PathBuf) -> bool {
    if !exe.exists() {
        return false;
    }
    let mut c = cmd(exe);
    c.arg("-version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    match tokio::time::timeout(Duration::from_secs(20), c.status()).await {
        Ok(Ok(st)) => st.success(),
        _ => false,
    }
}

/// `force` – delete and download again (corrupted installation).
pub async fn ensure_java(ctx: &Ctx, major_raw: u32, force: bool) -> Result<PathBuf> {
    let major = normalize_major(major_raw);
    let exe = java_exe(ctx, major);
    let dir = exe.parent().and_then(|p| p.parent()).unwrap().to_path_buf();
    if !force && exe.exists() {
        return Ok(exe);
    }
    if !cfg!(windows) && !force {
        // outside Windows (tests/dev only): use Java from PATH if present
        if let Ok(p) = which_java() {
            return Ok(p);
        }
    }
    if !cfg!(windows) {
        return Err(Error::msg(format!("Automatic Java download only works on Windows. Install Java {major} manually (data/runtime/java-{major}).")));
    }
    let os = "windows";
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };
    let url = ctx.ep.adoptium.replace("{major}", &major.to_string()).replace("{os}", os).replace("{arch}", arch);
    let zip = ctx.paths.cache.join(format!("java-{major}.zip"));
    let tmp = PathBuf::from(format!("{}.tmp", dir.display()));

    linfo!("Java {major} {} – downloading from {url}", if force { "is corrupted" } else { "is not downloaded yet" });
    ctx.report(0.0, &format!("Downloading Java {major}…"));
    let c2 = ctx.clone();
    let label = format!("Downloading Java {major}…");
    let opts = DlOpts {
        retries: 3,
        on_progress: Some(Arc::new(move |d, t| c2.report(if t > 0 { d as f64 / t as f64 * 0.8 } else { 0.4 }, &label))),
        ..Default::default()
    };
    ctx.http.download(ctx, &url, &zip, &opts).await?;
    ctx.report(0.8, &format!("Extracting Java {major}…"));
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    let (z, t, cancel) = (zip.clone(), tmp.clone(), ctx.cancel.clone());
    tokio::task::spawn_blocking(move || crate::zipx::extract_zip(&z, &t, 1, None, &cancel, None)).await??;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::rename(&tmp, &dir).await?;
    let _ = tokio::fs::remove_file(&zip).await;
    linfo!("Java {major} extracted to {}", dir.display());
    if !exe.exists() {
        return Err(Error::msg(format!("java.exe was not found after extraction (Java {major}).")));
    }
    ctx.report(1.0, &format!("Java {major} ready"));
    Ok(exe)
}

fn which_java() -> std::result::Result<PathBuf, ()> {
    let path = std::env::var_os("PATH").ok_or(())?;
    std::env::split_paths(&path).map(|d| d.join("java")).find(|p| p.is_file()).ok_or(())
}

/// Checks Java; if it does not work, downloads it again. Returns (path, whether it was repaired).
pub async fn verify_java(ctx: &Ctx, major: u32) -> Result<(PathBuf, bool)> {
    let exe = ensure_java(ctx, major, false).await?;
    if java_works(&exe).await {
        return Ok((exe, false));
    }
    lwarn!("Java {major} ({}) does not start – reinstalling.", exe.display());
    let exe = ensure_java(ctx, major, true).await?;
    if !java_works(&exe).await {
        return Err(Error::msg(format!("Java {major} still does not start after reinstalling ({}).", exe.display())));
    }
    Ok((exe, true))
}
