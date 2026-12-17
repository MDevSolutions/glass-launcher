//! Przenośna Java (Eclipse Temurin JRE) w data/runtime – bez instalacji w systemie.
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

/// Mojang podaje np. 16 dla 1.17 – Temurin ma 17 (LTS), kompatybilną.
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

/// Sprawdza, czy Java faktycznie się uruchamia (`java -version`).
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

/// `force` – usuń i pobierz od nowa (uszkodzona instalacja).
pub async fn ensure_java(ctx: &Ctx, major_raw: u32, force: bool) -> Result<PathBuf> {
    let major = normalize_major(major_raw);
    let exe = java_exe(ctx, major);
    let dir = exe.parent().and_then(|p| p.parent()).unwrap().to_path_buf();
    if !force && exe.exists() {
        return Ok(exe);
    }
    if !cfg!(windows) && !force {
        // poza Windows (tylko do testów/dev): użyj Javy z PATH, jeśli jest
        if let Ok(p) = which_java() {
            return Ok(p);
        }
    }
    if !cfg!(windows) {
        return Err(Error::msg(format!("Automatyczne pobieranie Javy działa tylko w Windows. Zainstaluj Javę {major} ręcznie (data/runtime/java-{major}).")));
    }
    let os = "windows";
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };
    let url = ctx.ep.adoptium.replace("{major}", &major.to_string()).replace("{os}", os).replace("{arch}", arch);
    let zip = ctx.paths.cache.join(format!("java-{major}.zip"));
    let tmp = PathBuf::from(format!("{}.tmp", dir.display()));

    linfo!("Java {major} {} – pobieram z {url}", if force { "jest uszkodzona" } else { "nie jest jeszcze pobrana" });
    ctx.report(0.0, &format!("Pobieranie Javy {major}…"));
    let c2 = ctx.clone();
    let label = format!("Pobieranie Javy {major}…");
    let opts = DlOpts {
        retries: 3,
        on_progress: Some(Arc::new(move |d, t| c2.report(if t > 0 { d as f64 / t as f64 * 0.8 } else { 0.4 }, &label))),
        ..Default::default()
    };
    ctx.http.download(ctx, &url, &zip, &opts).await?;
    ctx.report(0.8, &format!("Rozpakowywanie Javy {major}…"));
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    let (z, t, cancel) = (zip.clone(), tmp.clone(), ctx.cancel.clone());
    tokio::task::spawn_blocking(move || crate::zipx::extract_zip(&z, &t, 1, None, &cancel, None)).await??;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::rename(&tmp, &dir).await?;
    let _ = tokio::fs::remove_file(&zip).await;
    linfo!("Java {major} rozpakowana do {}", dir.display());
    if !exe.exists() {
        return Err(Error::msg(format!("Po rozpakowaniu nie znaleziono java.exe (Java {major}).")));
    }
    ctx.report(1.0, &format!("Java {major} gotowa"));
    Ok(exe)
}

fn which_java() -> std::result::Result<PathBuf, ()> {
    let path = std::env::var_os("PATH").ok_or(())?;
    std::env::split_paths(&path).map(|d| d.join("java")).find(|p| p.is_file()).ok_or(())
}

/// Sprawdza Javę; jeśli nie działa – pobiera ponownie. Zwraca (ścieżka, czy naprawiono).
pub async fn verify_java(ctx: &Ctx, major: u32) -> Result<(PathBuf, bool)> {
    let exe = ensure_java(ctx, major, false).await?;
    if java_works(&exe).await {
        return Ok((exe, false));
    }
    lwarn!("Java {major} ({}) nie uruchamia się – instaluję ponownie.", exe.display());
    let exe = ensure_java(ctx, major, true).await?;
    if !java_works(&exe).await {
        return Err(Error::msg(format!("Java {major} po ponownej instalacji nadal się nie uruchamia ({}).", exe.display())));
    }
    Ok((exe, true))
}
