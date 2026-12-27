//! Instance snapshots: a ZIP archive with mods and configuration (no worlds), for undoing changes in one click.
//! Stored in `data/snapshots/<instance>/<time>.zip`; the archive contains `__glass/meta.json`,
//! `__glass/pack-lock.json` i `__glass/instance.json`.
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

use crate::ctx::Ctx;
use crate::error::{Error, Result};

/// Folders (relative to the game folder) stored in a snapshot.
pub const DIRS: &[&str] = &["mods", "config", "shaderpacks", "resourcepacks", "datapacks", "defaultconfigs", "kubejs", "scripts"];
pub const FILES: &[&str] = &["options.txt", "optionsshaders.txt"];
const KEEP: usize = 15;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub reason: String,
    pub created: i64,
    pub mods: u32,
    pub files: u32,
    pub pack_version: String,
    pub manual: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SnapInfo {
    pub id: String,
    #[serde(flatten)]
    pub meta: Meta,
    pub size: u64,
}

pub fn snap_dir(ctx: &Ctx, inst: &str) -> PathBuf {
    ctx.paths.data.join("snapshots").join(inst)
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() < 80 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn walk(base: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk(base, &p, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push((p.clone(), rel.to_string_lossy().replace('\\', "/")));
        }
    }
}

fn collect(game: &Path) -> Vec<(PathBuf, String)> {
    let mut v = vec![];
    for d in DIRS {
        walk(game, &game.join(d), &mut v);
    }
    for f in FILES {
        let p = game.join(f);
        if p.is_file() {
            v.push((p, (*f).to_string()));
        }
    }
    v
}

/// Creates a snapshot (blocking – call from `spawn_blocking` or from a task).
pub fn create_blocking(ctx: &Ctx, inst: &str, reason: &str, manual: bool) -> Result<SnapInfo> {
    let game = ctx.paths.game_dir(inst);
    let dir = snap_dir(ctx, inst);
    fs::create_dir_all(&dir)?;
    let now = chrono::Utc::now();
    let mut id = now.format("%Y%m%d-%H%M%S").to_string();
    while dir.join(format!("{id}.zip")).exists() {
        id.push('x');
    }
    let tmp = dir.join(format!("{id}.zip.part"));
    let files = collect(&game);
    let mods = files.iter().filter(|(_, r)| r.starts_with("mods/") && (r.ends_with(".jar") || r.ends_with(".jar.disabled"))).count() as u32;
    let pack_version = crate::store::read_json::<crate::store::Instance>(&ctx.paths.instance_dir(inst).join("instance.json")).map(|i| i.pack_version).unwrap_or_default();
    let meta = Meta { reason: reason.to_string(), created: now.timestamp_millis(), mods, files: files.len() as u32, pack_version, manual };
    let res = (|| -> Result<()> {
        let f = fs::File::create(&tmp)?;
        let mut zw = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true);
        let defl = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(true);
        zw.start_file("__glass/meta.json", defl)?;
        zw.write_all(&serde_json::to_vec(&meta)?)?;
        for (name, src) in [("__glass/pack-lock.json", "pack-lock.json"), ("__glass/instance.json", "instance.json")] {
            if let Ok(b) = fs::read(ctx.paths.instance_dir(inst).join(src)) {
                zw.start_file(name, defl)?;
                zw.write_all(&b)?;
            }
        }
        let total = files.len().max(1);
        let mut buf = vec![0u8; 256 * 1024];
        for (i, (p, rel)) in files.iter().enumerate() {
            ctx.check()?;
            let lower = rel.to_lowercase();
            let opt = if lower.ends_with(".jar") || lower.ends_with(".zip") || lower.ends_with(".disabled") || lower.ends_with(".png") || lower.ends_with(".ogg") { stored } else { defl };
            let Ok(mut src) = fs::File::open(p) else { continue };
            zw.start_file(rel, opt)?;
            loop {
                let n = src.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                zw.write_all(&buf[..n])?;
            }
            if i % 20 == 0 {
                ctx.report((i + 1) as f64 / total as f64, "Saving snapshot…");
            }
        }
        zw.finish()?.flush()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let fin = dir.join(format!("{id}.zip"));
    fs::rename(&tmp, &fin)?;
    prune(&dir);
    let size = fs::metadata(&fin).map(|m| m.len()).unwrap_or(0);
    crate::linfo!("Snapshot of instance {inst}: {id} ({reason}, {} files, {} B)", meta.files, size);
    Ok(SnapInfo { id, meta, size })
}

fn read_meta(p: &Path) -> Option<Meta> {
    let b = crate::zipx::read_entry(p, "__glass/meta.json").ok()??;
    serde_json::from_slice(&b).ok()
}

pub fn list(ctx: &Ctx, inst: &str) -> Vec<SnapInfo> {
    let mut v: Vec<SnapInfo> = vec![];
    let Ok(rd) = fs::read_dir(snap_dir(ctx, inst)) else { return v };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("zip") {
            continue;
        }
        let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        if !valid_id(&id) {
            continue;
        }
        if let Some(meta) = read_meta(&p) {
            v.push(SnapInfo { id, meta, size: e.metadata().map(|m| m.len()).unwrap_or(0) });
        }
    }
    v.sort_by(|a, b| b.meta.created.cmp(&a.meta.created));
    v
}

fn prune(dir: &Path) {
    let mut v: Vec<(i64, PathBuf, bool)> = vec![];
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("zip") {
                if let Some(m) = read_meta(&p) {
                    v.push((m.created, p, m.manual));
                }
            }
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    // manual snapshots are kept; automatic ones – only the KEEP newest
    let mut n = 0;
    for (_, p, manual) in v {
        if manual {
            continue;
        }
        n += 1;
        if n > KEEP {
            let _ = fs::remove_file(p);
        }
    }
}

pub fn delete(ctx: &Ctx, inst: &str, id: &str) -> Result<()> {
    if !valid_id(id) {
        return Err(Error::msg("Invalid snapshot identifier."));
    }
    let p = snap_dir(ctx, inst).join(format!("{id}.zip"));
    fs::remove_file(&p).map_err(|e| Error::msg(format!("Cannot delete snapshot: {e}")))
}

/// Restores a snapshot. First takes a snapshot of the current state ("before restoring"), so the operation can be undone.
pub fn restore_blocking(ctx: &Ctx, inst: &str, id: &str) -> Result<()> {
    if !valid_id(id) {
        return Err(Error::msg("Invalid snapshot identifier."));
    }
    let zp = snap_dir(ctx, inst).join(format!("{id}.zip"));
    if !zp.is_file() {
        return Err(Error::msg("Snapshot not found."));
    }
    // verify the archive before touching anything
    {
        let f = fs::File::open(&zp)?;
        let mut a = zip::ZipArchive::new(f).map_err(|e| Error::msg(format!("The snapshot is corrupted: {e}")))?;
        for i in 0..a.len() {
            let mut e = a.by_index(i)?;
            std::io::copy(&mut e, &mut std::io::sink()).map_err(|e| Error::msg(format!("The snapshot is corrupted: {e}")))?;
            ctx.check()?;
        }
    }
    ctx.report(0.05, "Saving the current state…");
    create_blocking(&ctx.sub(0.05, 0.4), inst, "Before restoring snapshot", false)?;
    let game = ctx.paths.game_dir(inst);
    ctx.report(0.45, "Removing current mods and configuration…");
    for d in DIRS {
        let p = game.join(d);
        if p.exists() {
            fs::remove_dir_all(&p).map_err(|e| Error::msg(format!("Cannot delete {}: {e} (is the game closed?)", p.display())))?;
        }
    }
    for f in FILES {
        let _ = fs::remove_file(game.join(f));
    }
    ctx.report(0.5, "Restoring files…");
    let tmp = ctx.paths.tmp.join(format!("snap-{inst}-{id}"));
    let _ = fs::remove_dir_all(&tmp);
    crate::zipx::extract_zip(&zp, &tmp, 0, None, &ctx.cancel, None)?;
    // game files
    let g = tmp.clone();
    let mut moved = vec![];
    for d in DIRS.iter().chain(FILES.iter()) {
        let s = g.join(d);
        if s.exists() {
            let t = game.join(d);
            if let Some(p) = t.parent() {
                fs::create_dir_all(p)?;
            }
            moved.push((s, t));
        }
    }
    fs::create_dir_all(&game)?;
    for (s, t) in moved {
        if fs::rename(&s, &t).is_err() {
            copy_all(&s, &t)?;
        }
    }
    // pack metadata
    let idir = ctx.paths.instance_dir(inst);
    if tmp.join("__glass/pack-lock.json").is_file() {
        let _ = fs::copy(tmp.join("__glass/pack-lock.json"), idir.join("pack-lock.json"));
    }
    if let Ok(b) = fs::read(tmp.join("__glass/instance.json")) {
        if let (Ok(old), Some(mut cur)) = (serde_json::from_slice::<crate::store::Instance>(&b), crate::store::read_json::<crate::store::Instance>(&idir.join("instance.json"))) {
            cur.pack_version = old.pack_version;
            cur.cf = old.cf;
            cur.mr = old.mr;
            cur.gh = old.gh;
            let _ = crate::store::write_json_atomic(&idir.join("instance.json"), &cur);
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    ctx.report(1.0, "Done");
    crate::linfo!("Restored snapshot {id} of instance {inst}.");
    Ok(())
}

fn copy_all(s: &Path, t: &Path) -> Result<()> {
    if s.is_dir() {
        fs::create_dir_all(t)?;
        for e in fs::read_dir(s)?.flatten() {
            copy_all(&e.path(), &t.join(e.file_name()))?;
        }
    } else {
        fs::copy(s, t)?;
    }
    Ok(())
}

/// For automatic snapshots before a risky operation; a failure should not block the operation, only warn.
pub fn auto(ctx: &Ctx, inst: &str, reason: &str) {
    if let Err(e) = create_blocking(&ctx.sub(0.0, 0.0), inst, reason, false) {
        crate::lwarn!("Could not take a snapshot before the change ({reason}): {e}");
    }
}
