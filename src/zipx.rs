//! ZIP extraction with "zip slip" protection and cancellation support.
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use tokio_util::sync::CancellationToken;

use crate::error::{Error, Result};

fn safe_join(root: &Path, name: &str) -> Result<Option<PathBuf>> {
    let mut out = root.to_path_buf();
    for part in name.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || Path::new(part).components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(Error::msg(format!("Unsafe path in the archive: {name}")));
        }
        out.push(part);
    }
    Ok(if out == root { None } else { Some(out) })
}

/// Extracts an archive (blocking). `strip` – how many leading path segments to skip.
pub fn extract_zip(zip_path: &Path, dest: &Path, strip: usize, filter: Option<&(dyn Fn(&str) -> bool + Sync)>, cancel: &CancellationToken, on_progress: Option<&(dyn Fn(f64) + Sync)>) -> Result<()> {
    let file = fs::File::open(zip_path).map_err(|e| Error::msg(format!("Cannot open the archive {}: {e}", zip_path.display())))?;
    let mut archive = zip::ZipArchive::new(file)?;
    fs::create_dir_all(dest)?;
    let total = archive.len().max(1);
    for i in 0..archive.len() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut entry = archive.by_index(i)?;
        let raw = entry.name()?.replace('\\', "/");
        let name: String = if strip > 0 { raw.split('/').skip(strip).collect::<Vec<_>>().join("/") } else { raw.clone() };
        if name.is_empty() || filter.map(|f| !f(&name)).unwrap_or(false) {
            continue;
        }
        let is_dir = entry.is_dir() || raw.ends_with('/');
        let Some(target) = safe_join(dest, &name)? else { continue };
        if is_dir {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(p) = target.parent() {
                fs::create_dir_all(p)?;
            }
            let mut out = fs::File::create(&target).map_err(|e| Error::msg(format!("Cannot create {}: {e}", target.display())))?;
            std::io::copy(&mut entry, &mut out)?;
        }
        if let Some(cb) = on_progress {
            cb((i + 1) as f64 / total as f64);
        }
    }
    Ok(())
}

pub async fn extract_zip_async(zip_path: PathBuf, dest: PathBuf, strip: usize, filter: Option<fn(&str) -> bool>, cancel: CancellationToken) -> Result<()> {
    tokio::task::spawn_blocking(move || match filter {
        Some(f) => extract_zip(&zip_path, &dest, strip, Some(&f), &cancel, None),
        None => extract_zip(&zip_path, &dest, strip, None, &cancel, None),
    })
    .await?
}

/// Reads a single file from the archive (e.g. manifest.json).
pub fn read_entry(zip_path: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    let file = fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut e = archive.by_index(i)?;
        if e.name()?.replace('\\', "/") == name {
            let mut buf = Vec::new();
            e.read_to_end(&mut buf)?;
            return Ok(Some(buf));
        }
    }
    Ok(None)
}

/// Extracts a `.tar.gz` (blocking) with the same path-safety rules as the zip extractor. Symlinks and special files
/// are skipped; Unix permissions (the executable bit) are kept.
pub fn extract_targz(path: &Path, dest: &Path, strip: usize, cancel: &CancellationToken) -> Result<()> {
    let file = fs::File::open(path).map_err(|e| Error::msg(format!("Cannot open the archive {}: {e}", path.display())))?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
    fs::create_dir_all(dest)?;
    for entry in archive.entries()? {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            continue;
        }
        let raw = entry.path()?.to_string_lossy().replace('\\', "/");
        let name: String = raw.split('/').skip(strip).collect::<Vec<_>>().join("/");
        if name.is_empty() {
            continue;
        }
        let Some(target) = safe_join(dest, &name)? else { continue };
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(p) = target.parent() {
            fs::create_dir_all(p)?;
        }
        let mode = entry.header().mode().unwrap_or(0o644);
        let mut out = fs::File::create(&target).map_err(|e| Error::msg(format!("Cannot create {}: {e}", target.display())))?;
        std::io::copy(&mut entry, &mut out)?;
        drop(out);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o755 | 0o600));
        }
        #[cfg(not(unix))]
        let _ = mode;
    }
    Ok(())
}
