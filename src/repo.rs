//! GitHub repositories as a source of modpacks.
//!
//! The player adds a repository (`owner/name`) in Settings. A repository describes its packs in `modpacks.json` in the
//! root folder (the format is documented in docs/pack-repositories.md). A repository without that file still works when its
//! releases have `.zip` / `.mrpack` files: the whole repository is then one pack and every release is a version.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::curseforge::CurseForge;
use crate::error::{Error, Result};
use crate::files::Mode;
use crate::github::valid_name;
use crate::modpack::{self, InstallResult, LockEntry, PackFailure, PackReq};
use crate::providers::{Card, Search, Ver};
use crate::store::{GhRef, Instance, LoaderRef, Store};
use crate::{linfo, loaders, lwarn, modrinth};

pub const INDEX: &str = "modpacks.json";
const FORMAT: u64 = 1;
const MAX_REPOS: usize = 30;
const MAX_PACKS: usize = 300;
const FRESH: Duration = Duration::from_secs(300);
/// Repositories without a list are read through the GitHub API, which answers only 60 questions an hour.
const FRESH_API: Duration = Duration::from_secs(14 * 60);

#[derive(Clone, Debug)]
pub struct Pack {
    pub id: String,
    pub card: Card,
    /// Newest first.
    pub versions: Vec<Ver>,
}

#[derive(Clone, Debug)]
pub struct Index {
    pub name: String,
    pub packs: Vec<Pack>,
}

/// Address of the repository → until when it is fresh, what it says.
static CACHE: Mutex<Option<HashMap<String, (Instant, Index)>>> = Mutex::new(None);

/// `owner/name`, or a github.com address, → `owner/name`.
pub fn parse_repo(input: &str) -> Option<String> {
    let s = input.trim();
    let low = s.to_ascii_lowercase();
    let rest = ["https://github.com/", "http://github.com/", "https://www.github.com/", "github.com/", "git@github.com:"].iter().find(|p| low.starts_with(**p)).map(|p| &s[p.len()..]);
    let strict = rest.is_none();
    let path = rest.unwrap_or(s).split(['?', '#']).next().unwrap_or("").trim_matches('/');
    let mut it = path.split('/');
    let (user, repo) = (it.next()?, it.next()?);
    if strict && it.next().is_some() {
        return None;
    }
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    (valid_name(user) && valid_name(repo)).then(|| format!("{user}/{repo}"))
}

/// `owner/name#pack` → (`owner/name`, `pack`).
fn split_id(id: &str) -> Result<(String, String)> {
    let (r, p) = id.split_once('#').ok_or_else(|| Error::msg("Invalid pack identifier."))?;
    Ok((parse_repo(r).ok_or_else(|| Error::msg("Invalid pack identifier."))?, p.to_string()))
}

fn txt(v: &Value, k: &str, max: usize) -> String {
    v[k].as_str().unwrap_or("").trim().chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect()
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && !s.contains('#') && !s.chars().any(char::is_control)
}

/// Plain dates (`2026-12-27`) become full timestamps, so they sort and display like the ones from other sources.
fn date(s: &str) -> String {
    if s.len() == 10 && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok() { format!("{s}T00:00:00Z") } else { s.to_string() }
}

/// A path inside the repository or a full https address.
fn asset(ctx: &Ctx, repo: &str, path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let l = path.to_ascii_lowercase();
    if l.starts_with("https://") {
        return Some(path.to_string());
    }
    if !modpack::safe_rel(path) {
        return None;
    }
    let enc: Vec<String> = path.replace('\\', "/").split('/').map(|p| percent_encoding::utf8_percent_encode(p, percent_encoding::NON_ALPHANUMERIC).to_string().replace("%2E", ".").replace("%2D", "-").replace("%5F", "_")).collect();
    Some(format!("{}/{repo}/HEAD/{}", ctx.ep.github_raw.trim_end_matches('/'), enc.join("/")))
}

fn list_of(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) if !s.is_empty() => vec![s.clone()],
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        _ => vec![],
    }
}

/// Reads `modpacks.json`. Entries that make no sense are left out, the rest still works.
pub fn parse_index(ctx: &Ctx, repo: &str, v: &Value) -> Result<Index> {
    let packs = v["packs"].as_array().ok_or_else(|| Error::msg("The modpacks.json file in this repository has no list of packs."))?;
    if v["formatVersion"].as_u64().unwrap_or(1) > FORMAT {
        return Err(Error::msg("This repository uses a newer list format. Update the launcher to use it."));
    }
    let owner = repo.split('/').next().unwrap_or("").to_string();
    let mut seen = HashSet::new();
    let mut out = vec![];
    for p in packs.iter().take(MAX_PACKS) {
        let (id, name) = (txt(p, "id", 101), txt(p, "name", 80));
        if !valid_id(&id) || name.is_empty() || !seen.insert(id.clone()) {
            lwarn!("{repo}: skipped a pack with a missing, wrong or repeated id or name (\"{id}\").");
            continue;
        }
        let full = format!("{repo}#{id}");
        let mut vids = HashSet::new();
        let mut versions: Vec<Ver> = vec![];
        for x in p["versions"].as_array().into_iter().flatten() {
            let vid = txt(x, "version", 101);
            let file = txt(x, "file", 600);
            let Some(url) = asset(ctx, repo, &file).filter(|_| valid_id(&vid) && vids.insert(vid.clone())) else {
                lwarn!("{repo}: skipped version \"{vid}\" of {name} (wrong or repeated version, or a file address that is neither https nor inside the repository).");
                continue;
            };
            versions.push(Ver {
                source: "github".into(),
                id: vid.clone(),
                project_id: full.clone(),
                name: Some(txt(x, "name", 100)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("{name} {vid}")),
                version_number: vid,
                file_name: file.rsplit('/').next().unwrap_or("").to_string(),
                date: date(&txt(x, "date", 40)),
                release: match txt(x, "type", 10).to_lowercase().as_str() {
                    "beta" => "Beta",
                    "alpha" => "Alpha",
                    _ => "Release",
                }
                .into(),
                mc_versions: list_of(&x["minecraft"]),
                loaders: list_of(&x["loader"]).iter().map(|l| l.to_lowercase()).collect(),
                size: x["size"].as_u64().unwrap_or(0),
                url: Some(url),
                sha1: x["sha1"].as_str().filter(|h| h.len() == 40 && h.chars().all(|c| c.is_ascii_hexdigit())).map(|h| h.to_lowercase()),
                changelog: txt(x, "changelog", 700),
                ..Default::default()
            });
        }
        versions.sort_by(|a, b| b.date.cmp(&a.date));
        let card = Card {
            source: "github".into(),
            id: full,
            slug: id.clone(),
            name,
            summary: txt(p, "summary", 400),
            logo: asset(ctx, repo, &txt(p, "logo", 600)).unwrap_or_default(),
            author: Some(txt(p, "author", 60)).filter(|a| !a.is_empty()).unwrap_or_else(|| owner.clone()),
            downloads: 0,
            url: Some(txt(p, "url", 300)).filter(|u| u.to_ascii_lowercase().starts_with("https://")).unwrap_or_else(|| format!("https://github.com/{repo}")),
            kind: "modpack".into(),
        };
        out.push(Pack { id, card, versions });
    }
    Ok(Index { name: Some(txt(v, "name", 80)).filter(|n| !n.is_empty()).unwrap_or_else(|| repo.to_string()), packs: out })
}

/// A repository without `modpacks.json`: its releases with pack files.
fn from_releases(repo: &str, info: &Value, rel: &Value) -> Index {
    let name = info["name"].as_str().unwrap_or(repo).to_string();
    let full = format!("{repo}#releases");
    let mut versions = vec![];
    for r in rel.as_array().into_iter().flatten().filter(|r| r["draft"].as_bool() != Some(true)) {
        let files: Vec<&Value> = r["assets"].as_array().into_iter().flatten().filter(|a| { let n = a["name"].as_str().unwrap_or("").to_lowercase(); n.ends_with(".mrpack") || n.ends_with(".zip") && !n.contains("server") }).collect();
        for a in &files {
            let (tag, file) = (txt(r, "tag_name", 60), txt(a, "name", 100));
            let Some(url) = a["browser_download_url"].as_str().filter(|u| u.to_ascii_lowercase().starts_with("https://")) else { continue };
            versions.push(Ver {
                source: "github".into(),
                id: if files.len() > 1 { format!("{tag}/{file}") } else { tag.clone() },
                project_id: full.clone(),
                name: if files.len() > 1 { file.clone() } else { Some(txt(r, "name", 100)).filter(|n| !n.is_empty()).unwrap_or(tag.clone()) },
                version_number: tag,
                file_name: file,
                date: txt(r, "published_at", 40),
                release: if r["prerelease"].as_bool() == Some(true) { "Beta" } else { "Release" }.into(),
                size: a["size"].as_u64().unwrap_or(0),
                url: Some(url.to_string()),
                changelog: txt(r, "body", 700),
                ..Default::default()
            });
        }
    }
    versions.sort_by(|a, b| b.date.cmp(&a.date));
    let card = Card { source: "github".into(), id: full, slug: name.clone(), name: name.clone(), summary: txt(info, "description", 400), logo: String::new(), author: repo.split('/').next().unwrap_or("").into(), downloads: 0, url: format!("https://github.com/{repo}"), kind: "modpack".into() };
    Index { name, packs: if versions.is_empty() { vec![] } else { vec![Pack { id: "releases".into(), card, versions }] } }
}

fn missing(e: Error) -> Error {
    match e {
        Error::Http { status: 404, .. } => Error::msg("This repository was not found. Check the name; private repositories are not supported."),
        Error::Http { status: 403 | 429, .. } => Error::msg("GitHub is limiting requests from your network. Try again in an hour."),
        e => e,
    }
}

/// The packs of one repository (kept in memory for a few minutes).
pub async fn index(ctx: &Ctx, repo: &str, fresh: bool) -> Result<Index> {
    let repo = parse_repo(repo).ok_or_else(|| Error::msg("Enter a repository as owner/name or paste its GitHub address."))?;
    let ck = format!("{}|{}", ctx.ep.github_raw, repo.to_lowercase());
    if !fresh {
        if let Some((t, i)) = CACHE.lock().unwrap().as_ref().and_then(|m| m.get(&ck)) {
            if Instant::now() < *t {
                return Ok(i.clone());
            }
        }
    }
    let raw = format!("{}/{repo}/HEAD/{INDEX}", ctx.ep.github_raw.trim_end_matches('/'));
    let mut keep = FRESH;
    let i = match ctx.http.get_json(ctx, &raw, &[]).await {
        Ok(v) => parse_index(ctx, &repo, &v)?,
        Err(Error::Http { status: 404, .. }) => {
            keep = FRESH_API;
            let api = format!("{}/repos/{repo}", ctx.ep.github_api.trim_end_matches('/'));
            let h = [("Accept", "application/vnd.github+json")];
            let info = ctx.http.get_json(ctx, &api, &h).await.map_err(missing)?;
            let rel = ctx.http.get_json(ctx, &format!("{api}/releases?per_page=30"), &h).await.map_err(missing)?;
            let i = from_releases(&repo, &info, &rel);
            if i.packs.is_empty() {
                return Err(Error::msg("There are no modpacks in this repository: it has neither a modpacks.json file nor releases with .zip or .mrpack files."));
            }
            i
        }
        Err(e) => return Err(missing(e)),
    };
    linfo!("Repository {repo}: {} pack(s).", i.packs.len());
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(ck, (Instant::now() + keep, i.clone()));
    Ok(i)
}

// ───────────────────────── list of repositories ─────────────────────────

pub async fn add(ctx: &Ctx, store: &Store, input: &str) -> Result<Value> {
    let repo = parse_repo(input).ok_or_else(|| Error::msg("Enter a repository as owner/name or paste its GitHub address."))?;
    let have = store.load_config().pack_repos;
    if have.iter().any(|r| r.eq_ignore_ascii_case(&repo)) {
        return Err(Error::msg("This repository is already on the list."));
    }
    if have.len() >= MAX_REPOS {
        return Err(Error::msg("The list of repositories is full. Remove one first."));
    }
    let i = index(ctx, &repo, true).await?;
    store.update_config(|c| {
        if !c.pack_repos.iter().any(|r| r.eq_ignore_ascii_case(&repo)) {
            c.pack_repos.push(repo.clone());
        }
    })?;
    linfo!("Added the pack repository {repo}.");
    Ok(json!({"repo": repo, "name": i.name, "packs": i.packs.len()}))
}

pub fn remove(store: &Store, repo: &str) -> Result<()> {
    store.update_config(|c| c.pack_repos.retain(|r| !r.eq_ignore_ascii_case(repo)))?;
    linfo!("Removed the pack repository {repo}.");
    Ok(())
}

/// Every repository on the list with the number of packs or the reason it does not work.
pub async fn status(ctx: &Ctx, repos: &[String], fresh: bool) -> Vec<Value> {
    let r = futures_util::future::join_all(repos.iter().map(|r| index(ctx, r, fresh))).await;
    repos.iter().zip(r).map(|(repo, r)| match r {
        Ok(i) => json!({"repo": repo, "name": i.name, "packs": i.packs.len()}),
        Err(e) => json!({"repo": repo, "error": e.to_string()}),
    }).collect()
}

pub async fn search(ctx: &Ctx, repos: &[String], q: &Search<'_>) -> Result<(Vec<Card>, u64)> {
    let all = futures_util::future::join_all(repos.iter().map(|r| index(ctx, r, false))).await;
    let mut err = None;
    let mut packs: Vec<Pack> = vec![];
    for (repo, r) in repos.iter().zip(all) {
        match r {
            Ok(i) => packs.extend(i.packs),
            Err(e) if e.is_cancelled() => return Err(e),
            Err(e) => {
                lwarn!("Repository {repo}: {}", e.detail());
                err = Some(e);
            }
        }
    }
    // one broken repository must not hide the others
    if packs.is_empty() {
        if let Some(e) = err {
            return Err(e);
        }
    }
    let words: Vec<String> = q.query.to_lowercase().split_whitespace().map(String::from).collect();
    packs.retain(|p| {
        let hay = format!("{} {} {} {}", p.card.name, p.card.summary, p.card.author, p.card.id).to_lowercase();
        // a version that does not say what it needs matches every filter
        let fits = |v: &Ver| q.mc.map(|m| v.mc_versions.is_empty() || v.mc_versions.iter().any(|x| x == m)).unwrap_or(true) && q.loader.map(|l| v.loaders.is_empty() || v.loaders.iter().any(|x| x == l)).unwrap_or(true);
        words.iter().all(|w| hay.contains(w)) && (q.mc.is_none() && q.loader.is_none() || p.versions.iter().any(fits))
    });
    if q.sort == "updated" {
        packs.sort_by(|a, b| b.versions.first().map(|v| &v.date).cmp(&a.versions.first().map(|v| &v.date)));
    }
    let total = packs.len() as u64;
    Ok((packs.into_iter().skip(q.offset as usize).take(q.limit as usize).map(|p| p.card).collect(), total))
}

/// The next question about this pack goes to the internet.
pub fn forget(id: &str) {
    if let (Ok((repo, _)), Some(m)) = (split_id(id), CACHE.lock().unwrap().as_mut()) {
        let end = format!("|{}", repo.to_lowercase());
        m.retain(|k, _| !k.ends_with(&end));
    }
}

pub async fn pack(ctx: &Ctx, id: &str) -> Result<Pack> {
    let (repo, pid) = split_id(id)?;
    index(ctx, &repo, false).await?.packs.into_iter().find(|p| p.id == pid).ok_or_else(|| Error::msg("This pack is no longer in the repository."))
}

fn version<'a>(p: &'a Pack, id: &str) -> Result<&'a Ver> {
    p.versions.iter().find(|v| v.id == id).ok_or_else(|| Error::msg("This version is no longer in the repository."))
}

// ───────────────────────── installing ─────────────────────────

/// What a pack file asks for.
pub struct Contents {
    pub mc: String,
    pub loader: Option<(String, String)>,
    pub lock: Vec<LockEntry>,
    pub failures: Vec<PackFailure>,
    /// RAM recommended by the author, in MB.
    pub ram: Option<u32>,
}

/// Reads an extracted CurseForge or Modrinth pack.
async fn read(ctx: &Ctx, cf_key: &str, dir: &Path) -> Result<Contents> {
    let json_of = |p: &Path| -> Result<Value> { serde_json::from_str(std::fs::read_to_string(p)?.trim_start_matches('\u{feff}')).map_err(|e| Error::msg(format!("The pack file is damaged: {e}"))) };
    let (mr, cf) = (dir.join("modrinth.index.json"), dir.join("manifest.json"));
    if mr.is_file() {
        let plan = modrinth::parse_index(&json_of(&mr)?)?;
        let mut lock = vec![];
        for f in &plan.files {
            if !modpack::safe_rel(&f.path) {
                return Err(Error::msg(format!("The pack contains an unsafe file path: {}", f.path)));
            }
            let norm = f.path.replace('\\', "/");
            let (folder, file_name) = norm.rsplit_once('/').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((String::new(), norm.clone()));
            lock.push(LockEntry { name: file_name.trim_end_matches(".jar").trim_end_matches(".zip").to_string(), kind: modpack::kind_for_folder(folder.split('/').next().unwrap_or("")).into(), file_name, folder, size: f.size, sha1: f.sha1.clone(), urls: f.urls.clone(), source: "modrinth".into(), ..Default::default() });
        }
        crate::mods::enrich_modrinth(ctx, &mut lock).await;
        return Ok(Contents { mc: plan.mc, loader: plan.loader, lock, failures: vec![], ram: None });
    }
    if !cf.is_file() {
        return Err(Error::msg("This file is not a CurseForge or Modrinth pack (it has neither manifest.json nor modrinth.index.json)."));
    }
    let m = json_of(&cf)?;
    let mc = m["minecraft"]["version"].as_str().ok_or_else(|| Error::msg("The pack manifest has no Minecraft version."))?.to_string();
    let arr = m["minecraft"]["modLoaders"].as_array().cloned().unwrap_or_default();
    let loader = match arr.iter().find(|l| l["primary"].as_bool().unwrap_or(false)).or(arr.first()).and_then(|l| l["id"].as_str()) {
        Some(i) => Some(loaders::parse_loader_id(i)?),
        None => None,
    };
    let pairs: Vec<(u64, u64)> = m["files"].as_array().into_iter().flatten().filter_map(|f| Some((f["projectID"].as_u64()?, f["fileID"].as_u64()?))).collect();
    let (lock, failures) = if pairs.is_empty() {
        (vec![], vec![])
    } else if cf_key.trim().is_empty() {
        return Err(Error::msg("The mods of this pack come from CurseForge, which needs a free API key. Add it in Settings → Pack sources."));
    } else {
        modpack::resolve_pack(ctx, &CurseForge::new(cf_key), &pairs).await?
    };
    // an unusual name of the folder with configuration
    let ov = m["overrides"].as_str().unwrap_or("overrides");
    if ov != "overrides" && modpack::safe_rel(ov) && dir.join(ov).is_dir() {
        let _ = std::fs::rename(dir.join(ov), dir.join("overrides"));
    }
    Ok(Contents { mc, loader, lock, failures, ram: m["minecraft"]["recommendedRam"].as_u64().filter(|r| *r > 0).map(|r| r.min(1 << 20) as u32) })
}

pub const OVERRIDES: [&str; 2] = ["overrides", "client-overrides"];

/// Downloads one version and unpacks it into `dir`.
pub async fn fetch(ctx: &Ctx, cf_key: &str, id: &str, version_id: &str, zip: &Path, dir: &Path) -> Result<(Pack, Ver, Contents)> {
    let p = pack(ctx, id).await?;
    let ver = version(&p, version_id)?.clone();
    let url = ver.url.clone().ok_or_else(|| Error::msg("This pack version has no file to download."))?;
    let c1 = ctx.sub(0.0, 0.6);
    let opts = crate::net::DlOpts { sha1: ver.sha1.clone(), size: Some(ver.size).filter(|s| *s > 0), retries: 2, on_progress: Some(std::sync::Arc::new(move |d, t| c1.report(if t > 0 { d as f64 / t as f64 } else { 0.5 }, "Downloading the pack…"))) };
    ctx.http.download(ctx, &url, zip, &opts).await.map_err(|e| if e.is_cancelled() { e } else { Error::msg(format!("Could not download the pack file: {}", e.detail())) })?;
    modpack::extract_archive(ctx, zip, dir).await?;
    let c = read(&ctx.sub(0.7, 1.0), cf_key, dir).await?;
    Ok((p, ver, c))
}

pub fn reference(p: &Pack, v: &Ver) -> GhRef {
    GhRef { pack: p.card.id.clone(), version: v.id.clone(), url: Some(p.card.url.clone()) }
}

pub async fn install(ctx: &Ctx, store: &Store, req: &PackReq, tmp: &Path, zip: &Path, created: &mut Option<String>) -> Result<InstallResult> {
    ctx.report(0.0, "Fetching pack information…");
    let key = store.load_config().curseforge_api_key;
    // the list of mods comes first: a missing key or a broken file is reported before anything big is downloaded
    let (p, ver, c) = fetch(&ctx.sub(0.0, 0.12), &key, &req.project_id, &req.version_id, zip, tmp).await?;
    let name = req.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| p.card.name.clone());
    linfo!("Pack from GitHub: {} – {} (Minecraft {}, {} files)", p.card.id, ver.id, c.mc, c.lock.len());
    let id = store.unique_instance_id(&name, chrono::Utc::now().timestamp() as u64);
    let game = ctx.paths.game_dir(&id);
    *created = Some(id.clone());
    tokio::fs::create_dir_all(&game).await?;
    let v = modpack::verifier(ctx);
    let rt = modpack::prepare_runtime(&ctx.sub(0.12, 0.6), &v, &c.mc, &c.loader).await?;
    modpack::save_lock(ctx, &id, &c.lock)?;
    let (st, f2) = modpack::sync_pack(&ctx.sub(0.6, 0.95), &v, &c.lock, &game, Mode::Fast).await?;
    v.save();
    let mut failures = c.failures;
    failures.extend(f2);
    linfo!("Files: {} in the pack, {} downloaded, {} failed.", c.lock.len(), st.downloaded, failures.len());
    ctx.report(0.96, "Copying config files…");
    modpack::copy_overrides(ctx, tmp, &OVERRIDES, &game).await?;
    crate::updates::save_owned(ctx, &id, &c.lock);
    let cap = (crate::app::total_ram_mb() * 65 / 100).max(2048) as u32;
    let global = store.load_config().ram;
    let inst = Instance {
        id,
        name,
        pack_name: p.card.name.clone(),
        pack_version: ver.name.clone(),
        logo: Some(p.card.logo.clone()).filter(|l| !l.is_empty()),
        mc_version: c.mc,
        loader: c.loader.map(|(kind, version)| LoaderRef { kind, version }),
        version_id: rt.version_id,
        java_major: rt.java_major,
        created: chrono::Utc::now().timestamp_millis(),
        // only ever more than the player's own setting, and never more than the computer can give
        ram: c.ram.map(|r| r.clamp(1024, cap)).filter(|r| *r > global),
        warnings: failures.len() as u32,
        origin: "github".into(),
        gh: Some(reference(&p, &ver)),
        ..Default::default()
    };
    store.save_instance(&inst)?;
    linfo!("Installation finished: {} (failed files: {}).", inst.name, failures.len());
    ctx.report(1.0, "Done!");
    Ok(InstallResult { instance: inst, failures })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_names() {
        for s in ["a/b", " a/b ", "https://github.com/a/b", "https://github.com/a/b/", "github.com/a/b.git", "HTTPS://GitHub.com/a/b/tree/main/x?tab=1#y", "git@github.com:a/b.git"] {
            assert_eq!(parse_repo(s).as_deref(), Some("a/b"), "{s}");
        }
        for s in ["", "a", "a/", "a/b/c", "https://example.com/a/b", "https://github.com/a", "../b", "a/..", "a b/c", "https://evil.com/github.com/a/b"] {
            assert_eq!(parse_repo(s), None, "{s}");
        }
    }
}
