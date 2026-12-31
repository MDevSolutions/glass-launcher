//! Installing a CurseForge/Modrinth pack as an instance and syncing mods with the `pack-lock.json` file.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ctx::Ctx;
use crate::curseforge::{cdn_urls, CurseForge};
use crate::error::{Error, Result};
use crate::files::{sync_files, FileSpec, Mode, SyncStats, Verifier};
use crate::store::{CfRef, Instance, LoaderRef, MrRef, Store};
use crate::{java, linfo, loaders, lwarn, mojang};

fn folder_for_class(c: u64) -> &'static str {
    match c {
        12 => "resourcepacks",
        6552 => "shaderpacks",
        6945 => "datapacks",
        _ => "mods",
    }
}

/// One pack file with the exact data needed for verification (stored in `pack-lock.json`).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LockEntry {
    pub project_id: u64,
    pub file_id: u64,
    pub name: String,
    pub file_name: String,
    pub folder: String,
    pub size: u64,
    pub sha1: Option<String>,
    pub url: Option<String>,
    pub site: Option<String>,
    /// "curseforge" (also empty in old lock files) | "modrinth" | "file" (a file from the pack with no project)
    pub source: String,
    /// Modrinth project id (when known).
    pub mr_project: Option<String>,
    pub mr_version: Option<String>,
    pub icon: Option<String>,
    /// Disabled file: on disk it has the `.disabled` suffix.
    pub disabled: bool,
    /// Additional download URLs (e.g. from `.mrpack`).
    pub urls: Vec<String>,
    /// File version name (for display).
    pub version: String,
    /// Added automatically as a dependency of another mod.
    pub dep: bool,
    /// "mod" | "shader" | "resourcepack" | "datapack" | "other"
    pub kind: String,
    /// Added manually by the player (a pack update does not remove it).
    pub user: bool,
}

impl LockEntry {
    /// Universal project identifier (for comparing across sources).
    pub fn pid(&self) -> String {
        match (&self.mr_project, self.project_id) {
            (Some(m), _) => m.clone(),
            (None, p) if p > 0 => p.to_string(),
            _ => String::new(),
        }
    }
    /// Version id in the same source as `pid` ("" = not known).
    pub fn vid(&self) -> String {
        match (&self.mr_project, &self.mr_version, self.file_id) {
            (Some(_), v, _) => v.clone().unwrap_or_default(),
            (None, _, f) if f > 0 => f.to_string(),
            _ => String::new(),
        }
    }
    pub fn disk_name(&self) -> String {
        if self.disabled {
            format!("{}.disabled", self.file_name)
        } else {
            self.file_name.clone()
        }
    }
}

pub fn kind_for_folder(f: &str) -> &'static str {
    match f {
        "mods" => "mod",
        "shaderpacks" => "shader",
        "resourcepacks" => "resourcepack",
        "datapacks" => "datapack",
        _ => "other",
    }
}

/// Safe relative path (no `..`, no absolute paths).
pub fn safe_rel(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.starts_with('\\') && !p.contains(':') && !p.split(['/', '\\']).any(|c| c == "..")
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PackFailure {
    pub name: String,
    pub reason: String,
    pub url: Option<String>,
    /// What to look for when the player downloads the file by hand (empty when the source no longer says).
    pub file_name: String,
    pub folder: String,
    pub size: u64,
    pub sha1: Option<String>,
}

/// The page where a file can be downloaded by hand.
pub fn file_page(e: &LockEntry) -> Option<String> {
    e.site.as_ref().map(|s| if (e.source == "curseforge" || e.source.is_empty()) && e.file_id > 0 { format!("{s}/files/{}", e.file_id) } else { s.clone() })
}

pub fn verifier(ctx: &Ctx) -> Arc<Verifier> {
    Verifier::load(ctx.paths.cache.join("verified.json"), ctx.paths.data.clone())
}

fn chunks(v: &[u64], n: usize) -> Vec<Vec<u64>> {
    v.chunks(n).map(|c| c.to_vec()).collect()
}

/// Turns the (project, file) list from the manifest into entries with full data from the CurseForge API.
pub async fn resolve_pack(ctx: &Ctx, cf: &CurseForge, pack: &[(u64, u64)]) -> Result<(Vec<LockEntry>, Vec<PackFailure>)> {
    ctx.report(0.0, "Fetching the mod list…");
    let mut info = HashMap::new();
    let file_ids: Vec<u64> = pack.iter().map(|p| p.1).collect();
    for ids in chunks(&file_ids, 300) {
        for f in cf.files_batch(ctx, &ids).await? {
            info.insert(f.id, f);
        }
        ctx.check()?;
    }
    let proj_ids: Vec<u64> = pack.iter().map(|p| p.0).collect::<HashSet<_>>().into_iter().collect();
    let mut projs: HashMap<u64, Value> = HashMap::new();
    for ids in chunks(&proj_ids, 300) {
        match cf.mods_batch(ctx, &ids).await {
            Ok(list) => {
                for p in list {
                    if let Some(id) = p["id"].as_u64() {
                        projs.insert(id, p);
                    }
                }
            }
            Err(e) if e.is_cancelled() => return Err(e),
            Err(e) => {
                lwarn!("Could not fetch project info: {}", e.detail());
                break;
            }
        }
    }
    let mut lock = vec![];
    let mut failures = vec![];
    for (p, f) in pack {
        let proj = projs.get(p);
        let site = proj.and_then(|j| j["links"]["websiteUrl"].as_str()).map(String::from);
        let pname = proj.and_then(|j| j["name"].as_str()).map(String::from);
        let Some(fi) = info.get(f) else {
            failures.push(PackFailure { name: pname.unwrap_or_else(|| format!("project {p}")), reason: "the file was removed from CurseForge".into(), url: site, ..Default::default() });
            continue;
        };
        lock.push(LockEntry {
            project_id: *p,
            file_id: *f,
            name: pname.unwrap_or_else(|| fi.file_name.clone()),
            file_name: fi.file_name.clone(),
            folder: folder_for_class(proj.and_then(|j| j["classId"].as_u64()).unwrap_or(6)).to_string(),
            size: fi.size,
            sha1: fi.sha1.clone(),
            url: fi.download_url.clone(),
            source: "curseforge".into(),
            icon: proj.and_then(|j| j["logo"]["thumbnailUrl"].as_str()).map(String::from),
            version: fi.name.clone(),
            kind: kind_for_folder(folder_for_class(proj.and_then(|j| j["classId"].as_u64()).unwrap_or(6))).into(),
            site,
            ..Default::default()
        });
    }
    Ok((lock, failures))
}

fn lock_path(ctx: &Ctx, id: &str) -> PathBuf {
    ctx.paths.instance_dir(id).join("pack-lock.json")
}

pub fn save_lock(ctx: &Ctx, id: &str, lock: &[LockEntry]) -> Result<()> {
    crate::store::write_json_atomic(&lock_path(ctx, id), &lock)
}

pub fn load_lock(ctx: &Ctx, id: &str) -> Option<Vec<LockEntry>> {
    let t = std::fs::read_to_string(lock_path(ctx, id)).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

/// Loads the list from `pack-files.json` (older instances without pack-lock.json).
pub fn load_legacy_pack(ctx: &Ctx, id: &str) -> Option<Vec<(u64, u64)>> {
    let t = std::fs::read_to_string(ctx.paths.instance_dir(id).join("pack-files.json")).ok()?;
    let v: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
    Some(v.as_array()?.iter().filter_map(|e| Some((e["p"].as_u64()?, e["f"].as_u64()?))).collect())
}

pub fn lock_specs(ctx: &Ctx, lock: &[LockEntry], game_dir: &Path) -> Vec<FileSpec> {
    lock.iter()
        .filter(|e| safe_rel(&e.folder) && safe_rel(&e.file_name))
        .map(|e| {
            let mut urls: Vec<String> = e.urls.clone();
            for u in e.url.iter() {
                if !urls.contains(u) {
                    urls.push(u.clone());
                }
            }
            if e.source != "modrinth" && e.source != "file" && e.file_id > 0 {
                for u in cdn_urls(ctx, e.file_id, &e.file_name) {
                    if !urls.contains(&u) {
                        urls.push(u);
                    }
                }
            }
            FileSpec { path: game_dir.join(&e.folder).join(e.disk_name()), urls, sha1: e.sha1.clone(), size: if e.size > 0 { Some(e.size) } else { None } }
        })
        .collect()
}

/// Checks and completes the files from the lock. Returns stats and the list of files that could not be downloaded.
pub async fn sync_pack(ctx: &Ctx, v: &Arc<Verifier>, lock: &[LockEntry], game_dir: &Path, mode: Mode) -> Result<(SyncStats, Vec<PackFailure>)> {
    let specs = lock_specs(ctx, lock, game_dir);
    let by_path: HashMap<PathBuf, &LockEntry> = lock.iter().filter(|e| safe_rel(&e.folder) && safe_rel(&e.file_name)).map(|e| (game_dir.join(&e.folder).join(e.disk_name()), e)).collect();
    let st = sync_files(ctx, v, specs, mode, "mods", false, 8).await?;
    let failures = st
        .failed
        .iter()
        .map(|f| {
            let e = by_path.get(&f.path);
            PackFailure {
                name: e.map(|e| e.name.clone()).unwrap_or_else(|| f.name.clone()),
                reason: f.reason.clone(),
                url: e.and_then(|e| file_page(e)),
                file_name: e.map(|e| e.file_name.clone()).unwrap_or_default(),
                folder: e.map(|e| e.folder.clone()).unwrap_or_default(),
                size: e.map(|e| e.size).unwrap_or(0),
                sha1: e.and_then(|e| e.sha1.clone()),
            }
        })
        .collect();
    Ok((st, failures))
}

pub(crate) fn copy_dir(src: &Path, dst: &Path, cancel: &tokio_util::sync::CancellationToken) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let e = e?;
        let (from, to) = (e.path(), dst.join(e.file_name()));
        if e.file_type()?.is_dir() {
            copy_dir(&from, &to, cancel)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

pub struct InstallResult {
    pub instance: Instance,
    pub failures: Vec<PackFailure>,
}

/// What to install: a pack from CurseForge or Modrinth.
#[derive(Clone, Debug)]
pub struct PackReq {
    pub source: String,
    pub project_id: String,
    pub version_id: String,
    pub name: Option<String>,
}

/// Result of preparing the runtime (Java + Minecraft + loader).
pub struct Runtime {
    pub version_id: String,
    pub java_major: u32,
}

/// Shared step: Java → Minecraft → loader. Uses the whole given progress range.
pub async fn prepare_runtime(ctx: &Ctx, v: &Arc<Verifier>, mc: &str, loader: &Option<(String, String)>) -> Result<Runtime> {
    let vanilla = mojang::get_version_json(ctx, mc).await?;
    let java_major = mojang::java_major_for(&vanilla);
    linfo!("Java {java_major} required.");
    let (java_exe, _) = java::verify_java(&ctx.sub(0.0, 0.2), java_major).await?;
    ctx.check()?;
    mojang::ensure_version(&ctx.sub(0.2, 0.7), v, mc, Mode::Fast).await?;
    ctx.check()?;
    let mut version_id = mc.to_string();
    if let Some((ty, ver)) = loader {
        version_id = loaders::install_loader(&ctx.sub(0.7, 0.95), v, ty, ver, mc, &java_exe, false).await?;
    }
    mojang::ensure_version(&ctx.sub(0.95, 1.0), v, &version_id, Mode::Fast).await?;
    ctx.check()?;
    Ok(Runtime { version_id, java_major })
}

pub async fn install_modpack(ctx: &Ctx, store: &Store, project_id: u64, file_id: u64, name: Option<String>) -> Result<InstallResult> {
    install_pack(ctx, store, PackReq { source: "curseforge".into(), project_id: project_id.to_string(), version_id: file_id.to_string(), name }).await
}

pub async fn install_pack(ctx: &Ctx, store: &Store, req: PackReq) -> Result<InstallResult> {
    let tmp_dir = ctx.paths.tmp.join(format!("pack-{}", chrono::Utc::now().timestamp_millis()));
    let archive = ctx.paths.cache.join(format!("pack-{}-{}.zip", req.source, crate::store::slugify(&req.version_id)));
    // instance name: given by the user or the project title (decided in the source branch)
    let mut created: Option<String> = None;
    let res = if req.source == "github" { crate::repo::install(ctx, store, &req, &tmp_dir, &archive, &mut created).await } else if req.source == "modrinth" { install_modrinth(ctx, store, &req, &tmp_dir, &archive, &mut created).await } else { install_curseforge(ctx, store, &req, &tmp_dir, &archive, &mut created).await };
    if let Err(e) = &res {
        if let Some(id) = &created {
            if !e.is_cancelled() {
                crate::logger::error_err(&format!("Pack installation failed – cleaning up instance {id}"), e);
            } else {
                linfo!("Installation cancelled by the user – cleaning up instance {id}.");
            }
            let _ = tokio::fs::remove_dir_all(ctx.paths.instance_dir(id)).await;
        }
    }
    let _ = tokio::fs::remove_dir_all(&tmp_dir).await;
    let _ = tokio::fs::remove_file(&archive).await;
    res
}

pub(crate) async fn download_archive(ctx: &Ctx, urls: &[String], dest: &Path, size: u64) -> Result<()> {
    linfo!("Downloading the pack file ({size} B)…");
    let p1 = ctx.sub(0.0, 1.0);
    let opts = crate::net::DlOpts { retries: 2, on_progress: Some(Arc::new(move |d, t| p1.report(if t > 0 { d as f64 / t as f64 } else { 0.5 }, "Downloading the pack…"))), ..Default::default() };
    if let Err(e) = ctx.http.download_any(ctx, urls, dest, &opts).await {
        if e.is_cancelled() {
            return Err(e);
        }
        return Err(Error::msg(format!("Could not download the pack file: {}", e.detail())));
    }
    Ok(())
}

pub(crate) async fn extract_archive(ctx: &Ctx, zip: &Path, dir: &Path) -> Result<()> {
    let _ = tokio::fs::remove_dir_all(dir).await;
    let (z, t, c) = (zip.to_path_buf(), dir.to_path_buf(), ctx.cancel.clone());
    tokio::task::spawn_blocking(move || crate::zipx::extract_zip(&z, &t, 0, None, &c, None)).await??;
    Ok(())
}

pub(crate) async fn copy_overrides(ctx: &Ctx, tmp_dir: &Path, names: &[&str], game_dir: &Path) -> Result<()> {
    for n in names {
        let o = tmp_dir.join(n);
        if o.exists() {
            let (g, c) = (game_dir.to_path_buf(), ctx.cancel.clone());
            tokio::task::spawn_blocking(move || copy_dir(&o, &g, &c)).await??;
        }
    }
    Ok(())
}

async fn install_curseforge(ctx: &Ctx, store: &Store, req: &PackReq, tmp_dir: &Path, zip_path: &Path, created: &mut Option<String>) -> Result<InstallResult> {
    let (project_id, file_id): (u64, u64) = (req.project_id.parse().map_err(|_| Error::msg("Invalid pack identifier."))?, req.version_id.parse().map_err(|_| Error::msg("Invalid file identifier."))?);
    let cfg = store.load_config();
    let cf = CurseForge::new(&cfg.curseforge_api_key);
    ctx.report(0.0, "Fetching pack information…");
    let project = cf.get_project(ctx, project_id).await?;
    let file = cf.get_file(ctx, project_id, file_id).await?;
    linfo!("Pack: {} – {} (project {project_id}, file {file_id})", project.name, file.name);
    let name = req.name.clone();
    let inst_id = store.unique_instance_id(name.as_deref().filter(|n| !n.is_empty()).unwrap_or(&project.name), file_id);
    let game_dir = ctx.paths.game_dir(&inst_id);
    *created = Some(inst_id.clone());
    let v = verifier(ctx);

    // 1. pack file
    let mut urls: Vec<String> = file.download_url.iter().cloned().collect();
    for u in cdn_urls(ctx, file.id, &file.file_name) {
        if !urls.contains(&u) {
            urls.push(u);
        }
    }
    download_archive(&ctx.sub(0.01, 0.06), &urls, zip_path, file.size).await?;

    // 2. manifest
    ctx.report(0.07, "Extracting the pack…");
    extract_archive(ctx, zip_path, tmp_dir).await?;
    let mp = tmp_dir.join("manifest.json");
    if !mp.exists() {
        return Err(Error::msg("This file has no manifest.json – it does not look like a CurseForge pack (maybe a server pack?)."));
    }
    let manifest: Value = serde_json::from_str(tokio::fs::read_to_string(&mp).await?.trim_start_matches('\u{feff}')).map_err(|e| Error::msg(format!("Corrupted manifest.json: {e}")))?;
    let mc = manifest["minecraft"]["version"].as_str().ok_or_else(|| Error::msg("The pack manifest has no Minecraft version."))?.to_string();
    let loaders_arr = manifest["minecraft"]["modLoaders"].as_array().cloned().unwrap_or_default();
    let entry = loaders_arr.iter().find(|l| l["primary"].as_bool().unwrap_or(false)).or(loaders_arr.first());
    let loader = match entry.and_then(|l| l["id"].as_str()) {
        Some(id) => Some(loaders::parse_loader_id(id)?),
        None => None,
    };
    let pack: Vec<(u64, u64)> = manifest["files"].as_array().map(|a| a.iter().filter_map(|f| Some((f["projectID"].as_u64()?, f["fileID"].as_u64()?))).collect()).unwrap_or_default();
    linfo!("Minecraft {mc}, loader: {}, mods: {}", loader.as_ref().map(|l| format!("{} {}", l.0, l.1)).unwrap_or_else(|| "none".into()), pack.len());

    tokio::fs::create_dir_all(&game_dir).await?;
    linfo!("Instance: {inst_id}, game folder: {}", game_dir.display());

    // 3. Java + Minecraft + loader
    let rt = prepare_runtime(&ctx.sub(0.08, 0.6), &v, &mc, &loader).await?;

    // 4. mods
    linfo!("Downloading mods…");
    let (lock, mut failures) = resolve_pack(&ctx.sub(0.6, 0.65), &cf, &pack).await?;
    save_lock(ctx, &inst_id, &lock)?;
    let (st, f2) = sync_pack(&ctx.sub(0.65, 0.95), &v, &lock, &game_dir, Mode::Fast).await?;
    linfo!("Mods: {} in the pack, {} downloaded, {} failed.", lock.len(), st.downloaded, f2.len());
    failures.extend(f2);
    for f in &failures {
        lwarn!("✗ {} – {}", f.name, f.reason);
    }
    v.save();

    // 5. overrides
    ctx.report(0.96, "Copying config files…");
    copy_overrides(ctx, tmp_dir, &[manifest["overrides"].as_str().unwrap_or("overrides")], &game_dir).await?;

    let inst = Instance {
        id: inst_id.clone(),
        name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| project.name.clone()),
        pack_name: project.name.clone(),
        pack_version: file.name.clone(),
        logo: if project.logo.is_empty() { None } else { Some(project.logo.clone()) },
        mc_version: mc,
        loader: loader.map(|(k, version)| LoaderRef { kind: k, version }),
        version_id: rt.version_id,
        java_major: rt.java_major,
        created: chrono::Utc::now().timestamp_millis(),
        warnings: failures.len() as u32,
        cf: Some(CfRef { project_id: project.id, file_id: file.id, url: Some(project.url.clone()) }),
        origin: "curseforge".into(),
        ..Default::default()
    };
    store.save_instance(&inst)?;
    let legacy: Vec<Value> = pack.iter().map(|(p, f)| serde_json::json!({"p": p, "f": f})).collect();
    let _ = tokio::fs::write(ctx.paths.instance_dir(&inst_id).join("pack-files.json"), serde_json::to_vec(&legacy)?).await;
    linfo!("Installation finished: {} (failed files: {}).", inst.name, failures.len());
    ctx.report(1.0, "Done!");
    Ok(InstallResult { instance: inst, failures })
}

async fn install_modrinth(ctx: &Ctx, store: &Store, req: &PackReq, tmp_dir: &Path, zip_path: &Path, created: &mut Option<String>) -> Result<InstallResult> {
    ctx.report(0.0, "Fetching pack information…");
    let project = crate::modrinth::project(ctx, &req.project_id).await?;
    let ver = if req.version_id.is_empty() {
        let list = crate::modrinth::versions(ctx, &project.id, None, &[]).await?;
        crate::providers::pick_best(&list).cloned().ok_or_else(|| Error::msg("This pack has no version available to download."))?
    } else {
        crate::modrinth::version(ctx, &req.version_id).await?
    };
    linfo!("Modrinth pack: {} – {} ({})", project.name, ver.name, ver.id);
    let name = req.name.clone();
    let inst_id = store.unique_instance_id(name.as_deref().filter(|n| !n.is_empty()).unwrap_or(&project.name), chrono::Utc::now().timestamp() as u64);
    let game_dir = ctx.paths.game_dir(&inst_id);
    *created = Some(inst_id.clone());
    let v = verifier(ctx);

    let url = ver.url.clone().ok_or_else(|| Error::msg("This pack version has no file to download."))?;
    download_archive(&ctx.sub(0.01, 0.06), &[url], zip_path, ver.size).await?;
    ctx.report(0.07, "Extracting the pack…");
    extract_archive(ctx, zip_path, tmp_dir).await?;
    let ip = tmp_dir.join("modrinth.index.json");
    if !ip.exists() {
        return Err(Error::msg("This file has no modrinth.index.json – it is not a Modrinth pack (.mrpack)."));
    }
    let index: Value = serde_json::from_str(tokio::fs::read_to_string(&ip).await?.trim_start_matches('\u{feff}')).map_err(|e| Error::msg(format!("Corrupted modrinth.index.json: {e}")))?;
    let plan = crate::modrinth::parse_index(&index)?;
    linfo!("Minecraft {}, loader: {}, files: {}", plan.mc, plan.loader.as_ref().map(|l| format!("{} {}", l.0, l.1)).unwrap_or_else(|| "none".into()), plan.files.len());
    tokio::fs::create_dir_all(&game_dir).await?;

    let rt = prepare_runtime(&ctx.sub(0.08, 0.6), &v, &plan.mc, &plan.loader).await?;

    let mut lock: Vec<LockEntry> = vec![];
    for f in &plan.files {
        if !safe_rel(&f.path) {
            return Err(Error::msg(format!("The pack contains an unsafe file path: {}", f.path)));
        }
        let norm = f.path.replace('\\', "/");
        let (folder, file_name) = norm.rsplit_once('/').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((String::new(), norm.clone()));
        let stem = file_name.trim_end_matches(".jar").trim_end_matches(".zip").to_string();
        lock.push(LockEntry {
            name: stem,
            kind: kind_for_folder(folder.split('/').next().unwrap_or("")).into(),
            file_name,
            folder,
            size: f.size,
            sha1: f.sha1.clone(),
            urls: f.urls.clone(),
            source: "modrinth".into(),
            ..Default::default()
        });
    }
    // names, icons and project ids (one query by SHA1 hashes)
    ctx.report(0.6, "Identifying mods…");
    crate::mods::enrich_modrinth(&ctx.sub(0.6, 0.65), &mut lock).await;
    save_lock(ctx, &inst_id, &lock)?;
    let (st, mut failures) = sync_pack(&ctx.sub(0.65, 0.95), &v, &lock, &game_dir, Mode::Fast).await?;
    linfo!("Files: {} in the pack, {} downloaded, {} failed.", lock.len(), st.downloaded, failures.len());
    for f in &failures {
        lwarn!("✗ {} – {}", f.name, f.reason);
    }
    v.save();
    ctx.report(0.96, "Copying config files…");
    copy_overrides(ctx, tmp_dir, &["overrides", "client-overrides"], &game_dir).await?;
    failures.retain(|f| !f.name.is_empty());

    let inst = Instance {
        id: inst_id.clone(),
        name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| project.name.clone()),
        pack_name: project.name.clone(),
        pack_version: ver.name.clone(),
        logo: if project.logo.is_empty() { None } else { Some(project.logo.clone()) },
        mc_version: plan.mc.clone(),
        loader: plan.loader.map(|(k, version)| LoaderRef { kind: k, version }),
        version_id: rt.version_id,
        java_major: rt.java_major,
        created: chrono::Utc::now().timestamp_millis(),
        warnings: failures.len() as u32,
        origin: "modrinth".into(),
        mr: Some(MrRef { project_id: project.id.clone(), version_id: ver.id.clone(), url: Some(project.url.clone()) }),
        ..Default::default()
    };
    store.save_instance(&inst)?;
    linfo!("Installation finished: {} (failed files: {}).", inst.name, failures.len());
    ctx.report(1.0, "Done!");
    Ok(InstallResult { instance: inst, failures })
}

/// Creates an empty instance: chosen Minecraft version and (optionally) a loader.
pub async fn create_instance(ctx: &Ctx, store: &Store, name: &str, mc: &str, loader: Option<(String, String)>, ram: Option<u32>) -> Result<Instance> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::msg("Enter an instance name."));
    }
    if mc.is_empty() {
        return Err(Error::msg("Choose a Minecraft version."));
    }
    let loader = match loader {
        Some((ty, ver)) if !ty.is_empty() && ty != "vanilla" => {
            let ver = if ver.is_empty() || ver == "latest" { crate::meta::default_loader_version(ctx, &ty, mc).await? } else { ver };
            Some((ty, ver))
        }
        _ => None,
    };
    let inst_id = store.unique_instance_id(name, chrono::Utc::now().timestamp() as u64);
    let game_dir = ctx.paths.game_dir(&inst_id);
    let res: Result<Instance> = async {
        tokio::fs::create_dir_all(&game_dir).await?;
        let v = verifier(ctx);
        let rt = prepare_runtime(ctx, &v, mc, &loader).await?;
        v.save();
        let inst = Instance {
            id: inst_id.clone(),
            name: name.chars().take(60).collect(),
            mc_version: mc.to_string(),
            loader: loader.map(|(k, version)| LoaderRef { kind: k, version }),
            version_id: rt.version_id,
            java_major: rt.java_major,
            created: chrono::Utc::now().timestamp_millis(),
            ram,
            origin: "custom".into(),
            ..Default::default()
        };
        save_lock(ctx, &inst_id, &[])?;
        store.save_instance(&inst)?;
        Ok(inst)
    }
    .await;
    if let Err(e) = &res {
        if e.is_cancelled() {
            linfo!("Instance creation cancelled – cleaning up {inst_id}.");
        } else {
            crate::logger::error_err(&format!("Instance creation failed – cleaning up {inst_id}"), e);
        }
        let _ = tokio::fs::remove_dir_all(ctx.paths.instance_dir(&inst_id)).await;
    }
    ctx.report(1.0, "Done!");
    res
}
