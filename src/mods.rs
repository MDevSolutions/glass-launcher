//! Managing instance content: list, add (with dependencies), enable/disable, remove.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Serialize;
use serde_json::json;

use crate::ctx::Ctx;
use crate::curseforge::CurseForge;
use crate::error::{Error, Result};
use crate::files::Mode;
use crate::modpack::{self, kind_for_folder, safe_rel, LockEntry, PackFailure};
use crate::providers::{self, Card, Ver};
use crate::store::{Instance, Store};
use crate::{linfo, lwarn, modrinth};

pub const FOLDERS: [&str; 4] = ["mods", "shaderpacks", "resourcepacks", "datapacks"];

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub kind: String,
    pub folder: String,
    pub file_name: String,
    pub enabled: bool,
    pub size: u64,
    pub name: String,
    pub version: String,
    pub icon: Option<String>,
    pub source: String,
    pub project_id: String,
    /// Id of the installed version in its source ("" = not known).
    pub version_id: String,
    pub url: Option<String>,
    pub missing: bool,
    pub dep: bool,
    pub tracked: bool,
}

/// Fills in names, icons and Modrinth project ids for entries (from `.mrpack`) using SHA1 hashes.
pub async fn enrich_modrinth(ctx: &Ctx, lock: &mut [LockEntry]) {
    let hashes: Vec<String> = lock.iter().filter(|e| matches!(e.kind.as_str(), "mod" | "shader" | "resourcepack" | "datapack")).filter_map(|e| e.sha1.clone()).collect();
    if hashes.is_empty() {
        return;
    }
    let url = format!("{}/version_files", ctx.ep.modrinth_api);
    let r = match ctx.http.post_json(ctx, &url, &[], &json!({"hashes": hashes, "algorithm": "sha1"})).await {
        Ok(r) => r,
        Err(e) => {
            lwarn!("Could not identify mods on Modrinth (file names will be kept): {}", e.detail());
            return;
        }
    };
    let mut ids: HashSet<String> = HashSet::new();
    for e in lock.iter() {
        if let Some(pid) = e.sha1.as_ref().and_then(|h| r[h]["project_id"].as_str()) {
            ids.insert(pid.to_string());
        }
    }
    let ids: Vec<String> = ids.into_iter().collect();
    let mut cards: HashMap<String, Card> = HashMap::new();
    for chunk in ids.chunks(100) {
        match modrinth::projects(ctx, chunk).await {
            Ok(list) => cards.extend(list.into_iter().map(|c| (c.id.clone(), c))),
            Err(e) => lwarn!("Could not fetch Modrinth project names: {}", e.detail()),
        }
    }
    for e in lock.iter_mut() {
        let Some(v) = e.sha1.as_ref().map(|h| &r[h]).filter(|v| v.is_object()) else { continue };
        let pid = v["project_id"].as_str().unwrap_or("").to_string();
        e.mr_project = Some(pid.clone());
        e.mr_version = v["id"].as_str().map(String::from);
        e.version = v["version_number"].as_str().unwrap_or("").to_string();
        if let Some(c) = cards.get(&pid) {
            e.name = c.name.clone();
            e.icon = if c.logo.is_empty() { None } else { Some(c.logo.clone()) };
            e.site = Some(c.url.clone());
        }
    }
}

fn file_size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

fn stem(n: &str) -> String {
    n.trim_end_matches(".jar").trim_end_matches(".zip").to_string()
}

/// Instance content list: files on disk merged with data from `pack-lock.json`.
pub fn list(ctx: &Ctx, id: &str) -> Vec<Row> {
    let game_dir = ctx.paths.game_dir(id);
    let lock = modpack::load_lock(ctx, id).unwrap_or_default();
    let by_disk: HashMap<(String, String), &LockEntry> = lock.iter().map(|e| ((e.folder.clone(), e.disk_name()), e)).collect();
    let mut rows: Vec<Row> = vec![];
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for folder in FOLDERS {
        let Ok(rd) = std::fs::read_dir(game_dir.join(folder)) else { continue };
        for ent in rd.flatten() {
            let path = ent.path();
            let disk = ent.file_name().to_string_lossy().to_string();
            let is_dir = path.is_dir();
            let lower = disk.to_lowercase();
            let enabled = !lower.ends_with(".disabled");
            let base = if enabled { disk.clone() } else { disk[..disk.len() - ".disabled".len()].to_string() };
            let bl = base.to_lowercase();
            if !(bl.ends_with(".jar") || bl.ends_with(".zip") || (is_dir && folder != "mods")) {
                continue;
            }
            seen.insert((folder.to_string(), disk.clone()));
            let e = by_disk.get(&(folder.to_string(), disk.clone()));
            rows.push(Row {
                kind: kind_for_folder(folder).into(),
                folder: folder.into(),
                file_name: base.clone(),
                enabled,
                size: if is_dir { 0 } else { file_size(&path) },
                name: e.map(|e| e.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| stem(&base)),
                version: e.map(|e| e.version.clone()).unwrap_or_default(),
                icon: e.and_then(|e| e.icon.clone()),
                source: e.map(|e| if e.source == "file" || e.source.is_empty() { "curseforge".to_string() } else { e.source.clone() }).filter(|_| e.map(|e| !e.pid().is_empty()).unwrap_or(false)).unwrap_or_default(),
                project_id: e.map(|e| e.pid()).unwrap_or_default(),
                version_id: e.map(|e| e.vid()).unwrap_or_default(),
                url: e.and_then(|e| e.site.clone()),
                missing: false,
                dep: e.map(|e| e.dep).unwrap_or(false),
                tracked: e.is_some(),
            });
        }
    }
    for e in &lock {
        if !FOLDERS.contains(&e.folder.as_str()) || seen.contains(&(e.folder.clone(), e.disk_name())) {
            continue;
        }
        rows.push(Row {
            kind: kind_for_folder(&e.folder).into(),
            folder: e.folder.clone(),
            file_name: e.file_name.clone(),
            enabled: !e.disabled,
            size: e.size,
            name: if e.name.is_empty() { stem(&e.file_name) } else { e.name.clone() },
            version: e.version.clone(),
            icon: e.icon.clone(),
            source: if e.pid().is_empty() { String::new() } else if e.source == "modrinth" { "modrinth".into() } else { "curseforge".into() },
            project_id: e.pid(),
            version_id: e.vid(),
            url: e.site.clone(),
            missing: true,
            dep: e.dep,
            tracked: true,
        });
    }
    rows.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    rows
}

fn check_target(folder: &str, file: &str) -> Result<()> {
    if !FOLDERS.contains(&folder) || !safe_rel(file) || file.contains(['/', '\\']) {
        return Err(Error::msg("Invalid file path."));
    }
    Ok(())
}

pub fn toggle(ctx: &Ctx, id: &str, folder: &str, file: &str, enabled: bool) -> Result<()> {
    check_target(folder, file)?;
    let dir = ctx.paths.game_dir(id).join(folder);
    let (on, off) = (dir.join(file), dir.join(format!("{file}.disabled")));
    let (from, to) = if enabled { (&off, &on) } else { (&on, &off) };
    if from.exists() {
        std::fs::rename(from, to)?;
    } else if !to.exists() {
        // file missing on disk – only the record changes (it will be downloaded in the right form)
    }
    if let Some(mut lock) = modpack::load_lock(ctx, id) {
        let mut changed = false;
        for e in lock.iter_mut().filter(|e| e.folder == folder && e.file_name == file) {
            e.disabled = !enabled;
            changed = true;
        }
        if changed {
            modpack::save_lock(ctx, id, &lock)?;
        }
    }
    Ok(())
}

pub fn remove(ctx: &Ctx, id: &str, folder: &str, file: &str) -> Result<()> {
    check_target(folder, file)?;
    let dir = ctx.paths.game_dir(id).join(folder);
    for n in [file.to_string(), format!("{file}.disabled")] {
        let p = dir.join(&n);
        if p.is_dir() {
            std::fs::remove_dir_all(&p)?;
        } else if p.exists() {
            std::fs::remove_file(&p)?;
        }
    }
    if let Some(mut lock) = modpack::load_lock(ctx, id) {
        let before = lock.len();
        lock.retain(|e| !(e.folder == folder && e.file_name == file));
        if lock.len() != before {
            modpack::save_lock(ctx, id, &lock)?;
        }
    }
    Ok(())
}

pub struct AddReq {
    pub source: String,
    pub kind: String,
    pub project_id: String,
    pub version_id: Option<String>,
}

pub struct AddResult {
    pub added: Vec<String>,
    pub deps: Vec<String>,
    pub failures: Vec<PackFailure>,
}

pub async fn card_of(ctx: &Ctx, cf_key: &str, source: &str, kind: &str, pid: &str) -> Result<Card> {
    if source == "modrinth" {
        return modrinth::project(ctx, pid).await;
    }
    let id: u64 = pid.parse().map_err(|_| Error::msg("Invalid project identifier."))?;
    let p = CurseForge::new(cf_key).get_project(ctx, id).await?;
    Ok(Card { source: "curseforge".into(), id: p.id.to_string(), slug: p.slug, name: p.name, summary: p.summary, logo: p.logo, author: p.author, downloads: p.downloads, url: p.url, kind: kind.into() })
}

fn entry_from(card: &Card, ver: &Ver, kind: &str, dep: bool) -> LockEntry {
    let mut e = LockEntry {
        name: card.name.clone(),
        file_name: ver.file_name.clone(),
        folder: providers::kind_folder(kind).into(),
        size: ver.size,
        sha1: ver.sha1.clone(),
        url: ver.url.clone(),
        site: Some(card.url.clone()),
        source: ver.source.clone(),
        icon: if card.logo.is_empty() { None } else { Some(card.logo.clone()) },
        version: ver.name.clone(),
        dep,
        user: true,
        kind: kind.into(),
        ..Default::default()
    };
    if ver.source == "modrinth" {
        e.mr_project = Some(card.id.clone());
        e.mr_version = Some(ver.id.clone());
    } else {
        e.project_id = card.id.parse().unwrap_or(0);
        e.file_id = ver.id.parse().unwrap_or(0);
    }
    e
}

/// A bare file name: names come from the internet, so nothing that could lead out of the folder.
fn plain_name(f: &str) -> bool {
    !f.contains(['/', '\\']) && modpack::safe_rel(f)
}

/// Whether exactly this version is already in the instance (also turned off, added by hand or from the other source).
fn has_version(ctx: &Ctx, id: &str, lock: &[LockEntry], folder: &str, pid: &str, ver: &Ver) -> bool {
    let dir = ctx.paths.game_dir(id).join(folder);
    let on_disk = |f: &str| plain_name(f) && (dir.join(f).is_file() || dir.join(format!("{f}.disabled")).is_file());
    on_disk(&ver.file_name) || lock.iter().any(|e| e.folder == folder && e.pid() == pid && e.vid() == ver.id && on_disk(&e.file_name))
}

/// Adds a project (and its required dependencies) to an instance. Files are downloaded and verified.
pub async fn add(ctx: &Ctx, store: &Store, id: &str, req: &AddReq) -> Result<AddResult> {
    let inst: Instance = store.get_instance(id)?;
    let kind = providers::valid_kind(&req.kind);
    if kind == "modpack" {
        return Err(Error::msg("Modpacks are installed as new instances, not added to an existing one."));
    }
    let loader = inst.loader.as_ref().map(|l| l.kind.clone());
    if kind == "mod" && loader.is_none() {
        return Err(Error::msg("This instance is vanilla (no loader), so mods will not work. Create an instance with Fabric/Quilt/Forge/NeoForge, or add only shaders and resources here."));
    }
    let cf_key = store.load_config().curseforge_api_key;
    let mc = inst.mc_version.clone();
    let loader_ref = loader.as_deref();
    let mut lock = modpack::load_lock(ctx, id).unwrap_or_default();
    ctx.report(0.02, "Looking for a compatible version…");

    let mut new_entries: Vec<LockEntry> = vec![];
    let mut dep_names: Vec<String> = vec![];
    // file names of all versions of the chosen project: the same mod can be here from the other source or added by hand
    let mut same: HashSet<String> = HashSet::new();
    let mut queue: Vec<(String, bool, u32)> = vec![(req.project_id.clone(), false, 0)];
    let mut seen: HashSet<String> = HashSet::new();
    let have: HashSet<String> = lock.iter().map(|e| e.pid()).filter(|p| !p.is_empty()).collect();
    while let Some((pid, is_dep, depth)) = queue.pop() {
        if !seen.insert(pid.clone()) {
            continue;
        }
        if is_dep && have.contains(&pid) {
            continue;
        }
        ctx.check()?;
        let card = card_of(ctx, &cf_key, &req.source, kind, &pid).await?;
        let list = providers::versions(ctx, &cf_key, &req.source, kind, &pid, Some(&mc), loader_ref).await?;
        let ver = match (&req.version_id, is_dep) {
            (Some(v), false) => list.iter().find(|x| &x.id == v).cloned(),
            _ => providers::pick_best(&list).cloned(),
        };
        let Some(ver) = ver else {
            let what = format!("“{}” has no version for Minecraft {mc}{}", card.name, loader.as_ref().map(|l| format!(" and loader {l}")).unwrap_or_default());
            if is_dep {
                lwarn!("Dependency skipped: {what}.");
                continue;
            }
            return Err(Error::msg(format!("{what}.")));
        };
        if !is_dep && req.version_id.is_some() {
            if has_version(ctx, id, &lock, providers::kind_folder(kind), &pid, &ver) {
                return Err(Error::msg(format!("“{}” is already installed in this version.", card.name)));
            }
            same = list.iter().map(|v| v.file_name.clone()).filter(|f| *f != ver.file_name && plain_name(f)).collect();
        }
        if kind == "mod" && depth < 3 {
            for d in &ver.deps {
                queue.push((d.clone(), true, depth + 1));
            }
        }
        if is_dep {
            dep_names.push(card.name.clone());
        }
        new_entries.push(entry_from(&card, &ver, kind, is_dep));
    }
    // update = replace the old file of the same project
    let game_dir = ctx.paths.game_dir(id);
    for ne in &new_entries {
        let pid = ne.pid();
        let old: Vec<LockEntry> = lock.iter().filter(|e| e.pid() == pid && !pid.is_empty() && e.folder == ne.folder).cloned().collect();
        for o in old {
            // a disabled file has another name on disk, so it would stay next to the new one
            if o.disk_name() != ne.file_name {
                let _ = std::fs::remove_file(game_dir.join(&o.folder).join(o.disk_name()));
            }
        }
        lock.retain(|e| !(e.pid() == pid && !pid.is_empty() && e.folder == ne.folder) && !(e.folder == ne.folder && e.file_name == ne.file_name));
        if !ne.dep {
            for f in &same {
                for disk in [f.clone(), format!("{f}.disabled")] {
                    let _ = std::fs::remove_file(game_dir.join(&ne.folder).join(disk));
                }
            }
            lock.retain(|e| !(e.folder == ne.folder && same.contains(&e.file_name)));
        }
    }
    let v = modpack::verifier(ctx);
    let (_, failures) = modpack::sync_pack(&ctx.sub(0.1, 0.98), &v, &new_entries, &game_dir, Mode::Fast).await?;
    v.save();
    let failed: HashSet<String> = failures.iter().map(|f| f.name.clone()).collect();
    let ok: Vec<LockEntry> = new_entries.iter().filter(|e| !failed.contains(&e.name)).cloned().collect();
    let added: Vec<String> = ok.iter().filter(|e| !e.dep).map(|e| e.name.clone()).collect();
    lock.extend(ok);
    modpack::save_lock(ctx, id, &lock)?;
    linfo!("Added to “{}”: {} (dependencies: {}), errors: {}.", inst.name, added.join(", "), dep_names.len(), failures.len());
    ctx.report(1.0, "Done!");
    Ok(AddResult { added, deps: dep_names, failures })
}

// ───────────────────────── bulk actions ─────────────────────────

#[derive(Serialize, Debug, Default)]
pub struct BulkResult {
    pub done: usize,
    pub failed: Vec<String>,
}

/// Enables / disables / removes many files at once. A single failure does not stop the rest.
pub fn bulk(ctx: &Ctx, id: &str, action: &str, items: &[(String, String)]) -> Result<BulkResult> {
    if !matches!(action, "enable" | "disable" | "remove") {
        return Err(Error::msg("Unknown action."));
    }
    let mut r = BulkResult::default();
    for (folder, file) in items.iter().take(2000) {
        let res = match action {
            "enable" => toggle(ctx, id, folder, file, true),
            "disable" => toggle(ctx, id, folder, file, false),
            _ => remove(ctx, id, folder, file),
        };
        match res {
            Ok(()) => r.done += 1,
            Err(e) => r.failed.push(format!("{file}: {}", e.detail())),
        }
    }
    Ok(r)
}
