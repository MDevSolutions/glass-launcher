//! Worlds of an instance: list (from `level.dat`), local copies with history, copying and moving between instances.
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::{linfo, lwarn};

/// How many automatic copies of one world are kept (manual ones are never removed automatically).
pub const KEEP: usize = 8;

// ───────────────────────── level.dat ─────────────────────────

struct Nbt<'a> {
    b: &'a [u8],
    i: usize,
}

impl Nbt<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let end = self.i.checked_add(n)?;
        let s = self.b.get(self.i..end)?;
        self.i = end;
        Some(s)
    }
    fn int(&mut self, n: usize) -> Option<i64> {
        let s = self.take(n)?;
        let neg = s[0] & 0x80 != 0;
        Some(s.iter().fold(if neg { -1i64 } else { 0 }, |a, x| (a << 8) | *x as i64))
    }
    fn string(&mut self) -> Option<String> {
        let n = self.int(2)? as u16 as usize;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn len(&mut self) -> Option<usize> {
        usize::try_from(self.int(4)?).ok()
    }
    /// Scalars, strings and compounds are kept; lists and arrays are only skipped over (not needed, can be huge).
    fn value(&mut self, tag: u8, depth: u32) -> Option<Value> {
        if depth > 64 {
            return None;
        }
        Some(match tag {
            1 => json!(self.int(1)?),
            2 => json!(self.int(2)?),
            3 => json!(self.int(4)?),
            4 => json!(self.int(8)?),
            5 => json!(f32::from_be_bytes(self.take(4)?.try_into().ok()?)),
            6 => json!(f64::from_be_bytes(self.take(8)?.try_into().ok()?)),
            7 => {
                let n = self.len()?;
                self.take(n)?;
                Value::Null
            }
            8 => json!(self.string()?),
            9 => {
                let t = self.take(1)?[0];
                let n = self.len()?;
                if t != 0 {
                    for _ in 0..n {
                        self.value(t, depth + 1)?;
                    }
                }
                Value::Null
            }
            10 => {
                let mut m = Map::new();
                loop {
                    let t = self.take(1)?[0];
                    if t == 0 {
                        break;
                    }
                    let k = self.string()?;
                    let v = self.value(t, depth + 1)?;
                    m.insert(k, v);
                }
                Value::Object(m)
            }
            11 | 12 => {
                let n = self.len()?.checked_mul(if tag == 11 { 4 } else { 8 })?;
                self.take(n)?;
                Value::Null
            }
            _ => return None,
        })
    }
}

/// The `Data` compound of a `level.dat`.
pub fn read_level(p: &Path) -> Option<Value> {
    let f = fs::File::open(p).ok()?;
    let mut raw = vec![];
    flate2::read::GzDecoder::new(f).take(32 * 1024 * 1024).read_to_end(&mut raw).ok()?;
    let mut n = Nbt { b: &raw, i: 0 };
    if n.take(1)?[0] != 10 {
        return None;
    }
    n.string()?;
    let root = n.value(10, 0)?;
    Some(root["Data"].clone()).filter(Value::is_object)
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub folder: String,
    pub name: String,
    /// "survival" | "creative" | "adventure" | "spectator" | "hardcore" | ""
    pub mode: String,
    pub last_played: i64,
    pub version: String,
    pub cheats: bool,
    pub size: u64,
    /// `icon.png` as a data URI.
    pub icon: Option<String>,
    pub copies: usize,
    pub last_copy: i64,
}

fn saves_dir(ctx: &Ctx, inst: &str) -> PathBuf {
    ctx.paths.game_dir(inst).join("saves")
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty() && n != "." && n != ".." && !n.contains(['/', '\\', ':']) && n.len() < 200
}

/// Folder of an existing world (checks the name).
pub fn world_dir(ctx: &Ctx, inst: &str, world: &str) -> Result<PathBuf> {
    let d = saves_dir(ctx, inst).join(world);
    if !valid_name(world) || !d.is_dir() {
        return Err(Error::msg(format!("World not found: {world}")));
    }
    Ok(d)
}

/// Total size and the newest modification time (ms).
fn stat_dir(p: &Path) -> (u64, i64) {
    let (mut size, mut newest) = (0, 0);
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                let (s, n) = stat_dir(&e.path());
                size += s;
                newest = newest.max(n);
            } else if e.file_name() != "session.lock" {
                size += md.len();
                let t = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
                newest = newest.max(t);
            }
        }
    }
    (size, newest)
}

pub fn names(ctx: &Ctx, inst: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(saves_dir(ctx, inst)).map(|r| r.flatten().filter(|e| e.path().join("level.dat").is_file()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| !n.starts_with(".glass")).collect()).unwrap_or_default();
    v.sort();
    v
}

pub fn list(ctx: &Ctx, inst: &str) -> Vec<World> {
    let mut v: Vec<World> = names(ctx, inst)
        .into_iter()
        .map(|folder| {
            let dir = saves_dir(ctx, inst).join(&folder);
            let d = read_level(&dir.join("level.dat")).unwrap_or(Value::Null);
            let (size, newest) = stat_dir(&dir);
            let mode = if d["hardcore"].as_i64() == Some(1) {
                "hardcore"
            } else {
                match d["GameType"].as_i64() {
                    Some(0) => "survival",
                    Some(1) => "creative",
                    Some(2) => "adventure",
                    Some(3) => "spectator",
                    _ => "",
                }
            };
            let icon = fs::read(dir.join("icon.png")).ok().filter(|b| b.len() < 512 * 1024).map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)));
            let copies = copies(ctx, inst, &folder);
            World {
                name: d["LevelName"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(&folder).to_string(),
                mode: mode.into(),
                last_played: d["LastPlayed"].as_i64().filter(|t| *t > 0).unwrap_or(newest),
                version: d["Version"]["Name"].as_str().unwrap_or("").into(),
                cheats: d["allowCommands"].as_i64() == Some(1),
                size,
                icon,
                last_copy: copies.first().map(|c| c.created).unwrap_or(0),
                copies: copies.len(),
                folder,
            }
        })
        .collect();
    v.sort_by_key(|w| -w.last_played);
    v
}

// ───────────────────────── copies ─────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Copy {
    #[serde(skip_deserializing)]
    pub id: String,
    pub reason: String,
    pub created: i64,
    pub manual: bool,
    #[serde(skip_deserializing)]
    pub size: u64,
}

pub fn copies_root(ctx: &Ctx, inst: &str) -> PathBuf {
    ctx.paths.data.join("world-copies").join(inst)
}

fn copy_file(ctx: &Ctx, inst: &str, world: &str, id: &str) -> Result<PathBuf> {
    let p = copies_root(ctx, inst).join(world).join(format!("{id}.zip"));
    if !valid_name(world) || !valid_name(id) || !p.is_file() {
        return Err(Error::msg("This world copy no longer exists."));
    }
    Ok(p)
}

/// Copies of one world, newest first.
pub fn copies(ctx: &Ctx, inst: &str, world: &str) -> Vec<Copy> {
    if !valid_name(world) {
        return vec![];
    }
    let mut v: Vec<Copy> = fs::read_dir(copies_root(ctx, inst).join(world))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if p.extension()?.to_str()? != "zip" {
                        return None;
                    }
                    let mut c: Copy = serde_json::from_slice(&crate::zipx::read_entry(&p, "__glass/copy.json").ok()??).ok()?;
                    c.id = p.file_stem()?.to_str()?.to_string();
                    c.size = e.metadata().map(|m| m.len()).unwrap_or(0);
                    Some(c)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.created.cmp(&a.created).then(b.id.cmp(&a.id)));
    v
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if e.file_type()?.is_dir() {
            walk(root, &p, out)?;
        } else if e.file_name() != "session.lock" {
            let rel = p.strip_prefix(root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            out.push((p, rel));
        }
    }
    Ok(())
}

/// Saves a copy of a world. An automatic copy is skipped (None) when nothing changed since the previous one.
pub fn backup(ctx: &Ctx, inst: &str, world: &str, reason: &str, manual: bool) -> Result<Option<Copy>> {
    let src = world_dir(ctx, inst, world)?;
    let before = copies(ctx, inst, world);
    if !manual && before.first().map(|c| stat_dir(&src).1 < c.created).unwrap_or(false) {
        return Ok(None);
    }
    let dir = copies_root(ctx, inst).join(world);
    fs::create_dir_all(&dir)?;
    let now = chrono::Utc::now();
    let mut id = now.format("%Y%m%d-%H%M%S").to_string();
    while dir.join(format!("{id}.zip")).exists() {
        id.push('x');
    }
    let mut c = Copy { id: id.clone(), reason: reason.into(), created: now.timestamp_millis(), manual, size: 0 };
    let part = dir.join(format!("{id}.part"));
    let res = (|| -> Result<()> {
        let mut files = vec![];
        walk(&src, &src, &mut files)?;
        let mut zw = zip::ZipWriter::new(std::io::BufWriter::new(fs::File::create(&part)?));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true);
        let defl = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(true);
        zw.start_file("__glass/copy.json", defl)?;
        zw.write_all(&serde_json::to_vec(&c)?)?;
        let total = files.len().max(1);
        for (i, (p, rel)) in files.iter().enumerate() {
            ctx.check()?;
            // region files are already compressed inside, but still have padding worth squeezing
            zw.start_file(rel.as_str(), if rel.ends_with(".png") { stored } else { defl })?;
            std::io::copy(&mut fs::File::open(p)?, &mut zw)?;
            if i % 8 == 0 {
                ctx.report((i + 1) as f64 / total as f64, "Copying the world…");
            }
        }
        zw.finish()?.flush()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let fin = dir.join(format!("{id}.zip"));
    fs::rename(&part, &fin)?;
    c.size = fs::metadata(&fin).map(|m| m.len()).unwrap_or(0);
    for old in copies(ctx, inst, world).iter().filter(|c| !c.manual).skip(KEEP) {
        let _ = fs::remove_file(dir.join(format!("{}.zip", old.id)));
    }
    linfo!("Copy of the world “{world}” ({inst}): {reason}, {} B", c.size);
    Ok(Some(c))
}

/// Copies every world of an instance. Returns how many copies were made; the first error stops everything (nothing may
/// touch the worlds when a copy failed).
pub fn backup_all(ctx: &Ctx, inst: &str, reason: &str) -> Result<usize> {
    let list = names(ctx, inst);
    let (mut n, total) = (0, list.len().max(1) as f64);
    for (i, w) in list.iter().enumerate() {
        if backup(&ctx.sub(i as f64 / total, (i + 1) as f64 / total), inst, w, reason, false)?.is_some() {
            n += 1;
        }
    }
    Ok(n)
}

/// Puts a copy back in place of the world (its current state is copied first).
pub fn restore(ctx: &Ctx, inst: &str, world: &str, id: &str) -> Result<()> {
    let zip = copy_file(ctx, inst, world, id)?;
    let dst = saves_dir(ctx, inst).join(world);
    if dst.is_dir() {
        // hold on to the copy being restored: the one made now may push out the oldest
        let keep = zip.with_extension("keep");
        fs::copy(&zip, &keep)?;
        let r = backup(&ctx.sub(0.0, 0.5), inst, world, "Before restoring", false);
        if !zip.exists() {
            let _ = fs::rename(&keep, &zip);
        }
        let _ = fs::remove_file(&keep);
        r?;
    }
    let stage = saves_dir(ctx, inst).join(".glass-restore");
    let old = saves_dir(ctx, inst).join(".glass-old");
    let _ = fs::remove_dir_all(&stage);
    let _ = fs::remove_dir_all(&old);
    fs::create_dir_all(&stage)?;
    crate::zipx::extract_zip(&zip, &stage, 0, Some(&|n: &str| !n.starts_with("__glass/")), &ctx.cancel, Some(&|p| ctx.report(0.5 + p * 0.45, "Restoring the world…")))?;
    if !stage.join("level.dat").is_file() {
        let _ = fs::remove_dir_all(&stage);
        return Err(Error::msg("This copy is damaged (it has no level.dat). The world was not changed."));
    }
    if dst.is_dir() {
        fs::rename(&dst, &old)?;
    }
    if let Err(e) = fs::rename(&stage, &dst) {
        if old.is_dir() {
            let _ = fs::rename(&old, &dst);
        }
        return Err(e.into());
    }
    let _ = fs::remove_dir_all(&old);
    linfo!("World “{world}” ({inst}) restored from the copy {id}.");
    Ok(())
}

pub fn delete_copy(ctx: &Ctx, inst: &str, world: &str, id: &str) -> Result<()> {
    fs::remove_file(copy_file(ctx, inst, world, id)?)?;
    Ok(())
}

fn free_name(dir: &Path, name: &str) -> String {
    if !dir.join(name).exists() {
        return name.into();
    }
    (2..).map(|n| format!("{name} ({n})")).find(|n| !dir.join(n).exists()).unwrap_or_default()
}

/// Copies (or moves) a world to another instance, or duplicates it within the same one. Returns the new folder name.
pub fn transfer(ctx: &Ctx, from: &str, world: &str, to: &str, mv: bool) -> Result<String> {
    let src = world_dir(ctx, from, world)?;
    if mv && from == to {
        return Ok(world.into());
    }
    let dst_dir = saves_dir(ctx, to);
    fs::create_dir_all(&dst_dir)?;
    let name = free_name(&dst_dir, world);
    if mv && fs::rename(&src, dst_dir.join(&name)).is_ok() {
        return Ok(name);
    }
    ctx.report(0.1, "Copying the world…");
    let part = dst_dir.join(".glass-copy");
    let _ = fs::remove_dir_all(&part);
    if let Err(e) = crate::modpack::copy_dir(&src, &part, &ctx.cancel) {
        let _ = fs::remove_dir_all(&part);
        return Err(e);
    }
    let _ = fs::remove_file(part.join("session.lock"));
    fs::rename(&part, dst_dir.join(&name))?;
    if mv {
        if let Err(e) = fs::remove_dir_all(&src) {
            lwarn!("The world was copied, but the original could not be removed: {e}");
        }
    }
    Ok(name)
}

/// Deletes a world; a last copy stays among the copies, so it can be brought back.
pub fn delete(ctx: &Ctx, inst: &str, world: &str) -> Result<()> {
    let d = world_dir(ctx, inst, world)?;
    backup(ctx, inst, world, "Before deleting", true)?;
    fs::remove_dir_all(d)?;
    Ok(())
}

pub fn is_datapack(p: &Path) -> bool {
    let Ok(z) = fs::File::open(p).map_err(|_| ()).and_then(|f| zip::ZipArchive::new(f).map_err(|_| ())) else { return false };
    let has = |f: &dyn Fn(&str) -> bool| z.file_names().any(|n| n.as_ref().map(|n| f(n)).unwrap_or(false));
    has(&|n| n == "pack.mcmeta") && has(&|n| n.starts_with("data/"))
}

/// Worlds that exist only as copies (deleted ones).
pub fn deleted(ctx: &Ctx, inst: &str) -> Vec<Value> {
    let live = names(ctx, inst);
    fs::read_dir(copies_root(ctx, inst))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| !live.contains(n))
                .filter_map(|n| {
                    let c = copies(ctx, inst, &n);
                    let f = c.first()?;
                    Some(json!({"folder": n, "copies": c.len(), "lastCopy": f.created}))
                })
                .collect()
        })
        .unwrap_or_default()
}
