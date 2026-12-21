//! Portable Java (Eclipse Temurin JRE) in data/runtime – no system-wide installation.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::net::DlOpts;
use crate::{linfo, lwarn};

pub fn java_exe(ctx: &Ctx, major: u32) -> PathBuf {
    let base = ctx.paths.runtime.join(format!("java-{major}"));
    // the macOS JRE archive keeps the bundle layout: Contents/Home/bin/java
    let base = if cfg!(target_os = "macos") { base.join("Contents").join("Home") } else { base };
    base.join("bin").join(if cfg!(windows) { "java.exe" } else { "java" })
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
    let dir = ctx.paths.runtime.join(format!("java-{major}"));
    if !force && exe.exists() {
        return Ok(exe);
    }
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };
    let url = ctx.ep.adoptium.replace("{major}", &major.to_string()).replace("{os}", os).replace("{arch}", arch);
    let zip = ctx.paths.cache.join(if cfg!(windows) { format!("java-{major}.zip") } else { format!("java-{major}.tar.gz") });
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
    tokio::task::spawn_blocking(move || if cfg!(windows) { crate::zipx::extract_zip(&z, &t, 1, None, &cancel, None) } else { crate::zipx::extract_targz(&z, &t, 1, &cancel) }).await??;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::rename(&tmp, &dir).await?;
    let _ = tokio::fs::remove_file(&zip).await;
    linfo!("Java {major} extracted to {}", dir.display());
    if !exe.exists() {
        return Err(Error::msg(format!("The Java executable was not found after extraction (Java {major}).")));
    }
    ctx.report(1.0, &format!("Java {major} ready"));
    Ok(exe)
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
