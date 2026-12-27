//! Updates: a new pack version (with a preview of changes) and updates of individual mods.
//! A snapshot is taken before every change, so everything can be undone.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Serialize;
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::curseforge::{cdn_urls, CurseForge};
use crate::error::{Error, Result};
use crate::files::Mode;
use crate::modpack::{self, LockEntry, PackFailure};
use crate::providers::{self, Ver};
use crate::store::{CfRef, GhRef, Instance, LoaderRef, MrRef, Store};
use crate::{linfo, loaders, lwarn, modrinth};

fn key(e: &LockEntry) -> String {
    let p = e.pid();
    if p.is_empty() {
        format!("{}|f|{}", e.folder, e.file_name)
    } else {
        format!("{}|p|{p}", e.folder)
    }
}

fn is_content(e: &LockEntry) -> bool {
    matches!(e.folder.as_str(), "mods" | "shaderpacks" | "resourcepacks" | "datapacks")
}

// ───────────────────────── mods ─────────────────────────

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdate {
    pub folder: String,
    pub file_name: String,
    pub name: String,
    pub icon: Option<String>,
    pub current: String,
    pub latest: String,
    pub source: String,
    pub project_id: String,
    pub new_file_name: String,
    pub release: String,
    pub changelog: String,
    #[serde(skip)]
    pub ver: Ver,
}

fn is_mr(e: &LockEntry) -> bool {
    e.mr_project.is_some() && e.sha1.is_some()
}

pub async fn check_mods(ctx: &Ctx, store: &Store, id: &str) -> Result<Vec<ModUpdate>> {
    let inst = store.get_instance(id)?;
    let lock = modpack::load_lock(ctx, id).unwrap_or_default();
    let loader = inst.loader.as_ref().map(|l| l.kind.clone());
    let cf_key = store.load_config().curseforge_api_key;
    let mut out: Vec<ModUpdate> = vec![];
    let mk = |e: &LockEntry, v: &Ver| ModUpdate {
        folder: e.folder.clone(),
        file_name: e.file_name.clone(),
        name: e.name.clone(),
        icon: e.icon.clone(),
        current: if e.version.is_empty() { e.file_name.clone() } else { e.version.clone() },
        latest: if v.name.is_empty() { v.file_name.clone() } else { v.name.clone() },
        source: v.source.clone(),
        project_id: e.pid(),
        new_file_name: v.file_name.clone(),
        release: v.release.clone(),
        changelog: v.changelog.clone(),
        ver: v.clone(),
    };
    // Modrinth – one query by SHA1 hashes (mods and add-ons separately, because the loader filter differs)
    ctx.report(0.05, "Checking for updates (Modrinth)…");
    for is_mod in [true, false] {
        let group: Vec<&LockEntry> = lock.iter().filter(|e| is_content(e) && is_mr(e) && (e.folder == "mods") == is_mod).collect();
        if group.is_empty() || (is_mod && loader.is_none()) {
            continue;
        }
        let hashes: Vec<&String> = group.iter().filter_map(|e| e.sha1.as_ref()).collect();
        let mut body = json!({"hashes": hashes, "algorithm": "sha1", "game_versions": [inst.mc_version]});
        if is_mod {
            body["loaders"] = json!(modrinth::loader_filter("mod", loader.as_deref()));
        }
        let url = format!("{}/version_files/update", ctx.ep.modrinth_api);
        match ctx.http.post_json(ctx, &url, &[], &body).await {
            Ok(r) => {
                for e in group {
                    let Some(v) = e.sha1.as_ref().map(|h| &r[h]).filter(|v| v.is_object()) else { continue };
                    let nv = modrinth::ver_from(v);
                    if nv.file_name.is_empty() || nv.sha1 == e.sha1 || nv.release == "Alpha" || e.mr_version.as_deref() == Some(nv.id.as_str()) {
                        continue;
                    }
                    out.push(mk(e, &nv));
                }
            }
            Err(e) if e.is_cancelled() => return Err(e),
            Err(e) => lwarn!("Could not check for updates on Modrinth: {}", e.detail()),
        }
    }
    // CurseForge – one query per project
    let cf_items: Vec<LockEntry> = lock.iter().filter(|e| is_content(e) && e.project_id > 0 && e.file_id > 0 && !is_mr(e) && e.source != "file" && e.source != "modrinth").cloned().collect();
    if !cf_items.is_empty() && !cf_key.is_empty() {
        ctx.report(0.4, "Checking for updates (CurseForge)…");
        let res: std::sync::Mutex<Vec<ModUpdate>> = std::sync::Mutex::new(vec![]);
        let done = std::sync::atomic::AtomicUsize::new(0);
        let total = cf_items.len();
        let (mc, loader2) = (inst.mc_version.clone(), loader.clone());
        crate::net::pool(ctx, cf_items, 6, |e| {
            let (res, done, mc, loader2, cf_key, mk) = (&res, &done, &mc, &loader2, &cf_key, &mk);
            async move {
                let kind = if e.kind.is_empty() { "mod" } else { e.kind.as_str() };
                if kind == "mod" && loader2.is_none() {
                    return Ok(());
                }
                match providers::versions(ctx, cf_key, "curseforge", kind, &e.project_id.to_string(), Some(mc), loader2.as_deref()).await {
                    Ok(list) => {
                        let cur = list.iter().position(|v| v.id == e.file_id.to_string());
                        if let (Some(best), Some(ci)) = (providers::pick_best(&list), cur) {
                            let bi = list.iter().position(|v| v.id == best.id).unwrap_or(0);
                            if bi < ci && best.release != "Alpha" {
                                res.lock().unwrap().push(mk(&e, best));
                            }
                        }
                    }
                    Err(er) if er.is_cancelled() => return Err(er),
                    Err(er) => lwarn!("Updates: could not check “{}”: {}", e.name, er.detail()),
                }
                let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                ctx.report(0.4 + 0.55 * n as f64 / total as f64, "Checking for updates (CurseForge)…");
                Ok(())
            }
        })
        .await?;
        out.extend(res.into_inner().unwrap());
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    linfo!("Mod updates in “{}”: {} available.", inst.name, out.len());
    ctx.report(1.0, "Done");
    Ok(out)
}

pub struct ModApply {
    pub updated: Vec<String>,
    pub failures: Vec<PackFailure>,
    pub snapshot: Option<String>,
}

/// Updates the given files (empty `only` = all available updates).
pub async fn apply_mods(ctx: &Ctx, store: &Store, id: &str, only: &[String]) -> Result<ModApply> {
    let list = check_mods(&ctx.sub(0.0, 0.3), store, id).await?;
    let list: Vec<ModUpdate> = list.into_iter().filter(|u| only.is_empty() || only.contains(&u.file_name)).collect();
    if list.is_empty() {
        ctx.report(1.0, "Everything is up to date");
        return Ok(ModApply { updated: vec![], failures: vec![], snapshot: None });
    }
    ctx.report(0.3, "Saving a snapshot before updating…");
    let snap = crate::snapshot::create_blocking(&ctx.sub(0.3, 0.45), id, &format!("Before mod update ({})", list.len()), false).map(|s| s.id).ok();
    let mut lock = modpack::load_lock(ctx, id).unwrap_or_default();
    let game = ctx.paths.game_dir(id);
    let mut news: Vec<(usize, LockEntry)> = vec![];
    for u in &list {
        let Some(i) = lock.iter().position(|e| e.folder == u.folder && e.file_name == u.file_name) else { continue };
        let mut n = lock[i].clone();
        n.file_name = u.ver.file_name.clone();
        n.size = u.ver.size;
        n.sha1 = u.ver.sha1.clone();
        n.url = u.ver.url.clone();
        n.urls = vec![];
        n.version = u.latest.clone();
        if u.ver.source == "modrinth" {
            n.mr_version = Some(u.ver.id.clone());
            n.source = "modrinth".into();
        } else {
            n.file_id = u.ver.id.parse().unwrap_or(0);
        }
        news.push((i, n));
    }
    let new_entries: Vec<LockEntry> = news.iter().map(|(_, n)| n.clone()).collect();
    let v = modpack::verifier(ctx);
    let (_, failures) = modpack::sync_pack(&ctx.sub(0.45, 0.95), &v, &new_entries, &game, Mode::Fast).await?;
    v.save();
    let failed: HashSet<String> = failures.iter().map(|f| f.name.clone()).collect();
    let mut updated = vec![];
    for (i, n) in news {
        if failed.contains(&n.name) {
            // the new file failed to download – the old one stays
            let _ = std::fs::remove_file(game.join(&n.folder).join(n.disk_name()));
            continue;
        }
        let old = lock[i].clone();
        if old.file_name != n.file_name {
            let _ = std::fs::remove_file(game.join(&old.folder).join(old.disk_name()));
        }
        updated.push(n.name.clone());
        lock[i] = n;
    }
    modpack::save_lock(ctx, id, &lock)?;
    linfo!("Updated {} files in {id}, errors: {}.", updated.len(), failures.len());
    ctx.report(1.0, "Done!");
    Ok(ModApply { updated, failures, snapshot: snap })
}

// ───────────────────────── pack ─────────────────────────

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VerBrief {
    pub id: String,
    pub name: String,
    pub date: String,
    pub release: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PackInfo {
    pub supported: bool,
    pub current: String,
    pub current_id: String,
    pub latest: Option<VerBrief>,
    pub versions: Vec<VerBrief>,
    pub available: bool,
}

pub async fn check_pack(ctx: &Ctx, store: &Store, id: &str) -> Result<PackInfo> {
    let inst = store.get_instance(id)?;
    let mut info = PackInfo { supported: false, current: inst.pack_version.clone(), current_id: String::new(), latest: None, versions: vec![], available: false };
    let list: Vec<Ver> = if let Some(mr) = inst.mr.as_ref().filter(|_| inst.origin == "modrinth") {
        info.supported = true;
        info.current_id = mr.version_id.clone();
        let mut l = modrinth::versions(ctx, &mr.project_id, None, &[]).await?;
        l.sort_by(|a, b| b.date.cmp(&a.date));
        l
    } else if let Some(gh) = inst.gh.as_ref().filter(|_| inst.origin == "github") {
        info.supported = true;
        info.current_id = gh.version.clone();
        crate::repo::pack(ctx, &gh.pack).await?.versions
    } else if let Some(cf) = inst.cf.as_ref().filter(|_| inst.origin != "custom") {
        info.supported = true;
        info.current_id = cf.file_id.to_string();
        let key = store.load_config().curseforge_api_key;
        let files = CurseForge::new(&key).list_files(ctx, cf.project_id).await?;
        let mut l: Vec<Ver> = files.iter().filter(|f| !f.server_pack && f.available).map(providers::cf_ver).collect();
        l.sort_by(|a, b| b.date.cmp(&a.date));
        l
    } else {
        return Ok(info);
    };
    info.versions = list.iter().take(25).map(|v| VerBrief { id: v.id.clone(), name: v.name.clone(), date: v.date.clone(), release: v.release.clone() }).collect();
    if let Some(best) = providers::pick_best(&list) {
        let bi = list.iter().position(|v| v.id == best.id).unwrap_or(0);
        let ci = list.iter().position(|v| v.id == info.current_id);
        info.latest = Some(VerBrief { id: best.id.clone(), name: best.name.clone(), date: best.date.clone(), release: best.release.clone() });
        info.available = best.id != info.current_id && ci.map(|c| bi < c).unwrap_or(true);
    }
    Ok(info)
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiffItem {
    pub name: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub icon: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PackDiff {
    pub version_name: String,
    pub added: Vec<DiffItem>,
    pub removed: Vec<DiffItem>,
    pub updated: Vec<DiffItem>,
    pub unchanged: u32,
    pub kept_user: u32,
    pub mc_from: String,
    pub mc_to: String,
    pub loader_from: String,
    pub loader_to: String,
    pub applied: bool,
    pub failures: Vec<PackFailure>,
    pub snapshot: Option<String>,
    /// How many worlds were copied before the update.
    pub worlds: u32,
}

struct NewPack {
    mc: String,
    loader: Option<(String, String)>,
    lock: Vec<LockEntry>,
    failures: Vec<PackFailure>,
    overrides: Vec<&'static str>,
    name: String,
    cf: Option<(u64, u64)>,
    cf_pairs: Vec<(u64, u64)>,
    mr: Option<MrRef>,
    gh: Option<GhRef>,
}

async fn fetch_new(ctx: &Ctx, store: &Store, inst: &Instance, version_id: &str, tmp_dir: &Path) -> Result<NewPack> {
    let zip = tmp_dir.join("pack.zip");
    let ex = tmp_dir.join("x");
    tokio::fs::create_dir_all(tmp_dir).await?;
    if let Some(gh) = inst.gh.as_ref().filter(|_| inst.origin == "github") {
        let key = store.load_config().curseforge_api_key;
        let (p, ver, c) = crate::repo::fetch(ctx, &key, &gh.pack, version_id, &zip, &ex).await?;
        return Ok(NewPack { mc: c.mc, loader: c.loader, lock: c.lock, failures: c.failures, overrides: crate::repo::OVERRIDES.to_vec(), name: ver.name.clone(), cf: None, cf_pairs: vec![], mr: None, gh: Some(crate::repo::reference(&p, &ver)) });
    }
    if let Some(mr) = inst.mr.as_ref().filter(|_| inst.origin == "modrinth") {
        let ver = modrinth::version(ctx, version_id).await?;
        let url = ver.url.clone().ok_or_else(|| Error::msg("This pack version has no file to download."))?;
        modpack::download_archive(&ctx.sub(0.0, 0.3), &[url], &zip, ver.size).await?;
        modpack::extract_archive(ctx, &zip, &ex).await?;
        let ip = ex.join("modrinth.index.json");
        if !ip.exists() {
            return Err(Error::msg("The file has no modrinth.index.json."));
        }
        let index: Value = serde_json::from_str(tokio::fs::read_to_string(&ip).await?.trim_start_matches('\u{feff}'))?;
        let plan = modrinth::parse_index(&index)?;
        let mut lock = vec![];
        for f in &plan.files {
            if !modpack::safe_rel(&f.path) {
                return Err(Error::msg(format!("The pack contains an unsafe file path: {}", f.path)));
            }
            let norm = f.path.replace('\\', "/");
            let (folder, file_name) = norm.rsplit_once('/').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((String::new(), norm.clone()));
            lock.push(LockEntry {
                name: file_name.trim_end_matches(".jar").trim_end_matches(".zip").to_string(),
                kind: modpack::kind_for_folder(folder.split('/').next().unwrap_or("")).into(),
                file_name,
                folder,
                size: f.size,
                sha1: f.sha1.clone(),
                urls: f.urls.clone(),
                source: "modrinth".into(),
                ..Default::default()
            });
        }
        crate::mods::enrich_modrinth(&ctx.sub(0.3, 0.4), &mut lock).await;
        Ok(NewPack { mc: plan.mc, loader: plan.loader, lock, failures: vec![], overrides: vec!["overrides", "client-overrides"], name: ver.name.clone(), cf: None, cf_pairs: vec![], mr: Some(MrRef { project_id: mr.project_id.clone(), version_id: ver.id, url: mr.url.clone() }), gh: None })
    } else {
        let cf_ref = inst.cf.as_ref().ok_or_else(|| Error::msg("This instance does not come from a pack."))?;
        let file_id: u64 = version_id.parse().map_err(|_| Error::msg("Invalid version identifier."))?;
        let key = store.load_config().curseforge_api_key;
        let cf = CurseForge::new(&key);
        let file = cf.get_file(ctx, cf_ref.project_id, file_id).await?;
        let mut urls: Vec<String> = file.download_url.iter().cloned().collect();
        for u in cdn_urls(ctx, file.id, &file.file_name) {
            if !urls.contains(&u) {
                urls.push(u);
            }
        }
        modpack::download_archive(&ctx.sub(0.0, 0.3), &urls, &zip, file.size).await?;
        modpack::extract_archive(ctx, &zip, &ex).await?;
        let mp = ex.join("manifest.json");
        if !mp.exists() {
            return Err(Error::msg("The file has no manifest.json."));
        }
        let manifest: Value = serde_json::from_str(tokio::fs::read_to_string(&mp).await?.trim_start_matches('\u{feff}'))?;
        let mc = manifest["minecraft"]["version"].as_str().ok_or_else(|| Error::msg("The manifest has no Minecraft version."))?.to_string();
        let arr = manifest["minecraft"]["modLoaders"].as_array().cloned().unwrap_or_default();
        let entry = arr.iter().find(|l| l["primary"].as_bool().unwrap_or(false)).or(arr.first());
        let loader = match entry.and_then(|l| l["id"].as_str()) {
            Some(i) => Some(loaders::parse_loader_id(i)?),
            None => None,
        };
        let pairs: Vec<(u64, u64)> = manifest["files"].as_array().map(|a| a.iter().filter_map(|f| Some((f["projectID"].as_u64()?, f["fileID"].as_u64()?))).collect()).unwrap_or_default();
        let (lock, failures) = modpack::resolve_pack(&ctx.sub(0.3, 0.45), &cf, &pairs).await?;
        let ov: &'static str = match manifest["overrides"].as_str() {
            Some("overrides") | None => "overrides",
            Some(_) => "overrides",
        };
        let ov_name = manifest["overrides"].as_str().unwrap_or("overrides").to_string();
        if ov_name != ov && ex.join(&ov_name).exists() {
            // unusual folder name – move it to the standard name
            let _ = std::fs::rename(ex.join(&ov_name), ex.join(ov));
        }
        Ok(NewPack { mc, loader, lock, failures, overrides: vec![ov], name: file.name.clone(), cf: Some((cf_ref.project_id, file.id)), cf_pairs: pairs, mr: None, gh: None })
    }
}

fn copy_missing(src: &Path, dst: &Path, overwrite: bool) -> std::io::Result<u32> {
    let mut n = 0;
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let (from, to) = (e.path(), dst.join(e.file_name()));
        if e.file_type()?.is_dir() {
            n += copy_missing(&from, &to, overwrite)?;
        } else if overwrite || !to.exists() {
            std::fs::copy(&from, &to)?;
            n += 1;
        }
    }
    Ok(n)
}

fn brief(e: &LockEntry) -> String {
    if e.version.is_empty() {
        e.file_name.clone()
    } else {
        e.version.clone()
    }
}

/// Compares current mods with the new pack version; with `apply` it makes the changes (after taking a snapshot).
pub async fn update_pack(ctx: &Ctx, store: &Store, id: &str, version_id: &str, apply: bool, overwrite_config: bool) -> Result<PackDiff> {
    let inst = store.get_instance(id)?;
    let tmp = ctx.paths.tmp.join(format!("upd-{id}"));
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    let res = update_inner(ctx, store, inst, version_id, apply, overwrite_config, &tmp).await;
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    res
}

/// Keys of files that belong to the pack (not added by the player). Stored in `pack-owned.json`;
/// for older instances computed from the ORIGINAL pack version. `None` = cannot be determined (nothing is removed).
async fn owned_set(ctx: &Ctx, store: &Store, inst: &Instance, tmp: &Path) -> Option<HashSet<String>> {
    let f = ctx.paths.instance_dir(&inst.id).join("pack-owned.json");
    if let Ok(t) = std::fs::read_to_string(&f) {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(&t) {
            return Some(v.into_iter().collect());
        }
    }
    let cur = match (inst.origin.as_str(), &inst.mr, &inst.cf) {
        ("github", ..) => inst.gh.as_ref()?.version.clone(),
        ("modrinth", Some(m), _) => m.version_id.clone(),
        (_, _, Some(c)) => c.file_id.to_string(),
        _ => return None,
    };
    let old_tmp = tmp.with_file_name(format!("{}-old", tmp.file_name()?.to_string_lossy()));
    let _ = tokio::fs::remove_dir_all(&old_tmp).await;
    let r = fetch_new(&ctx.sub(0.0, 0.0), store, inst, &cur, &old_tmp).await;
    let _ = tokio::fs::remove_dir_all(&old_tmp).await;
    match r {
        Ok(p) => {
            let set: HashSet<String> = p.lock.iter().map(key).collect();
            write_owned(ctx, &inst.id, &set);
            Some(set)
        }
        Err(e) => {
            lwarn!("Could not determine which files belong to the pack ({}). Nothing will be removed automatically.", e.detail());
            None
        }
    }
}

/// Remembers which files came with the pack.
pub(crate) fn save_owned(ctx: &Ctx, id: &str, lock: &[LockEntry]) {
    write_owned(ctx, id, &lock.iter().map(key).collect());
}

fn write_owned(ctx: &Ctx, id: &str, set: &HashSet<String>) {
    let mut v: Vec<&String> = set.iter().collect();
    v.sort();
    if let Ok(b) = serde_json::to_vec(&v) {
        let _ = std::fs::write(ctx.paths.instance_dir(id).join("pack-owned.json"), b);
    }
}

async fn update_inner(ctx: &Ctx, store: &Store, mut inst: Instance, version_id: &str, apply: bool, overwrite_config: bool, tmp: &Path) -> Result<PackDiff> {
    let id = inst.id.clone();
    let np = fetch_new(&ctx.sub(0.0, 0.4), store, &inst, version_id, tmp).await?;
    let old = modpack::load_lock(ctx, &id).unwrap_or_default();
    let owned = owned_set(ctx, store, &inst, tmp).await;
    // a file is the player's when it has the user flag or does not belong to the original pack (or we cannot tell)
    let is_user = |o: &LockEntry| o.user || owned.as_ref().map(|s| !s.contains(&key(o))).unwrap_or(true);
    let new_keys: HashMap<String, &LockEntry> = np.lock.iter().map(|e| (key(e), e)).collect();
    let old_keys: HashMap<String, &LockEntry> = old.iter().map(|e| (key(e), e)).collect();
    let mut diff = PackDiff { version_name: np.name.clone(), mc_from: inst.mc_version.clone(), mc_to: np.mc.clone(), loader_from: inst.loader.as_ref().map(|l| format!("{} {}", l.kind, l.version)).unwrap_or_default(), loader_to: np.loader.as_ref().map(|l| format!("{} {}", l.0, l.1)).unwrap_or_default(), failures: np.failures.iter().cloned().collect(), ..Default::default() };
    for e in &np.lock {
        match old_keys.get(&key(e)) {
            None => diff.added.push(DiffItem { name: e.name.clone(), from: None, to: Some(brief(e)), icon: e.icon.clone() }),
            Some(o) if o.file_name != e.file_name || (o.sha1.is_some() && e.sha1.is_some() && o.sha1 != e.sha1) => diff.updated.push(DiffItem { name: e.name.clone(), from: Some(brief(o)), to: Some(brief(e)), icon: e.icon.clone() }),
            Some(_) => diff.unchanged += 1,
        }
    }
    for o in &old {
        if is_user(o) {
            diff.kept_user += 1;
        } else if !new_keys.contains_key(&key(o)) {
            diff.removed.push(DiffItem { name: o.name.clone(), from: Some(brief(o)), to: None, icon: o.icon.clone() });
        }
    }
    for l in [&mut diff.added, &mut diff.removed, &mut diff.updated] {
        l.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    }
    if !apply {
        ctx.report(1.0, "Done");
        return Ok(diff);
    }

    ctx.report(0.42, "Saving a snapshot before updating…");
    let snap = crate::snapshot::create_blocking(&ctx.sub(0.42, 0.5), &id, &format!("Before pack update to {}", np.name), false)?;
    diff.snapshot = Some(snap.id);
    // snapshots leave worlds out, but a new pack version can damage them (removed mods, a newer Minecraft)
    {
        let (c, i, why) = (ctx.sub(0.5, 0.55), id.clone(), format!("Before pack update to {}", np.name));
        diff.worlds = tokio::task::spawn_blocking(move || crate::worlds::backup_all(&c, &i, &why)).await?? as u32;
    }

    // environment (when Minecraft/loader changed)
    let v = modpack::verifier(ctx);
    let same_env = np.mc == inst.mc_version && inst.loader.as_ref().map(|l| (l.kind.clone(), l.version.clone())) == np.loader;
    if !same_env {
        let rt = modpack::prepare_runtime(&ctx.sub(0.55, 0.7), &v, &np.mc, &np.loader).await?;
        inst.version_id = rt.version_id;
        inst.java_major = rt.java_major;
        inst.mc_version = np.mc.clone();
        inst.loader = np.loader.clone().map(|(kind, version)| LoaderRef { kind, version });
    }
    // new lock = new pack + player mods; keep the enabled state
    let game = ctx.paths.game_dir(&id);
    let mut lock: Vec<LockEntry> = np.lock.clone();
    for e in lock.iter_mut() {
        if let Some(o) = old_keys.get(&key(e)) {
            e.disabled = o.disabled;
        }
    }
    let new_set: HashSet<String> = lock.iter().map(key).collect();
    for o in &old {
        if is_user(o) && !new_set.contains(&key(o)) {
            lock.push(o.clone());
        }
    }
    // remove files that are no longer in the pack or were renamed
    for o in &old {
        if is_user(o) {
            continue;
        }
        let gone = match new_keys.get(&key(o)) {
            None => true,
            Some(n) => n.file_name != o.file_name,
        };
        if gone {
            let _ = std::fs::remove_file(game.join(&o.folder).join(o.disk_name()));
        }
    }
    let (_, f2) = modpack::sync_pack(&ctx.sub(0.7, 0.93), &v, &lock, &game, Mode::Fast).await?;
    v.save();
    diff.failures.extend(f2);
    modpack::save_lock(ctx, &id, &lock)?;
    save_owned(ctx, &id, &np.lock);
    ctx.report(0.95, "Updating config files…");
    for name in &np.overrides {
        let o = tmp.join("x").join(name);
        if o.exists() {
            let (o2, g2) = (o.clone(), game.clone());
            let n = tokio::task::spawn_blocking(move || copy_missing(&o2, &g2, overwrite_config)).await??;
            linfo!("Pack config: copied {n} files (overwrite: {overwrite_config}).");
        }
    }
    inst.pack_version = np.name.clone();
    inst.warnings = diff.failures.len() as u32;
    if let Some((p, f)) = np.cf {
        inst.cf = Some(CfRef { project_id: p, file_id: f, url: inst.cf.as_ref().and_then(|c| c.url.clone()) });
        let legacy: Vec<Value> = np.cf_pairs.iter().map(|(p, f)| json!({"p": p, "f": f})).collect();
        let _ = tokio::fs::write(ctx.paths.instance_dir(&id).join("pack-files.json"), serde_json::to_vec(&legacy)?).await;
    }
    if let Some(m) = np.mr {
        inst.mr = Some(m);
    }
    if let Some(g) = np.gh {
        inst.gh = Some(g);
    }
    store.save_instance(&inst)?;
    diff.applied = true;
    linfo!("Updated pack “{}” to {} (+{} −{} ↑{}).", inst.name, np.name, diff.added.len(), diff.removed.len(), diff.updated.len());
    ctx.report(1.0, "Done!");
    Ok(diff)
}
