//! Synchronisation of saves (worlds) with a private GitHub repository.
//!
//! Safety rules:
//! * we only upload to a PRIVATE repository (checked on every operation),
//! * the unit of synchronisation is a whole world; when it changed on both sides that is a conflict, which the
//!   user resolves (we never mix files from two different histories of a world),
//! * three-way comparison (local / GitHub / last common version),
//! * every local file that would be overwritten or deleted goes to a backup first,
//! * downloaded files are verified with a SHA-1 checksum (Git) and swapped in only after everything is downloaded, with rollback on error,
//! * an upload is a plain commit (no force-push) – the whole history stays on GitHub.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::github::{blob_sha, Gh, RepoInfo};
use crate::store::{slugify, write_json_atomic, Instance, Store};
use crate::{linfo, lwarn};

const META: &str = ".glass-world.json";
const KEEP_BACKUPS: usize = 10;

pub fn part_size() -> u64 {
    std::env::var("GLASS_SYNC_PART").ok().and_then(|v| v.parse().ok()).filter(|v| *v >= 16).unwrap_or(32 * 1024 * 1024)
}

fn excluded(name: &str) -> bool {
    matches!(name, "session.lock" | ".DS_Store" | "Thumbs.db" | "desktop.ini") || name == META || name.ends_with(".part")
}

/// A relative path that is safe on every system (repository content is treated as untrusted).
pub fn safe_rel(p: &str) -> bool {
    !p.is_empty()
        && p.split('/').all(|c| {
            !c.is_empty() && c != "." && c != ".." && !c.chars().any(|ch| ch.is_control() || matches!(ch, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) && !c.ends_with(' ') && !c.ends_with('.')
        })
}

// ---------------------------------------------------------------- state
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct WorldState {
    pub base: BTreeMap<String, String>,
    pub commit: String,
    pub synced: i64,
    pub inst_id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct CacheEnt {
    size: u64,
    mtime: i64,
    shas: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct State {
    pub repo: String,
    pub device_id: String,
    pub worlds: HashMap<String, WorldState>,
    cache: HashMap<String, CacheEnt>,
    uploaded: HashSet<String>,
}

fn state_path(ctx: &Ctx) -> PathBuf {
    ctx.paths.data.join("sync").join("state.json")
}

pub fn load_state(ctx: &Ctx) -> State {
    std::fs::read_to_string(state_path(ctx)).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
}

fn save_state(ctx: &Ctx, st: &State) -> Result<()> {
    write_json_atomic(&state_path(ctx), st)
}

fn device_name(store: &Store) -> String {
    let c = store.load_config();
    if !c.device_name.trim().is_empty() {
        return c.device_name.trim().to_string();
    }
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "computer".into())
}

fn ensure_device_id(st: &mut State) {
    if st.device_id.is_empty() {
        use sha1::{Digest, Sha1};
        let mut h = Sha1::new();
        h.update(chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0).to_string().as_bytes());
        h.update(std::process::id().to_string().as_bytes());
        h.update(format!("{:p}", &h as *const _).as_bytes());
        st.device_id = crate::net::hex(&h.finalize())[..12].to_string();
    }
}

// ---------------------------------------------------------------- local worlds
#[derive(Clone, Debug)]
pub struct LocalWorld {
    pub inst: Instance,
    pub name: String,
    pub dir: PathBuf,
    pub key: String,
}

fn inst_slug(i: &Instance) -> String {
    let s = slugify(&i.name);
    if s.is_empty() { "instance".into() } else { s }
}

pub fn local_worlds(ctx: &Ctx, store: &Store, st: &State) -> Vec<LocalWorld> {
    let mut out = vec![];
    for inst in store.list_instances() {
        let saves = ctx.paths.game_dir(&inst.id).join("saves");
        let Ok(rd) = std::fs::read_dir(&saves) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let key = st.worlds.iter().find(|(_, w)| w.inst_id == inst.id && w.name == name).map(|(k, _)| k.clone()).unwrap_or_else(|| format!("{}/{}", inst_slug(&inst), name));
            out.push(LocalWorld { inst: inst.clone(), name, dir: e.path(), key });
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct LFile {
    pub rel: String,
    pub path: PathBuf,
    pub offset: u64,
    pub len: u64,
    pub sha: String,
}

fn mtime_ms(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn read_range(path: &Path, offset: u64, len: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    f.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; len as usize];
    f.read_exact(&mut buf)?;
    Ok(buf)
}

/// Scans a world. Map key = the name stored in the repository (large files are split into `.glpart.NNNN` parts).
fn scan_world(dir: &Path, cache: &mut HashMap<String, CacheEnt>, deep: bool, cancel: &tokio_util::sync::CancellationToken) -> Result<BTreeMap<String, LFile>> {
    let mut out = BTreeMap::new();
    let part = part_size();
    let now = chrono::Utc::now().timestamp_millis();
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((d, prefix)) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let e = e?;
            let name = e.file_name().to_string_lossy().to_string();
            let md = std::fs::symlink_metadata(e.path())?;
            if md.file_type().is_symlink() {
                lwarn!("Skipping symbolic link: {}", e.path().display());
                continue;
            }
            let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if md.is_dir() {
                stack.push((e.path(), rel));
                continue;
            }
            if excluded(&name) {
                continue;
            }
            if !safe_rel(&rel) {
                return Err(Error::msg(format!("File \"{rel}\" has a name that cannot be synchronised safely (forbidden characters). Rename it or remove it from the world.")));
            }
            let (size, mt) = (md.len(), mtime_ms(&md));
            let ck = e.path().to_string_lossy().to_string();
            let nparts = if size > part { size.div_ceil(part) } else { 1 };
            let cached = cache.get(&ck).filter(|c| !deep && c.size == size && c.mtime == mt && now - mt > 3000 && c.shas.len() as u64 == nparts).map(|c| c.shas.clone());
            let shas = match cached {
                Some(s) => s,
                None => {
                    let mut v = vec![];
                    for i in 0..nparts {
                        let off = i * part;
                        let len = (size - off).min(part);
                        let data = read_range(&e.path(), off, len)?;
                        v.push(blob_sha(&data));
                    }
                    cache.insert(ck, CacheEnt { size, mtime: mt, shas: v.clone() });
                    v
                }
            };
            for (i, sha) in shas.iter().enumerate() {
                let off = i as u64 * part;
                let len = (size - off).min(part);
                let key = if nparts > 1 { format!("{rel}.glpart.{i:04}") } else { rel.clone() };
                out.insert(key.clone(), LFile { rel: key, path: e.path(), offset: off, len, sha: sha.clone() });
            }
        }
    }
    Ok(out)
}

fn shas(m: &BTreeMap<String, LFile>) -> BTreeMap<String, String> {
    m.iter().map(|(k, v)| (k.clone(), v.sha.clone())).collect()
}

fn base_rel(key: &str) -> (String, Option<usize>) {
    if let Some((b, n)) = key.rsplit_once(".glpart.") {
        if n.len() == 4 {
            if let Ok(i) = n.parse::<usize>() {
                return (b.to_string(), Some(i));
            }
        }
    }
    (key.to_string(), None)
}

// ---------------------------------------------------------------- remote
#[derive(Default, Clone, Debug)]
pub struct RWorld {
    pub files: BTreeMap<String, (String, u64)>,
    pub meta_sha: Option<String>,
    pub bad: Vec<String>,
}
impl RWorld {
    fn shas(&self) -> BTreeMap<String, String> {
        self.files.iter().map(|(k, v)| (k.clone(), v.0.clone())).collect()
    }
    fn size(&self) -> u64 {
        self.files.values().map(|v| v.1).sum()
    }
}

pub struct Remote {
    pub gh: Gh,
    pub branch: String,
    pub commit: String,
    pub tree: String,
    pub worlds: BTreeMap<String, RWorld>,
}

pub async fn open_repo(ctx: &Ctx, store: &Store) -> Result<(Gh, RepoInfo)> {
    let c = store.load_config();
    if c.github_user.is_empty() || c.github_repo.is_empty() || c.github_token.is_empty() {
        return Err(Error::msg("Synchronisation is not configured. Fill in your GitHub details in Settings."));
    }
    let gh = Gh::new(&c.github_user, &c.github_repo, &crate::auth::unseal(&c.github_token))?;
    let info = gh.repo_info(ctx).await?.ok_or_else(|| Error::msg(format!("Repository {}/{} does not exist or the token has no access to it.", c.github_user, c.github_repo)))?;
    if !info.private {
        return Err(Error::msg(format!("Repository {}/{} is PUBLIC. Refusing to upload saves until it is private (Settings → \"Make private\" or change it on GitHub).", c.github_user, c.github_repo)));
    }
    Ok((gh, info))
}

pub async fn fetch_remote(ctx: &Ctx, store: &Store) -> Result<Remote> {
    let (gh, info) = open_repo(ctx, store).await?;
    let (commit, tree) = gh.head(ctx, &info.branch).await?;
    let worlds = read_worlds(ctx, &gh, &tree).await?;
    Ok(Remote { gh, branch: info.branch, commit, tree, worlds })
}

async fn read_worlds(ctx: &Ctx, gh: &Gh, tree: &str) -> Result<BTreeMap<String, RWorld>> {
    let mut worlds: BTreeMap<String, RWorld> = BTreeMap::new();
    let root = gh.tree_children(ctx, tree).await?;
    if let Some((_, _, saves)) = root.iter().find(|(n, t, _)| n == "saves" && t == "tree") {
        for e in gh.tree_recursive(ctx, saves).await? {
            let parts: Vec<&str> = e.path.splitn(3, '/').collect();
            if parts.len() < 3 {
                continue;
            }
            let key = format!("{}/{}", parts[0], parts[1]);
            let w = worlds.entry(key).or_default();
            if parts[2] == META {
                w.meta_sha = Some(e.sha);
            } else if !safe_rel(parts[2]) || !safe_rel(parts[0]) || !safe_rel(parts[1]) {
                w.bad.push(e.path);
            } else {
                w.files.insert(parts[2].to_string(), (e.sha, e.size));
            }
        }
    }
    Ok(worlds)
}

/// One world of an instance compared with the cloud (the light version of `status`, for automatic synchronisation).
pub struct InstWorld {
    pub key: String,
    pub name: String,
    pub state: St,
    pub local_bytes: u64,
    pub push_bytes: u64,
    pub pull_bytes: u64,
    pub local_mtime: i64,
    /// Description from the repository (read only for conflicts).
    pub meta: Value,
}

pub async fn instance_states(ctx: &Ctx, store: &Store, inst: &str) -> Result<Vec<InstWorld>> {
    let mut st = load_state(ctx);
    let cfg = store.load_config();
    let repo_id = format!("{}/{}", cfg.github_user, cfg.github_repo);
    if st.repo != repo_id {
        st.worlds.clear();
        st.uploaded.clear();
        st.repo = repo_id;
    }
    let all = local_worlds(ctx, store, &st);
    let taken: HashSet<String> = all.iter().map(|l| l.key.clone()).collect();
    let locals: Vec<LocalWorld> = all.into_iter().filter(|l| l.inst.id == inst && l.dir.join("level.dat").is_file()).collect();
    ctx.report(0.05, "Checking the cloud…");
    let remote = fetch_remote(ctx, store).await?;
    let mut out = vec![];
    // worlds made on another computer. One that was here before (it has a sync state) was deleted here on purpose.
    // With several instances of the same name nobody knows which one it belongs to – that is for the Saves view.
    let slug = inst_slug(&store.get_instance(inst)?);
    if store.list_instances().iter().filter(|i| inst_slug(i) == slug).count() == 1 {
        for (key, w) in &remote.worlds {
            let Some((sl, name)) = key.split_once('/') else { continue };
            if sl == slug && !taken.contains(key) && !st.worlds.contains_key(key) && w.bad.is_empty() && w.files.contains_key("level.dat") {
                out.push(InstWorld { key: key.clone(), name: name.into(), state: St::RemoteOnly, local_bytes: 0, push_bytes: 0, pull_bytes: w.size(), local_mtime: 0, meta: Value::Null });
            }
        }
    }
    for l in locals {
        ctx.check()?;
        let (dir, mut cache, cancel) = (l.dir.clone(), std::mem::take(&mut st.cache), ctx.cancel.clone());
        let (res, cache) = tokio::task::spawn_blocking(move || {
            let r = scan_world(&dir, &mut cache, false, &cancel);
            (r, cache)
        })
        .await?;
        st.cache = cache;
        let files = res?;
        let lmap = shas(&files);
        let rw = remote.worlds.get(&l.key);
        let rmap = rw.map(|w| w.shas());
        let Some(state) = classify(Some(&lmap), rmap.as_ref(), st.worlds.get(&l.key).map(|w| &w.base)) else { continue };
        let empty = BTreeMap::new();
        let bytes = |v: Value| v["bytes"].as_u64().unwrap_or(0);
        let meta = match (state, rw) {
            (St::Conflict, Some(w)) => read_meta(ctx, &remote.gh, w).await.unwrap_or(Value::Null),
            _ => Value::Null,
        };
        out.push(InstWorld {
            state,
            local_bytes: files.values().map(|f| f.len).sum(),
            push_bytes: bytes(diff_stats(&lmap, |k| files.get(k).map(|f| f.len).unwrap_or(0), rmap.as_ref())),
            pull_bytes: bytes(diff_stats(rmap.as_ref().unwrap_or(&empty), |k| rw.and_then(|w| w.files.get(k)).map(|f| f.1).unwrap_or(0), Some(&lmap))),
            local_mtime: newest_mtime(&l.dir).unwrap_or(0),
            meta,
            key: l.key,
            name: l.name,
        });
    }
    let _ = save_state(ctx, &st);
    Ok(out)
}

/// Cloud key of every world of an instance that has already been uploaded or downloaded.
pub fn synced_keys(ctx: &Ctx, inst: &str) -> HashMap<String, String> {
    load_state(ctx).worlds.iter().filter(|(_, w)| w.inst_id == inst).map(|(k, w)| (w.name.clone(), k.clone())).collect()
}

/// Earlier versions of a world, newest first (every upload is a commit).
pub async fn history(ctx: &Ctx, store: &Store, key: &str) -> Result<Vec<Value>> {
    if !key.split('/').all(safe_rel) {
        return Err(Error::msg("Invalid world key."));
    }
    let (gh, info) = open_repo(ctx, store).await?;
    let list = gh.commits(ctx, &info.branch, &format!("saves/{key}/{META}"), 50).await?;
    Ok(list
        .iter()
        .filter_map(|c| {
            let msg = c["commit"]["message"].as_str().unwrap_or("");
            let device = msg.lines().find_map(|l| l.strip_prefix("Device: ")).map(|d| d.rsplit_once(" (").map(|x| x.0).unwrap_or(d)).unwrap_or("");
            let date = chrono::DateTime::parse_from_rfc3339(c["commit"]["committer"]["date"].as_str()?).ok()?.timestamp_millis();
            Some(json!({"commit": c["sha"].as_str()?, "date": date, "device": device}))
        })
        .collect())
}

#[derive(Debug, PartialEq, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum St {
    Synced,
    Push,
    Pull,
    Conflict,
    LocalOnly,
    RemoteOnly,
}

pub fn classify(l: Option<&BTreeMap<String, String>>, r: Option<&BTreeMap<String, String>>, b: Option<&BTreeMap<String, String>>) -> Option<St> {
    match (l, r) {
        (None, None) => None,
        (Some(_), None) => Some(St::LocalOnly),
        (None, Some(_)) => Some(St::RemoteOnly),
        (Some(l), Some(r)) => {
            if l == r {
                return Some(St::Synced);
            }
            match b {
                None => Some(St::Conflict),
                Some(b) => match (l != b, r != b) {
                    (true, false) => Some(St::Push),
                    (false, true) => Some(St::Pull),
                    _ => Some(St::Conflict),
                },
            }
        }
    }
}

async fn read_meta(ctx: &Ctx, gh: &Gh, w: &RWorld) -> Option<Value> {
    let sha = w.meta_sha.as_ref()?;
    let b = gh.blob_get(ctx, sha).await.ok()?;
    serde_json::from_slice(&b).ok()
}

fn diff_stats(a: &BTreeMap<String, String>, sizes_a: impl Fn(&str) -> u64, b: Option<&BTreeMap<String, String>>) -> Value {
    // files from `a` that `b` does not have or has with different content
    let mut files = 0u64;
    let mut bytes = 0u64;
    for (k, s) in a {
        if b.and_then(|b| b.get(k)) != Some(s) {
            files += 1;
            bytes += sizes_a(k);
        }
    }
    json!({"files": files, "bytes": bytes})
}

// ---------------------------------------------------------------- status
pub async fn status(ctx: &Ctx, store: &Store, deep: bool) -> Result<Value> {
    let mut st = load_state(ctx);
    let cfg = store.load_config();
    let repo_id = format!("{}/{}", cfg.github_user, cfg.github_repo);
    if st.repo != repo_id {
        st.worlds.clear();
        st.uploaded.clear();
        st.repo = repo_id.clone();
    }
    ensure_device_id(&mut st);
    ctx.report(0.02, "Connecting to GitHub…");
    let remote = fetch_remote(ctx, store).await?;
    let locals = local_worlds(ctx, store, &st);
    let mut out = vec![];
    let mut keys: BTreeMap<String, ()> = BTreeMap::new();
    for l in &locals {
        keys.insert(l.key.clone(), ());
    }
    for k in remote.worlds.keys() {
        keys.insert(k.clone(), ());
    }
    let total = keys.len().max(1);
    let mut cache = std::mem::take(&mut st.cache);
    for (i, key) in keys.keys().enumerate() {
        ctx.check()?;
        ctx.report(0.1 + 0.85 * i as f64 / total as f64, &format!("Checking: {}", key.split_once('/').map(|x| x.1).unwrap_or(key)));
        let lw = locals.iter().find(|l| &l.key == key);
        let rw = remote.worlds.get(key);
        let (lmap, lfiles) = match lw {
            Some(w) => {
                let (dir, c, cancel) = (w.dir.clone(), std::mem::take(&mut cache), ctx.cancel.clone());
                let (res, c) = tokio::task::spawn_blocking(move || {
                    let mut c = c;
                    let r = scan_world(&dir, &mut c, deep, &cancel);
                    (r, c)
                })
                .await?;
                cache = c;
                let f = res?;
                (Some(shas(&f)), Some(f))
            }
            None => (None, None),
        };
        let rmap = rw.map(|w| w.shas());
        let b = st.worlds.get(key).map(|w| &w.base);
        let state = classify(lmap.as_ref(), rmap.as_ref(), b);
        let Some(state) = state else { continue };
        let (slug, name) = key.split_once('/').unwrap_or(("", key));
        let target = lw.map(|w| w.inst.clone()).or_else(|| st.worlds.get(key).and_then(|w| store.get_instance(&w.inst_id).ok())).or_else(|| store.list_instances().into_iter().find(|i| inst_slug(i) == slug));
        let local_size: u64 = lfiles.as_ref().map(|f| f.values().map(|x| x.len).sum()).unwrap_or(0);
        let local_mtime = lw.and_then(|w| newest_mtime(&w.dir));
        let meta = match rw {
            Some(w) => read_meta(ctx, &remote.gh, w).await,
            None => None,
        };
        let lsize = |k: &str| lfiles.as_ref().and_then(|f| f.get(k)).map(|x| x.len).unwrap_or(0);
        let rsize = |k: &str| rw.and_then(|w| w.files.get(k)).map(|x| x.1).unwrap_or(0);
        let empty = BTreeMap::new();
        out.push(json!({
            "key": key, "name": name, "slug": slug,
            "state": state,
            "instanceId": target.as_ref().map(|i| i.id.clone()), "instanceName": target.as_ref().map(|i| i.name.clone()),
            "instanceMc": target.as_ref().map(|i| i.mc_version.clone()),
            "local": lw.is_some(), "remote": rw.is_some(),
            "localFiles": lfiles.as_ref().map(|f| f.len()).unwrap_or(0), "localSize": local_size, "localMtime": local_mtime,
            "remoteFiles": rw.map(|w| w.files.len()).unwrap_or(0), "remoteSize": rw.map(|w| w.size()).unwrap_or(0),
            "push": diff_stats(lmap.as_ref().unwrap_or(&empty), lsize, rmap.as_ref()),
            "pull": diff_stats(rmap.as_ref().unwrap_or(&empty), rsize, lmap.as_ref()),
            "lastSynced": st.worlds.get(key).map(|w| w.synced),
            "remoteMeta": meta,
            "bad": rw.map(|w| w.bad.len()).unwrap_or(0),
        }));
    }
    st.cache = cache;
    let _ = save_state(ctx, &st);
    ctx.report(1.0, "Done");
    Ok(json!({"repo": repo_id, "device": {"id": st.device_id, "name": device_name(store)}, "commit": remote.commit, "worlds": out}))
}

fn newest_mtime(dir: &Path) -> Option<i64> {
    let mut best = 0i64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                stack.push(e.path());
            } else if !excluded(&e.file_name().to_string_lossy()) {
                best = best.max(mtime_ms(&md));
            }
        }
    }
    if best > 0 { Some(best) } else { None }
}

// ---------------------------------------------------------------- upload
#[derive(Serialize, Debug, Default)]
pub struct PushResult {
    pub pushed: Vec<String>,
    pub skipped: Vec<(String, String)>,
    pub files: u64,
    pub bytes: u64,
    pub commit: Option<String>,
}

struct Plan {
    key: String,
    lw: LocalWorld,
    files: BTreeMap<String, LFile>,
    upload: Vec<String>,
    delete: Vec<String>,
}

pub async fn push(ctx: &Ctx, store: &Store, keys: &[String], force: &[String]) -> Result<PushResult> {
    let mut st = load_state(ctx);
    let cfg = store.load_config();
    st.repo = format!("{}/{}", cfg.github_user, cfg.github_repo);
    ensure_device_id(&mut st);
    let device = device_name(store);
    let mut result: PushResult;
    let mut cleared = false;

    for attempt in 0..4 {
        ctx.check()?;
        result = PushResult::default();
        ctx.report(0.02, "Connecting to GitHub…");
        let remote = fetch_remote(ctx, store).await?;
        let locals = local_worlds(ctx, store, &st);
        let mut plans: Vec<Plan> = vec![];
        let mut cache = std::mem::take(&mut st.cache);
        for key in keys {
            ctx.check()?;
            let Some(lw) = locals.iter().find(|l| &l.key == key).cloned() else {
                result.skipped.push((key.clone(), "the world is not on this computer".into()));
                continue;
            };
            ctx.label(&format!("Scanning: {}", lw.name));
            let (dir, c, cancel) = (lw.dir.clone(), std::mem::take(&mut cache), ctx.cancel.clone());
            let (res, c) = tokio::task::spawn_blocking(move || {
                let mut c = c;
                let r = scan_world(&dir, &mut c, true, &cancel);
                (r, c)
            })
            .await?;
            cache = c;
            let files = res?;
            let lmap = shas(&files);
            let rw = remote.worlds.get(key);
            if rw.map(|w| !w.bad.is_empty()).unwrap_or(false) {
                result.skipped.push((key.clone(), "the repository contains files with unsafe names".into()));
                continue;
            }
            let rmap = rw.map(|w| w.shas());
            let b = st.worlds.get(key).map(|w| &w.base);
            let state = classify(Some(&lmap), rmap.as_ref(), b).unwrap();
            let forced = force.contains(key);
            match state {
                St::Synced => {
                    st.worlds.insert(key.clone(), WorldState { base: lmap.clone(), commit: remote.commit.clone(), synced: chrono::Utc::now().timestamp_millis(), inst_id: lw.inst.id.clone(), name: lw.name.clone() });
                    result.pushed.push(key.clone());
                    continue;
                }
                St::Pull | St::Conflict if !forced => {
                    let why = if state == St::Pull { "there is a newer version on GitHub – download it first" } else { "conflict: the world changed on both sides – resolve it in the Saves view" };
                    result.skipped.push((key.clone(), why.into()));
                    continue;
                }
                _ => {}
            }
            let empty = BTreeMap::new();
            let rm = rmap.as_ref().unwrap_or(&empty);
            let upload: Vec<String> = lmap.iter().filter(|(k, s)| rm.get(*k) != Some(*s)).map(|(k, _)| k.clone()).collect();
            let delete: Vec<String> = rm.keys().filter(|k| !lmap.contains_key(*k)).cloned().collect();
            plans.push(Plan { key: key.clone(), lw, files, upload, delete });
        }
        st.cache = cache;
        if plans.is_empty() {
            let _ = save_state(ctx, &st);
            return Ok(result);
        }

        // 1. blobs
        let mut need: BTreeMap<String, (PathBuf, u64, u64)> = BTreeMap::new();
        let known: HashSet<String> = remote.worlds.values().flat_map(|w| w.files.values().map(|v| v.0.clone())).chain(st.uploaded.iter().cloned()).collect();
        for p in &plans {
            for k in &p.upload {
                let f = &p.files[k];
                if !known.contains(&f.sha) {
                    need.entry(f.sha.clone()).or_insert((f.path.clone(), f.offset, f.len));
                }
            }
        }
        let total: u64 = need.values().map(|v| v.2).sum::<u64>().max(1);
        let done = Arc::new(Mutex::new(0u64));
        let uploaded = Arc::new(Mutex::new(Vec::<String>::new()));
        let items: Vec<(String, (PathBuf, u64, u64))> = need.into_iter().collect();
        let n_items = items.len();
        let (gh, p_ctx) = (&remote.gh, ctx.clone());
        let (done2, up2) = (done.clone(), uploaded.clone());
        let res = crate::net::pool(ctx, items, 3, move |(sha, (path, off, len))| {
            let (done, up, ctx) = (done2.clone(), up2.clone(), p_ctx.clone());
            async move {
                let data = tokio::task::spawn_blocking(move || read_range(&path, off, len)).await??;
                if blob_sha(&data) != sha {
                    return Err(Error::msg("A file changed during the upload (is the game still running?). Try again after closing the game."));
                }
                gh.blob_put(&ctx, &data).await?;
                up.lock().unwrap().push(sha);
                let d = {
                    let mut g = done.lock().unwrap();
                    *g += len;
                    *g
                };
                ctx.report(0.1 + 0.7 * d as f64 / total as f64, &format!("Uploading: {} of {}", crate::sync::human(d), crate::sync::human(total)));
                Ok(())
            }
        })
        .await;
        st.uploaded.extend(uploaded.lock().unwrap().iter().cloned());
        let _ = save_state(ctx, &st);
        res?;
        let _ = n_items;

        // 2. tree
        ctx.report(0.82, "Creating commit…");
        let mut entries: Vec<Value> = vec![];
        let (mut up_n, mut del_n, mut up_bytes) = (0u64, 0u64, 0u64);
        let now = chrono::Utc::now().to_rfc3339();
        for p in &plans {
            for k in &p.upload {
                let f = &p.files[k];
                entries.push(json!({"path": format!("saves/{}/{}", p.key, k), "mode": "100644", "type": "blob", "sha": f.sha}));
                up_n += 1;
                up_bytes += f.len;
            }
            for k in &p.delete {
                entries.push(json!({"path": format!("saves/{}/{}", p.key, k), "mode": "100644", "type": "blob", "sha": Value::Null}));
                del_n += 1;
            }
            let meta = json!({"format": 1, "world": p.lw.name, "instance": p.lw.inst.name, "mc": p.lw.inst.mc_version, "loader": p.lw.inst.loader.as_ref().map(|l| format!("{} {}", l.kind, l.version)),
                "device": {"id": st.device_id, "name": device}, "time": now, "files": p.files.len()});
            entries.push(json!({"path": format!("saves/{}/{}", p.key, META), "mode": "100644", "type": "blob", "content": serde_json::to_string_pretty(&meta)?}));
        }
        let mut tree = remote.tree.clone();
        for chunk in entries.chunks(400) {
            ctx.check()?;
            tree = match remote.gh.tree_create(ctx, &tree, chunk).await {
                Ok(t) => t,
                Err(Error::Http { status: 422, .. }) if !cleared => {
                    // a remembered blob may have disappeared (e.g. the repository was recreated) – upload everything again
                    lwarn!("GitHub does not know some of the remembered files – retrying the upload without the cache.");
                    st.uploaded.clear();
                    cleared = true;
                    let _ = save_state(ctx, &st);
                    tree.clear();
                    break;
                }
                Err(e) => return Err(e),
            };
        }
        if tree.is_empty() {
            continue;
        }
        let names: Vec<String> = plans.iter().map(|p| p.lw.name.clone()).collect();
        let mut msg = format!("Glass: {} – {} (+{up_n} −{del_n})", device, names.join(", "));
        msg.push_str(&format!("\n\nDevice: {} ({})\nWorlds: {}\nFiles uploaded: {up_n}, deleted: {del_n}", device, st.device_id, plans.iter().map(|p| p.key.clone()).collect::<Vec<_>>().join(", ")));
        let commit = remote.gh.commit_create(ctx, &msg, &tree, &remote.commit).await?;
        if !remote.gh.ref_update(ctx, &remote.branch, &commit).await? {
            lwarn!("The branch changed during the upload (another device?) – checking again (attempt {}).", attempt + 2);
            continue;
        }
        let ts = chrono::Utc::now().timestamp_millis();
        for p in plans {
            st.worlds.insert(p.key.clone(), WorldState { base: shas(&p.files), commit: commit.clone(), synced: ts, inst_id: p.lw.inst.id.clone(), name: p.lw.name.clone() });
            result.pushed.push(p.key);
        }
        result.files = up_n;
        result.bytes = up_bytes;
        result.commit = Some(commit);
        save_state(ctx, &st)?;
        ctx.report(1.0, "Done");
        linfo!("Uploaded to GitHub: {} (+{up_n} −{del_n}).", names.join(", "));
        return Ok(result);
    }
    let _ = save_state(ctx, &st);
    Err(Error::msg("Could not finish the upload: the repository keeps changing from another device. Try again in a moment."))
}

pub fn human(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    } else if b >= 1 << 20 {
        format!("{} MB", b >> 20)
    } else {
        format!("{} KB", (b >> 10).max(1))
    }
}

// ---------------------------------------------------------------- download
pub struct PullReq {
    pub key: String,
    pub inst_id: Option<String>,
    /// "replace" – replace the local world; "copy" – save as a separate copy next to it
    pub copy: bool,
    pub confirm_overwrite: bool,
    pub allow_version_mismatch: bool,
    /// An earlier version of the world (commit from `history`).
    pub at: Option<String>,
}

#[derive(Serialize, Debug, Default)]
pub struct PullResult {
    pub path: String,
    pub files: u64,
    pub bytes: u64,
    pub backup: Option<String>,
    pub name: String,
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d)?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)
}

fn prune_backups(ctx: &Ctx, slug: &str) {
    let root = ctx.paths.data.join("sync").join("backups");
    let Ok(rd) = std::fs::read_dir(&root) else { return };
    let mut mine: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.file_name().map(|n| n.to_string_lossy().ends_with(&format!("_{slug}"))).unwrap_or(false)).collect();
    mine.sort();
    while mine.len() > KEEP_BACKUPS {
        let old = mine.remove(0);
        let _ = std::fs::remove_dir_all(old);
    }
}

pub async fn pull(ctx: &Ctx, store: &Store, req: &PullReq) -> Result<PullResult> {
    let mut st = load_state(ctx);
    let cfg = store.load_config();
    st.repo = format!("{}/{}", cfg.github_user, cfg.github_repo);
    ensure_device_id(&mut st);
    ctx.report(0.02, "Connecting to GitHub…");
    let remote = fetch_remote(ctx, store).await?;
    let older = match &req.at {
        Some(c) => Some(read_worlds(ctx, &remote.gh, &remote.gh.commit_tree(ctx, c).await?).await?),
        None => None,
    };
    let rw = older.as_ref().unwrap_or(&remote.worlds).get(&req.key).ok_or_else(|| Error::msg("This world is not in the repository."))?;
    if !rw.bad.is_empty() {
        return Err(Error::msg(format!("This world in the repository contains files with unsafe names ({}) – not downloading it.", rw.bad[0])));
    }
    let (slug, wname) = req.key.split_once('/').ok_or_else(|| Error::msg("Invalid world key."))?;
    // target instance
    let inst = match &req.inst_id {
        Some(id) => store.get_instance(id)?,
        None => st
            .worlds
            .get(&req.key)
            .and_then(|w| store.get_instance(&w.inst_id).ok())
            .or_else(|| store.list_instances().into_iter().find(|i| inst_slug(i) == slug))
            .ok_or_else(|| Error::msg("There is no instance matching this world. Choose the instance it should go to."))?,
    };
    let meta = read_meta(ctx, &remote.gh, rw).await;
    if let Some(mc) = meta.as_ref().and_then(|m| m["mc"].as_str()) {
        if mc != inst.mc_version && !req.allow_version_mismatch {
            return Err(Error::msg(format!("This world was saved in Minecraft {mc}, but instance \"{}\" is {}. Loading a world in an older version may corrupt it.", inst.name, inst.mc_version)));
        }
    }
    let saves = ctx.paths.game_dir(&inst.id).join("saves");
    let existing_name = st.worlds.get(&req.key).filter(|w| w.inst_id == inst.id).map(|w| w.name.clone());
    let mut target_name = existing_name.unwrap_or_else(|| wname.to_string());
    if req.copy {
        let day = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut n = 0;
        loop {
            let cand = if n == 0 { format!("{target_name} (GitHub {day})") } else { format!("{target_name} (GitHub {day} {n})") };
            if !saves.join(&cand).exists() {
                target_name = cand;
                break;
            }
            n += 1;
        }
    }
    if !safe_rel(&target_name) {
        return Err(Error::msg("The world name contains forbidden characters."));
    }
    let dir = saves.join(&target_name);

    // local state
    let mut cache = std::mem::take(&mut st.cache);
    let local: BTreeMap<String, LFile> = if dir.exists() {
        let (d, c, cancel) = (dir.clone(), std::mem::take(&mut cache), ctx.cancel.clone());
        let (res, c) = tokio::task::spawn_blocking(move || {
            let mut c = c;
            let r = scan_world(&d, &mut c, true, &cancel);
            (r, c)
        })
        .await?;
        cache = c;
        res?
    } else {
        BTreeMap::new()
    };
    st.cache = cache;
    let lmap = shas(&local);
    let rmap = rw.shas();
    if !req.copy && dir.exists() && lmap != rmap {
        let b = st.worlds.get(&req.key).map(|w| &w.base);
        let local_changed = b != Some(&lmap);
        if local_changed && !req.confirm_overwrite {
            return Err(Error::msg("LOCAL_CHANGES: The local world has changes that are not in the cloud. Downloading will replace them (a backup is kept) – confirm this explicitly."));
        }
    }
    // replaced on request: the whole world is copied first, so it can be restored from the Worlds tab
    if !req.copy && req.confirm_overwrite && dir.join("level.dat").is_file() && lmap != rmap {
        let (c, i, w) = (ctx.sub(0.03, 0.05), inst.id.clone(), target_name.clone());
        tokio::task::spawn_blocking(move || crate::worlds::backup(&c, &i, &w, "Before downloading from the cloud", false)).await??;
    }
    let local_for_diff: BTreeMap<String, LFile> = if req.copy { BTreeMap::new() } else { local.clone() };

    // units = files (with parts)
    let mut units: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new(); // rel -> (idx, key)
    for k in rw.files.keys() {
        let (b, i) = base_rel(k);
        units.entry(b).or_default().push((i.unwrap_or(0), k.clone()));
    }
    for v in units.values_mut() {
        v.sort();
        if v.len() > 1 || base_rel(&v[0].1).1.is_some() {
            // the parts must form a contiguous sequence 0..n
            if !v.iter().enumerate().all(|(n, (i, _))| n == *i) {
                return Err(Error::msg("A file in the repository is split into parts, but one of them is missing – not downloading, to avoid corrupting the world."));
            }
        }
    }
    let mut update: Vec<String> = vec![];
    for (rel, keys) in &units {
        let same = keys.iter().all(|(_, k)| local_for_diff.get(k).map(|l| &l.sha) == Some(&rw.files[k].0));
        let local_parts = local_for_diff.keys().filter(|k| base_rel(k).0 == *rel).count();
        if !same || local_parts != keys.len() {
            update.push(rel.clone());
        }
    }
    let remove: Vec<String> = if req.copy {
        vec![]
    } else {
        let mut v: Vec<String> = local.keys().map(|k| base_rel(k).0).filter(|r| !units.contains_key(r)).collect::<HashSet<_>>().into_iter().collect();
        v.sort();
        v
    };
    let bytes: u64 = update.iter().flat_map(|r| units[r].iter().map(|(_, k)| rw.files[k].1)).sum();

    // download into a temporary directory
    let stage = ctx.paths.tmp.join(format!("sync-{}", chrono::Utc::now().timestamp_millis()));
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage)?;
    let res = download_units(ctx, &remote.gh, &units, &update, rw, &stage, bytes.max(1)).await;
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(e);
    }
    ctx.check().inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&stage);
    })?;

    // swap with backup and rollback
    ctx.report(0.92, "Saving the world…");
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let backup = ctx.paths.data.join("sync").join("backups").join(format!("{stamp}_{}", slugify(&target_name).chars().take(40).collect::<String>()));
    let backup_slug = slugify(&target_name).chars().take(40).collect::<String>();
    let mut done: Vec<(PathBuf, PathBuf)> = vec![]; // (moved from, to) – for rollback
    let mut created: Vec<PathBuf> = vec![];
    let mut backed_up = false;
    let apply: std::io::Result<()> = (|| {
        std::fs::create_dir_all(&dir)?;
        for rel in update.iter().chain(remove.iter()) {
            let p = dir.join(rel);
            if p.is_file() {
                let b = backup.join(rel);
                move_file(&p, &b)?;
                done.push((p, b));
                backed_up = true;
            }
        }
        for rel in &update {
            let from = stage.join("files").join(rel);
            let to = dir.join(rel);
            move_file(&from, &to)?;
            created.push(to);
        }
        Ok(())
    })();
    if let Err(e) = apply {
        lwarn!("Error while swapping the world files ({e}) – restoring the previous state.");
        for c in &created {
            let _ = std::fs::remove_file(c);
        }
        for (orig, b) in done.iter().rev() {
            let _ = move_file(b, orig);
        }
        let _ = std::fs::remove_dir_all(&stage);
        return Err(Error::msg(format!("Could not save the world: {e}. The previous state has been restored.")));
    }
    if backed_up {
        let _ = write_json_atomic(&backup.join("_info.json"), &json!({"world": target_name, "key": req.key, "time": chrono::Utc::now().to_rfc3339(), "reason": "overwritten/deleted while downloading from GitHub"}));
    }
    let _ = std::fs::remove_dir_all(&stage);
    // cleaning up empty directories left by deleted files
    for rel in &remove {
        let mut p = dir.join(rel);
        while p.pop() && p != dir && std::fs::remove_dir(&p).is_ok() {}
    }
    prune_backups(ctx, &backup_slug);

    if !req.copy {
        for k in local.values().map(|f| f.path.to_string_lossy().to_string()).chain(update.iter().map(|r| dir.join(r).to_string_lossy().to_string())) {
            st.cache.remove(&k);
        }
        // after going back in time the cloud still has the newest version: this computer now has "unsent changes"
        let base = if older.is_some() { remote.worlds.get(&req.key).map(|w| w.shas()).unwrap_or_default() } else { rmap };
        st.worlds.insert(req.key.clone(), WorldState { base, commit: remote.commit.clone(), synced: chrono::Utc::now().timestamp_millis(), inst_id: inst.id.clone(), name: target_name.clone() });
    }
    save_state(ctx, &st)?;
    ctx.report(1.0, "Done");
    linfo!("Downloaded world \"{}\" into instance \"{}\" ({} files, {}).", target_name, inst.name, update.len(), human(bytes));
    Ok(PullResult { path: dir.to_string_lossy().to_string(), files: update.len() as u64, bytes, backup: if backed_up { Some(backup.to_string_lossy().to_string()) } else { None }, name: target_name })
}

async fn download_units(ctx: &Ctx, gh: &Gh, units: &BTreeMap<String, Vec<(usize, String)>>, update: &[String], rw: &RWorld, stage: &Path, total: u64) -> Result<()> {
    let done = Arc::new(Mutex::new(0u64));
    let items: Vec<String> = update.to_vec();
    let (stage_p, units_c) = (stage.to_path_buf(), units.clone());
    let files: HashMap<String, (String, u64)> = rw.files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let done2 = done.clone();
    let c = ctx.clone();
    crate::net::pool(ctx, items, 3, move |rel| {
        let (stage, units, files, done, ctx) = (stage_p.clone(), units_c.clone(), files.clone(), done2.clone(), c.clone());
        async move {
            let out = stage.join("files").join(&rel);
            if let Some(d) = out.parent() {
                std::fs::create_dir_all(d)?;
            }
            let mut buf: Vec<u8> = vec![];
            let multi = units[&rel].len() > 1 || base_rel(&units[&rel][0].1).1.is_some();
            let mut f = if multi { Some(std::fs::File::create(&out)?) } else { None };
            for (_, key) in &units[&rel] {
                let (sha, size) = &files[key];
                let data = gh.blob_get(&ctx, sha).await?;
                if &blob_sha(&data) != sha {
                    return Err(Error::msg(format!("File \"{key}\" downloaded from GitHub has an invalid checksum – aborting, the local world was not changed.")));
                }
                if let Some(f) = f.as_mut() {
                    use std::io::Write;
                    f.write_all(&data)?;
                } else {
                    buf = data;
                }
                let d = {
                    let mut g = done.lock().unwrap();
                    *g += *size;
                    *g
                };
                ctx.report(0.05 + 0.85 * d as f64 / total as f64, &format!("Downloading: {} of {}", human(d), human(total)));
            }
            if f.is_none() {
                std::fs::write(&out, &buf)?;
            }
            Ok(())
        }
    })
    .await
}

/// Deletes a world from the repository (the local copy stays; so does the GitHub history).
pub async fn delete_remote(ctx: &Ctx, store: &Store, key: &str) -> Result<()> {
    let mut st = load_state(ctx);
    let remote = fetch_remote(ctx, store).await?;
    let rw = remote.worlds.get(key).ok_or_else(|| Error::msg("This world is not in the repository."))?;
    let mut entries: Vec<Value> = rw.files.keys().map(|k| json!({"path": format!("saves/{key}/{k}"), "mode": "100644", "type": "blob", "sha": Value::Null})).collect();
    if rw.meta_sha.is_some() {
        entries.push(json!({"path": format!("saves/{key}/{META}"), "mode": "100644", "type": "blob", "sha": Value::Null}));
    }
    let mut tree = remote.tree.clone();
    for chunk in entries.chunks(400) {
        tree = remote.gh.tree_create(ctx, &tree, chunk).await?;
    }
    let commit = remote.gh.commit_create(ctx, &format!("Glass: removed world {key} from the cloud (history preserved)"), &tree, &remote.commit).await?;
    if !remote.gh.ref_update(ctx, &remote.branch, &commit).await? {
        return Err(Error::msg("The repository changed in the meantime – try again."));
    }
    st.worlds.remove(key);
    save_state(ctx, &st)?;
    Ok(())
}

/// Verifies the credentials and (if needed) creates a private repository. Returns a description to show the user.
pub async fn connect(ctx: &Ctx, store: &Store, user: &str, repo: &str, token: &str, device: &str, make_private: bool) -> Result<Value> {
    let gh = Gh::new(user, repo, token)?;
    let login = gh.login(ctx).await?;
    if !login.eq_ignore_ascii_case(user) {
        return Err(Error::msg(format!("The token belongs to user \"{login}\", but \"{user}\" was entered. Correct the username.")));
    }
    let mut created = false;
    let mut info = gh.repo_info(ctx).await?;
    if info.is_none() {
        linfo!("Creating private repository {user}/{repo}…");
        gh.create_repo(ctx).await.map_err(|e| match e {
            Error::Http { status: 403 | 404, .. } => Error::msg("The token is not allowed to create repositories (needed: Administration → Read and write, or a classic token with the \"repo\" scope). You can also create an empty PRIVATE repository manually and enter its name."),
            e => e,
        })?;
        created = true;
        info = gh.repo_info(ctx).await?;
    }
    let mut info = info.ok_or_else(|| Error::msg("Could not read the repository after creating it."))?;
    if !info.private {
        if make_private {
            gh.make_private(ctx).await.map_err(|_| Error::msg("The repository is public and the token has no admin rights to make it private. Do it manually on GitHub."))?;
            info.private = true;
        } else {
            return Err(Error::msg("PUBLIC_REPO: This repository is public – the saves would end up on the internet. The launcher refuses. Make it private (button below) or choose another name."));
        }
    }
    // check access to the content (write access is checked on the first upload)
    gh.head(ctx, &info.branch).await.map_err(|e| match e {
        Error::Http { status: 404 | 409, .. } => Error::msg("The repository is empty (no commits). Add any file (e.g. README) to it on GitHub and try again."),
        e => e,
    })?;
    store.update_config(|c| {
        c.github_user = user.to_string();
        c.github_repo = repo.to_string();
        c.github_token = crate::auth::seal(token.trim());
        c.device_name = device.trim().to_string();
    })?;
    let mut st = load_state(ctx);
    let id = format!("{user}/{repo}");
    if st.repo != id {
        st.worlds.clear();
        st.uploaded.clear();
        st.repo = id;
    }
    ensure_device_id(&mut st);
    save_state(ctx, &st)?;
    Ok(json!({"created": created, "private": true, "admin": info.admin, "branch": info.branch}))
}

/// Quick list of local worlds (no network, no hashing).
pub fn quick_list(ctx: &Ctx, store: &Store) -> Value {
    let st = load_state(ctx);
    let mut out = vec![];
    for w in local_worlds(ctx, store, &st) {
        let (mut size, mut files) = (0u64, 0u64);
        let mut stack = vec![w.dir.clone()];
        while let Some(d) = stack.pop() {
            if let Ok(rd) = std::fs::read_dir(&d) {
                for e in rd.flatten() {
                    if let Ok(md) = e.metadata() {
                        if md.is_dir() {
                            stack.push(e.path());
                        } else {
                            size += md.len();
                            files += 1;
                        }
                    }
                }
            }
        }
        out.push(json!({"key": w.key, "name": w.name, "instanceId": w.inst.id, "instanceName": w.inst.name, "mc": w.inst.mc_version,
            "size": size, "files": files, "mtime": newest_mtime(&w.dir), "valid": w.dir.join("level.dat").is_file(),
            "lastSynced": st.worlds.get(&w.key).map(|x| x.synced)}));
    }
    json!(out)
}
