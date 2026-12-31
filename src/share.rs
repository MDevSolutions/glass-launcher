//! Sharing a pack with friends by link. The pack is a small public file on the player's own GitHub (repository
//! `glass-packs`): which mods from Modrinth and CurseForge it has, with their checksums – never the mods themselves.
//!
//! What comes from somebody else's file is not trusted: only files from the two mod sites are downloaded, only into the
//! content folders, and nothing is installed before the player has seen the preview.
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::Path;

use base64::Engine;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::files::Mode;
use crate::github::{valid_name, Gh};
use crate::modpack::{self, InstallResult, LockEntry, PackFailure};
use crate::store::{Instance, LoaderRef, Store};
use crate::{linfo, lwarn, mods, snapshot};

pub const REPO: &str = "glass-packs";
const FORMAT: u32 = 1;
const MAX_FILES: usize = 1500;
/// Settings folders of mods that may travel with a pack (no scripts: those are programs).
const CONFIG_DIRS: [&str; 2] = ["config", "defaultconfigs"];
const MAX_CONFIG_ZIP: usize = 3 * 1024 * 1024;
const MAX_CONFIG: u64 = 40 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Pack {
    pub format: u32,
    pub name: String,
    pub author: String,
    pub note: String,
    pub version: u32,
    pub updated: i64,
    pub mc: String,
    pub loader: Option<LoaderRef>,
    pub ram: Option<u32>,
    pub files: Vec<LockEntry>,
    /// Files added by hand, which cannot be downloaded from anywhere.
    pub manual: Vec<String>,
    /// Mod settings: a zip as base64 (only when the author chose so).
    pub config: String,
}

/// `glass://pack/user/slug`, `user/slug` or the address of the file on GitHub.
pub fn parse_ref(t: &str) -> Option<(String, String)> {
    let t = t.trim().split(['?', '#']).next()?.trim_end_matches('/');
    let low = t.to_ascii_lowercase();
    let parts: Vec<&str> = if low.starts_with("glass://pack/") {
        t[13..].split('/').collect()
    } else if low.starts_with("https://github.com/") || low.starts_with("https://raw.githubusercontent.com/") {
        let p: Vec<&str> = t.split('/').skip(3).collect();
        if p.len() < 4 || p[1] != REPO {
            return None;
        }
        vec![p[0], p[p.len() - 1].strip_suffix(".json")?]
    } else {
        t.split('/').collect()
    };
    let [user, slug] = parts[..] else { return None };
    (valid_name(user) && valid_name(slug)).then(|| (user.to_string(), slug.to_string()))
}

pub fn link(user: &str, slug: &str) -> String {
    format!("glass://pack/{user}/{slug}")
}

fn local_test(u: &str) -> bool {
    cfg!(debug_assertions) && u.starts_with("http://127.0.0.1:")
}

fn trusted(u: &str) -> bool {
    ["https://cdn.modrinth.com/", "https://edge.forgecdn.net/", "https://mediafilez.forgecdn.net/"].iter().any(|h| u.starts_with(h)) || local_test(u)
}

fn plain_file_name(n: &str) -> bool {
    let l = n.to_lowercase();
    n.len() < 200 && modpack::safe_rel(n) && !n.starts_with('.') && !n.contains(['/', '\\', '"', '<', '>', '|', '*', '?']) && !n.chars().any(char::is_control) && (l.ends_with(".jar") || l.ends_with(".zip"))
}

/// Keeps only what may be shared (and what may be accepted from others). None = this file cannot travel.
fn clean(e: &LockEntry) -> Option<LockEntry> {
    let sha = e.sha1.as_deref().filter(|s| s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit()))?;
    if !mods::FOLDERS.contains(&e.folder.as_str()) || !plain_file_name(&e.file_name) {
        return None;
    }
    let urls: Vec<String> = e.url.iter().chain(e.urls.iter()).filter(|u| trusted(u)).cloned().collect();
    let cf = e.file_id > 0 && (e.source == "curseforge" || e.source.is_empty());
    if urls.is_empty() && !cf {
        return None;
    }
    let https = |u: &Option<String>, hosts: &[&str]| u.clone().filter(|u| hosts.iter().any(|h| u.starts_with(&format!("https://{h}/"))));
    Some(LockEntry {
        name: e.name.chars().take(100).collect(),
        version: e.version.chars().take(100).collect(),
        sha1: Some(sha.to_lowercase()),
        url: urls.first().cloned(),
        urls: vec![],
        icon: https(&e.icon, &["cdn.modrinth.com", "media.forgecdn.net"]),
        site: https(&e.site, &["modrinth.com", "www.curseforge.com"]),
        source: if cf { "curseforge".into() } else { "modrinth".into() },
        kind: modpack::kind_for_folder(&e.folder).into(),
        user: false,
        ..e.clone()
    })
}

fn pack_config(game: &Path) -> Result<String> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut total = 0u64;
    let mut stack: Vec<std::path::PathBuf> = CONFIG_DIRS.iter().map(|d| game.join(d)).collect();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                stack.push(e.path());
            } else if t.is_file() {
                let b = std::fs::read(e.path())?;
                total += b.len() as u64;
                if total > MAX_CONFIG {
                    return Err(Error::msg("The settings of the mods in this pack are too big to share. Share the pack without them."));
                }
                let rel = e.path().strip_prefix(game).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                zw.start_file(rel, opt)?;
                zw.write_all(&b)?;
            }
        }
    }
    let z = zw.finish()?.into_inner();
    if z.len() > MAX_CONFIG_ZIP {
        return Err(Error::msg("The settings of the mods in this pack are too big to share. Share the pack without them."));
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(z))
}

/// Unpacks shared settings. `missing_only`: settings the player already has are not touched.
fn unpack_config(b64: &str, game: &Path, missing_only: bool) -> Result<usize> {
    if b64.is_empty() {
        return Ok(0);
    }
    let bad = || Error::msg("The settings in this shared pack are damaged.");
    let z = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|_| bad())?;
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(z)).map_err(|_| bad())?;
    let (mut left, mut n) = (MAX_CONFIG, 0);
    for i in 0..a.len() {
        let f = a.by_index(i)?;
        let name = f.name()?.replace('\\', "/");
        if name.ends_with('/') || !modpack::safe_rel(&name) || !CONFIG_DIRS.iter().any(|d| name.starts_with(&format!("{d}/"))) {
            continue;
        }
        let to = game.join(&name);
        // the declared size means nothing, so the limit counts what really comes out
        let mut b = vec![];
        f.take(left + 1).read_to_end(&mut b).map_err(|_| bad())?;
        if b.len() as u64 > left {
            return Err(bad());
        }
        left -= b.len() as u64;
        if missing_only && to.exists() {
            continue;
        }
        std::fs::create_dir_all(to.parent().unwrap_or(game))?;
        std::fs::write(&to, b)?;
        n += 1;
    }
    Ok(n)
}

/// The pack file of an instance.
pub fn build(ctx: &Ctx, inst: &Instance, author: &str, note: &str, version: u32, with_config: bool) -> Result<Pack> {
    let lock = modpack::load_lock(ctx, &inst.id).unwrap_or_default();
    let mut p = Pack {
        format: FORMAT,
        name: inst.name.clone(),
        author: author.into(),
        note: note.trim().chars().take(300).collect(),
        version,
        updated: chrono::Utc::now().timestamp_millis(),
        mc: inst.mc_version.clone(),
        loader: inst.loader.clone(),
        ram: inst.ram,
        ..Default::default()
    };
    for e in lock.iter().filter(|e| mods::FOLDERS.contains(&e.folder.as_str())) {
        match clean(e) {
            Some(c) => p.files.push(c),
            None => p.manual.push(e.file_name.clone()),
        }
    }
    p.manual.extend(mods::list(ctx, &inst.id).into_iter().filter(|r| !r.tracked).map(|r| r.file_name));
    p.manual.sort();
    if p.files.len() > MAX_FILES {
        return Err(Error::msg("This pack has too many files to share."));
    }
    if with_config {
        p.config = pack_config(&ctx.paths.game_dir(&inst.id))?;
    }
    Ok(p)
}

/// Checks a file that came from somebody else.
pub fn accept(v: Value) -> Result<Pack> {
    let bad = || Error::msg("This is not a pack shared from Glass Launcher.");
    let mut p: Pack = serde_json::from_value(v).map_err(|_| bad())?;
    if p.format > FORMAT {
        return Err(Error::msg("This pack was shared from a newer launcher. Update Glass Launcher and try again."));
    }
    let id = |s: &str| !s.is_empty() && s.len() < 60 && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'));
    if p.format == 0 || !id(&p.mc) || p.files.len() > MAX_FILES {
        return Err(bad());
    }
    if let Some(l) = &p.loader {
        if !["fabric", "quilt", "forge", "neoforge"].contains(&l.kind.as_str()) || !id(&l.version) {
            return Err(bad());
        }
    }
    p.name = p.name.chars().filter(|c| !c.is_control()).take(60).collect();
    if p.name.trim().is_empty() {
        p.name = "Pack".into();
    }
    p.note = p.note.chars().take(300).collect();
    p.manual = p.manual.into_iter().take(200).map(|m| m.chars().take(120).collect()).collect();
    let mut seen = HashSet::new();
    let mut files = vec![];
    for e in &p.files {
        match clean(e) {
            Some(c) => {
                if seen.insert((c.folder.clone(), c.file_name.to_lowercase())) {
                    files.push(c);
                }
            }
            None => p.manual.push(e.file_name.chars().take(120).collect()),
        }
    }
    p.files = files;
    Ok(p)
}

/// Downloads somebody's pack file.
pub async fn fetch(ctx: &Ctx, user: &str, slug: &str) -> Result<Pack> {
    if !valid_name(user) || !valid_name(slug) {
        return Err(Error::msg("This is not a link to a shared pack."));
    }
    let url = format!("{}/{user}/{REPO}/HEAD/{slug}.json", ctx.ep.github_raw);
    let v = ctx.http.get_json(ctx, &url, &[]).await.map_err(|e| match e {
        Error::Http { status: 404, .. } => Error::msg("This pack was not found. Its author may have stopped sharing it, or there is a typo in the link."),
        e => e,
    })?;
    let mut p = accept(v)?;
    // the name of the account the file was read from cannot be faked
    p.author = user.into();
    Ok(p)
}

/// What the player sees before installing.
pub fn preview(p: &Pack, user: &str, slug: &str) -> Value {
    let of = |k: &str| p.files.iter().filter(|f| f.kind == k).count();
    let names: Vec<&str> = p.files.iter().filter(|f| f.kind == "mod").map(|f| f.name.as_str()).collect();
    json!({
        "user": user, "slug": slug, "name": p.name, "author": p.author, "note": p.note, "version": p.version, "updated": p.updated, "mc": p.mc, "loader": p.loader,
        "mods": of("mod"), "shaders": of("shader"), "resourcepacks": of("resourcepack"), "size": p.files.iter().map(|f| f.size).sum::<u64>(),
        "names": names, "manual": p.manual, "config": !p.config.is_empty(),
    })
}

fn pair(l: &Option<LoaderRef>) -> Option<(String, String)> {
    l.as_ref().map(|l| (l.kind.clone(), l.version.clone()))
}

fn mark(inst: &mut Instance, user: &str, slug: &str, version: u32) {
    inst.extra.insert("share".into(), json!({"user": user, "slug": slug, "version": version}));
}

pub async fn install(ctx: &Ctx, store: &Store, user: &str, slug: &str) -> Result<InstallResult> {
    ctx.report(0.0, "Fetching pack information…");
    let p = fetch(ctx, user, slug).await?;
    let id = store.unique_instance_id(&p.name, chrono::Utc::now().timestamp() as u64);
    let game = ctx.paths.game_dir(&id);
    let res: Result<InstallResult> = async {
        std::fs::create_dir_all(&game)?;
        let v = modpack::verifier(ctx);
        let rt = modpack::prepare_runtime(&ctx.sub(0.02, 0.6), &v, &p.mc, &pair(&p.loader)).await?;
        modpack::save_lock(ctx, &id, &p.files)?;
        let (_, failures) = modpack::sync_pack(&ctx.sub(0.6, 0.97), &v, &p.files, &game, Mode::Fast).await?;
        v.save();
        unpack_config(&p.config, &game, false)?;
        let cap = (crate::app::total_ram_mb() * 65 / 100).max(2048) as u32;
        let mut inst = Instance {
            id: id.clone(),
            name: p.name.clone(),
            mc_version: p.mc.clone(),
            loader: p.loader.clone(),
            version_id: rt.version_id,
            java_major: rt.java_major,
            created: chrono::Utc::now().timestamp_millis(),
            ram: p.ram.map(|r| r.clamp(1024, cap)),
            warnings: failures.len() as u32,
            origin: "custom".into(),
            ..Default::default()
        };
        mark(&mut inst, user, slug, p.version);
        store.save_instance(&inst)?;
        linfo!("Installed the shared pack {user}/{slug}: {} files, {} failed.", p.files.len(), failures.len());
        ctx.report(1.0, "Done!");
        Ok(InstallResult { instance: inst, failures })
    }
    .await;
    if res.is_err() {
        let _ = std::fs::remove_dir_all(ctx.paths.instance_dir(&id));
    }
    res
}

/// Whether the instance was taken from a friend (and can get news from them).
pub fn followed(inst: &Instance) -> bool {
    source_of(inst).is_some()
}

fn source_of(inst: &Instance) -> Option<(String, String, u32)> {
    let s = inst.extra.get("share")?;
    Some((s["user"].as_str()?.into(), s["slug"].as_str()?.into(), s["version"].as_u64().unwrap_or(0) as u32))
}

/// How the files of an instance change when it takes over a pack: (new list, files that go away).
fn merge(old: &[LockEntry], new: &[LockEntry]) -> (Vec<LockEntry>, Vec<LockEntry>) {
    let key = |e: &LockEntry| (e.folder.clone(), if e.pid().is_empty() { e.file_name.clone() } else { e.pid() });
    let before: HashMap<_, &LockEntry> = old.iter().map(|e| (key(e), e)).collect();
    let mut out: Vec<LockEntry> = new
        .iter()
        .map(|e| {
            let mut e = e.clone();
            // a mod the player switched off stays off
            e.disabled |= before.get(&key(&e)).is_some_and(|b| b.disabled);
            e
        })
        .collect();
    let keys: HashSet<_> = new.iter().map(key).collect();
    let names: HashSet<_> = new.iter().map(|e| (e.folder.clone(), e.file_name.clone())).collect();
    out.extend(old.iter().filter(|e| e.user && !keys.contains(&key(e)) && !names.contains(&(e.folder.clone(), e.file_name.clone()))).cloned());
    let kept: HashSet<_> = out.iter().map(|e| (e.folder.clone(), e.disk_name())).collect();
    let gone = old.iter().filter(|e| !kept.contains(&(e.folder.clone(), e.disk_name()))).cloned().collect();
    (out, gone)
}

/// Is there a newer version of a pack taken from a friend? Null for other instances.
pub async fn check(ctx: &Ctx, inst: &Instance) -> Result<Value> {
    let Some((user, slug, have)) = source_of(inst) else { return Ok(Value::Null) };
    let p = fetch(ctx, &user, &slug).await?;
    let old = modpack::load_lock(ctx, &inst.id).unwrap_or_default();
    let (new, gone) = merge(&old, &p.files);
    let pid = |e: &LockEntry| if e.pid().is_empty() { e.file_name.clone() } else { e.pid() };
    let had: HashMap<String, &LockEntry> = old.iter().map(|e| (pid(e), e)).collect();
    let has: HashSet<String> = new.iter().map(pid).collect();
    let added: Vec<&str> = new.iter().filter(|e| !had.contains_key(&pid(e))).map(|e| e.name.as_str()).collect();
    let changed: Vec<&str> = new.iter().filter(|e| had.get(&pid(e)).is_some_and(|o| o.file_name != e.file_name)).map(|e| e.name.as_str()).collect();
    let removed: Vec<&str> = gone.iter().filter(|e| !has.contains(&pid(e))).map(|e| e.name.as_str()).collect();
    Ok(json!({"id": inst.id, "available": p.version > have, "user": user, "version": p.version, "have": have, "note": p.note, "added": added, "changed": changed, "removed": removed, "mc": p.mc, "loader": p.loader}))
}

/// Brings an instance up to date with the friend's pack. The player's own mods, settings and worlds stay.
pub async fn update(ctx: &Ctx, store: &Store, id: &str) -> Result<Vec<PackFailure>> {
    let mut inst = store.get_instance(id)?;
    let (user, slug, _) = source_of(&inst).ok_or_else(|| Error::msg("This instance does not come from a shared pack."))?;
    ctx.report(0.0, "Fetching pack information…");
    let p = fetch(ctx, &user, &slug).await?;
    {
        let (c, i) = (ctx.sub(0.02, 0.15), id.to_string());
        let world = inst.mc_version != p.mc;
        tokio::task::spawn_blocking(move || -> Result<()> {
            snapshot::create_blocking(&c, &i, "Before an update from a friend", false)?;
            if world {
                crate::worlds::backup_all(&c, &i, "Before a version change")?;
            }
            Ok(())
        })
        .await??;
    }
    let v = modpack::verifier(ctx);
    let rt = modpack::prepare_runtime(&ctx.sub(0.15, 0.5), &v, &p.mc, &pair(&p.loader)).await?;
    let old = modpack::load_lock(ctx, id).unwrap_or_default();
    let (new, gone) = merge(&old, &p.files);
    let game = ctx.paths.game_dir(id);
    // first the new files, then the old ones go: an interrupted download leaves a working pack
    let (_, failures) = modpack::sync_pack(&ctx.sub(0.5, 0.96), &v, &new, &game, Mode::Fast).await?;
    v.save();
    for e in gone.iter().filter(|e| modpack::safe_rel(&e.folder) && modpack::safe_rel(&e.file_name)) {
        let _ = std::fs::remove_file(game.join(&e.folder).join(e.disk_name()));
    }
    modpack::save_lock(ctx, id, &new)?;
    unpack_config(&p.config, &game, true)?;
    inst.mc_version = p.mc.clone();
    inst.loader = p.loader.clone();
    inst.version_id = rt.version_id;
    inst.java_major = rt.java_major;
    inst.warnings = failures.len() as u32;
    mark(&mut inst, &user, &slug, p.version);
    store.save_instance(&inst)?;
    linfo!("“{}” updated to version {} of {user}/{slug}.", inst.name, p.version);
    ctx.report(1.0, "Done!");
    Ok(failures)
}

// ───────────────────────── publishing ─────────────────────────

fn gh(store: &Store) -> Result<Gh> {
    let c = store.load_config();
    if c.github_user.is_empty() || c.github_token.is_empty() {
        return Err(Error::msg("Connect your GitHub account first (Saves → Connect). The pack is kept on your own account."));
    }
    Gh::new(&c.github_user, REPO, &crate::auth::unseal(&c.github_token))
}

fn denied(e: Error) -> Error {
    match e {
        Error::Http { status: 403 | 404, .. } => Error::msg("GitHub did not allow this. The token may only have access to the saves repository – disconnect GitHub in Saves and sign in again with the button."),
        e => e,
    }
}

/// Puts the pack on the player's GitHub (creating the public repository the first time).
pub async fn publish(ctx: &Ctx, store: &Store, id: &str, note: &str, with_config: bool) -> Result<Value> {
    let mut inst = store.get_instance(id)?;
    let gh = gh(store)?;
    ctx.report(0.05, "Connecting to GitHub…");
    match gh.repo_info(ctx).await? {
        Some(r) if r.private => return Err(Error::msg("Your GitHub repository “glass-packs” is private, so friends could not see the pack. Make it public on GitHub and try again.")),
        Some(_) => {}
        None => {
            let b = json!({"name": REPO, "private": false, "auto_init": true, "description": "Minecraft packs shared from Glass Launcher (lists of mods, no mod files)."});
            gh.call(ctx, Method::POST, "/user/repos", Some(&b)).await.map_err(denied)?;
        }
    }
    let mine = inst.extra.get("shared").cloned().filter(|s| s["user"].as_str() == Some(gh.user.as_str()));
    let mut slug = mine.as_ref().and_then(|s| s["slug"].as_str()).map(String::from).unwrap_or_else(|| crate::store::slugify(&inst.name));
    let mut sha = gh.file_sha(ctx, &format!("{slug}.json")).await?;
    if mine.is_none() && sha.is_some() {
        // another pack already has this name
        slug = format!("{slug}-{:x}", chrono::Utc::now().timestamp());
        sha = None;
    }
    let version = mine.as_ref().and_then(|s| s["version"].as_u64()).unwrap_or(0) as u32 + 1;
    let (c, i, user, n) = (ctx.clone(), inst.clone(), gh.user.clone(), note.to_string());
    let p = tokio::task::spawn_blocking(move || build(&c, &i, &user, &n, version, with_config)).await??;
    ctx.report(0.5, "Uploading the pack…");
    let msg = if version == 1 { format!("Share {}", inst.name) } else { format!("Update {} to version {version}", inst.name) };
    gh.file_put(ctx, &format!("{slug}.json"), &serde_json::to_vec_pretty(&p)?, &msg, sha.as_deref()).await.map_err(denied)?;
    inst.extra.insert("shared".into(), json!({"user": gh.user, "slug": slug, "version": version, "note": p.note, "config": with_config, "at": p.updated}));
    store.save_instance(&inst)?;
    linfo!("Shared “{}” as {}/{slug}, version {version} ({} files, {} by hand).", inst.name, gh.user, p.files.len(), p.manual.len());
    ctx.report(1.0, "Done!");
    Ok(json!({"link": link(&gh.user, &slug), "code": format!("{}/{slug}", gh.user), "version": version, "files": p.files.len(), "manual": p.manual}))
}

/// Takes the pack off GitHub. Friends keep what they installed, they just get no more updates.
pub async fn unpublish(ctx: &Ctx, store: &Store, id: &str) -> Result<()> {
    let mut inst = store.get_instance(id)?;
    let Some(slug) = inst.extra.get("shared").and_then(|s| s["slug"].as_str()).map(String::from) else { return Ok(()) };
    let gh = gh(store)?;
    let path = format!("{slug}.json");
    match gh.file_sha(ctx, &path).await? {
        Some(sha) => gh.file_delete(ctx, &path, &format!("Stop sharing {}", inst.name), &sha).await.map_err(denied)?,
        None => lwarn!("The shared pack {slug} is no longer on GitHub."),
    }
    inst.extra.remove("shared");
    store.save_instance(&inst)
}
