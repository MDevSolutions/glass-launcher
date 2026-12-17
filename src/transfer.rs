//! Eksport i import instancji: własny ZIP (Glass), `.mrpack` (Modrinth), paczka CurseForge `.zip`, instancje Prism/MultiMC.
//! Wszystko dzieje się lokalnie; wyeksportowane pliki trafiają do `data/exports/`, a do importu służy `data/import/`.
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest as _, Sha512};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

use crate::ctx::Ctx;
use crate::curseforge::CurseForge;
use crate::error::{Error, Result};
use crate::files::Mode;
use crate::modpack::{self, LockEntry};
use crate::snapshot::{DIRS, FILES};
use crate::store::{Instance, LoaderRef, Store};
use crate::{linfo, loaders, lwarn, modrinth};

pub fn export_dir(ctx: &Ctx) -> PathBuf {
    ctx.paths.data.join("exports")
}
pub fn import_dir(ctx: &Ctx) -> PathBuf {
    ctx.paths.data.join("import")
}

fn file_safe(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect();
    let t = t.trim().trim_matches('.').to_string();
    if t.is_empty() { "instancja".into() } else { t.chars().take(60).collect() }
}

fn walk(base: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let p = e.path();
        if ft.is_dir() {
            walk(base, &p, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push((p.clone(), rel.to_string_lossy().replace('\\', "/")));
        }
    }
}

fn add_file(zw: &mut zip::ZipWriter<std::io::BufWriter<fs::File>>, name: &str, src: &Path, buf: &mut Vec<u8>) -> Result<()> {
    let lower = name.to_lowercase();
    let m = if lower.ends_with(".jar") || lower.ends_with(".zip") || lower.ends_with(".disabled") || lower.ends_with(".png") || lower.ends_with(".ogg") || lower.ends_with(".dat") || lower.ends_with(".mca") { CompressionMethod::Stored } else { CompressionMethod::Deflated };
    let Ok(mut f) = fs::File::open(src) else { return Ok(()) };
    zw.start_file(name, SimpleFileOptions::default().compression_method(m).large_file(true))?;
    loop {
        let n = f.read(buf)?;
        if n == 0 {
            break;
        }
        zw.write_all(&buf[..n])?;
    }
    Ok(())
}

/// Czy plik z blokady można pobrać ponownie (wtedy w lekkim eksporcie nie trzeba go dołączać).
fn redownloadable(e: &LockEntry) -> bool {
    e.source != "file" && (e.url.is_some() || !e.urls.is_empty() || e.file_id > 0)
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub path: String,
    pub size: u64,
    pub files: u32,
}

/// Eksport (blokująco). `format`: "glass" | "mrpack". `light`: bez plików, które da się pobrać z internetu.
pub fn export_blocking(ctx: &Ctx, store: &Store, id: &str, format: &str, light: bool, saves: bool) -> Result<Exported> {
    let inst = store.get_instance(id)?;
    let lock = modpack::load_lock(ctx, id).unwrap_or_default();
    let game = ctx.paths.game_dir(id);
    fs::create_dir_all(export_dir(ctx))?;
    let ext = if format == "mrpack" { "mrpack" } else { "zip" };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M");
    let out = export_dir(ctx).join(format!("{}-{stamp}.{ext}", file_safe(&inst.name)));
    let tmp = out.with_extension(format!("{ext}.part"));
    let mut dirs: Vec<&str> = DIRS.to_vec();
    if saves {
        dirs.push("saves");
    }
    let mut files = vec![];
    for d in &dirs {
        walk(&game, &game.join(d), &mut files);
    }
    for f in FILES {
        if game.join(f).is_file() {
            files.push((game.join(f), (*f).to_string()));
        }
    }
    let lock_by_path: std::collections::HashMap<String, &LockEntry> = lock.iter().map(|e| (format!("{}/{}", e.folder, e.disk_name()), e)).collect();
    let res = (|| -> Result<u32> {
        let mut zw = zip::ZipWriter::new(std::io::BufWriter::new(fs::File::create(&tmp)?));
        let defl = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut buf = vec![0u8; 256 * 1024];
        let mut count = 0u32;
        let total = files.len().max(1);
        if format == "mrpack" {
            let mut index_files = vec![];
            let mut over: Vec<&(PathBuf, String)> = vec![];
            for f in &files {
                ctx.check()?;
                let entry = lock_by_path.get(&f.1);
                let ok_host = |u: &str| ["https://cdn.modrinth.com/", "https://github.com/", "https://raw.githubusercontent.com/", "https://gitlab.com/"].iter().any(|h| u.starts_with(h));
                let url = entry.and_then(|e| e.url.iter().chain(e.urls.iter()).find(|u| ok_host(u)).cloned());
                if let (Some(e), Some(url), false) = (entry, url, entry.map(|e| e.disabled).unwrap_or(true)) {
                    let mut h = Sha512::new();
                    let mut s = fs::File::open(&f.0)?;
                    loop {
                        let n = s.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        h.update(&buf[..n]);
                    }
                    let sha1 = crate::net::sha1_file(&f.0)?;
                    index_files.push(json!({"path": f.1, "hashes": {"sha1": sha1, "sha512": crate::net::hex(h.finalize().as_ref())}, "downloads": [url], "fileSize": fs::metadata(&f.0).map(|m| m.len()).unwrap_or(e.size)}));
                } else {
                    over.push(f);
                }
            }
            let mut deps = serde_json::Map::new();
            deps.insert("minecraft".into(), json!(inst.mc_version));
            if let Some(l) = &inst.loader {
                let k = match l.kind.as_str() {
                    "fabric" => "fabric-loader",
                    "quilt" => "quilt-loader",
                    o => o,
                };
                deps.insert(k.into(), json!(l.version));
            }
            let idx = json!({"formatVersion": 1, "game": "minecraft", "versionId": if inst.pack_version.is_empty() { "1.0.0".to_string() } else { inst.pack_version.clone() }, "name": inst.name, "summary": "Wyeksportowano z Glass Launcher", "dependencies": deps, "files": index_files});
            zw.start_file("modrinth.index.json", defl)?;
            zw.write_all(&serde_json::to_vec_pretty(&idx)?)?;
            for (i, f) in over.iter().enumerate() {
                add_file(&mut zw, &format!("overrides/{}", f.1), &f.0, &mut buf)?;
                count += 1;
                if i % 20 == 0 {
                    ctx.report(i as f64 / total as f64, "Pakowanie…");
                }
            }
            count += idx["files"].as_array().map(|a| a.len() as u32).unwrap_or(0);
        } else {
            zw.start_file("glass-instance.json", defl)?;
            let mut clean = inst.clone();
            clean.java_path.clear();
            clean.env.clear();
            clean.pre_launch.clear();
            clean.post_exit.clear();
            zw.write_all(&serde_json::to_vec_pretty(&clean)?)?;
            if !lock.is_empty() {
                zw.start_file("pack-lock.json", defl)?;
                zw.write_all(&serde_json::to_vec_pretty(&lock)?)?;
            }
            for (i, f) in files.iter().enumerate() {
                ctx.check()?;
                if light && lock_by_path.get(&f.1).map(|e| redownloadable(e)).unwrap_or(false) {
                    continue;
                }
                add_file(&mut zw, &format!("game/{}", f.1), &f.0, &mut buf)?;
                count += 1;
                if i % 20 == 0 {
                    ctx.report(i as f64 / total as f64, "Pakowanie…");
                }
            }
        }
        zw.finish()?.flush()?;
        Ok(count)
    })();
    match res {
        Ok(n) => {
            fs::rename(&tmp, &out)?;
            let size = fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            linfo!("Wyeksportowano „{}” → {} ({} B, {} plików)", inst.name, out.display(), size, n);
            Ok(Exported { path: out.to_string_lossy().into(), size, files: n })
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

// ───────────────────────── import ─────────────────────────

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub path: String,
    pub kind: String,
    pub label: String,
    pub name: String,
}

fn kind_of(p: &Path) -> Option<(&'static str, String)> {
    if p.is_dir() {
        let cfg = p.join("instance.cfg");
        if p.join("mmc-pack.json").is_file() || cfg.is_file() {
            let name = fs::read_to_string(&cfg).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("name=").map(|n| n.trim().to_string()))).filter(|n| !n.is_empty()).unwrap_or_else(|| p.file_name().map(|n| n.to_string_lossy().into()).unwrap_or_default());
            return Some(("prism", name));
        }
        return None;
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext != "zip" && ext != "mrpack" {
        return None;
    }
    let stem = p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if let Ok(Some(b)) = crate::zipx::read_entry(p, "glass-instance.json") {
        let n = serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["name"].as_str().map(String::from)).unwrap_or(stem);
        return Some(("glass", n));
    }
    if let Ok(Some(b)) = crate::zipx::read_entry(p, "modrinth.index.json") {
        let n = serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["name"].as_str().map(String::from)).unwrap_or(stem);
        return Some(("mrpack", n));
    }
    if let Ok(Some(b)) = crate::zipx::read_entry(p, "manifest.json") {
        let n = serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["name"].as_str().map(String::from)).unwrap_or(stem);
        return Some(("curseforge", n));
    }
    None
}

fn label(kind: &str) -> &'static str {
    match kind {
        "glass" => "Eksport Glass",
        "mrpack" => "Paczka Modrinth (.mrpack)",
        "curseforge" => "Paczka CurseForge (.zip)",
        _ => "Instancja Prism / MultiMC",
    }
}

pub fn scan(ctx: &Ctx) -> Vec<Candidate> {
    let mut out = vec![];
    let mut dirs = vec![import_dir(ctx)];
    if let Ok(ad) = std::env::var("APPDATA") {
        for n in ["PrismLauncher", "MultiMC", "PolyMC"] {
            dirs.push(PathBuf::from(&ad).join(n).join("instances"));
        }
    }
    let _ = fs::create_dir_all(import_dir(ctx));
    for d in dirs {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            if let Some((k, name)) = kind_of(&e.path()) {
                out.push(Candidate { path: e.path().to_string_lossy().into(), kind: k.into(), label: label(k).into(), name });
            }
        }
    }
    out
}

pub async fn import(ctx: &Ctx, store: &Store, path: &str) -> Result<Instance> {
    let p = PathBuf::from(path);
    if !p.exists() {
        return Err(Error::msg(format!("Nie znaleziono: {path}")));
    }
    let (kind, name) = kind_of(&p).ok_or_else(|| Error::msg("To nie wygląda na instancję ani paczkę, którą umiem zaimportować (obsługuję: eksport Glass, .mrpack, paczkę CurseForge .zip i instancję Prism/MultiMC)."))?;
    linfo!("Import: {kind} „{name}” z {}", p.display());
    match kind {
        "glass" => import_glass(ctx, store, &p).await,
        "prism" => import_prism(ctx, store, &p, &name).await,
        "mrpack" => import_pack_zip(ctx, store, &p, &name, true).await,
        _ => import_pack_zip(ctx, store, &p, &name, false).await,
    }
}

async fn extract(ctx: &Ctx, zip: &Path, dir: &Path) -> Result<()> {
    modpack::extract_archive(&ctx.sub(0.0, 0.2), zip, dir).await
}

fn rd_json(p: &Path) -> Result<Value> {
    Ok(serde_json::from_str(fs::read_to_string(p)?.trim_start_matches('\u{feff}'))?)
}

async fn import_glass(ctx: &Ctx, store: &Store, p: &Path) -> Result<Instance> {
    let tmp = ctx.paths.tmp.join("import-glass");
    let _ = fs::remove_dir_all(&tmp);
    extract(ctx, p, &tmp).await?;
    let res = async {
        let mut inst: Instance = serde_json::from_value(rd_json(&tmp.join("glass-instance.json"))?)?;
        let id = store.unique_instance_id(&inst.name, chrono::Utc::now().timestamp() as u64);
        let game = ctx.paths.game_dir(&id);
        fs::create_dir_all(&game)?;
        let v = modpack::verifier(ctx);
        let loader = inst.loader.as_ref().map(|l| (l.kind.clone(), l.version.clone()));
        let rt = modpack::prepare_runtime(&ctx.sub(0.2, 0.6), &v, &inst.mc_version, &loader).await?;
        let (src, dst, c) = (tmp.join("game"), game.clone(), ctx.cancel.clone());
        if src.exists() {
            tokio::task::spawn_blocking(move || modpack::copy_dir(&src, &dst, &c)).await??;
        }
        inst.id = id.clone();
        // plik pochodzi z zewnątrz: nigdy nie przejmujemy komend, własnej Javy ani zmiennych środowiskowych
        inst.java_path.clear();
        inst.env.clear();
        inst.pre_launch.clear();
        inst.post_exit.clear();
        inst.version_id = rt.version_id;
        inst.java_major = rt.java_major;
        inst.created = chrono::Utc::now().timestamp_millis();
        inst.last_played = 0;
        let mut failures = 0;
        if tmp.join("pack-lock.json").is_file() {
            let lock: Vec<LockEntry> = serde_json::from_value(rd_json(&tmp.join("pack-lock.json"))?)?;
            modpack::save_lock(ctx, &id, &lock)?;
            let (_, f) = modpack::sync_pack(&ctx.sub(0.6, 0.98), &v, &lock, &game, Mode::Fast).await?;
            v.save();
            failures = f.len();
            for x in &f {
                lwarn!("✗ {} – {}", x.name, x.reason);
            }
        }
        inst.warnings = failures as u32;
        store.save_instance(&inst)?;
        Ok(inst)
    }
    .await;
    let _ = fs::remove_dir_all(&tmp);
    if res.is_err() {
        // posprzątaj niedokończoną instancję
        if let Ok(rd) = fs::read_dir(&ctx.paths.instances) {
            for e in rd.flatten() {
                if !e.path().join("instance.json").exists() {
                    let _ = fs::remove_dir_all(e.path());
                }
            }
        }
    }
    res
}

async fn import_pack_zip(ctx: &Ctx, store: &Store, p: &Path, name: &str, mr: bool) -> Result<Instance> {
    let tmp = ctx.paths.tmp.join("import-pack");
    let _ = fs::remove_dir_all(&tmp);
    extract(ctx, p, &tmp).await?;
    let res = async {
        let id = store.unique_instance_id(name, chrono::Utc::now().timestamp() as u64);
        let game = ctx.paths.game_dir(&id);
        fs::create_dir_all(&game)?;
        let v = modpack::verifier(ctx);
        let (mc, loader, mut lock, mut failures, overrides): (String, Option<(String, String)>, Vec<LockEntry>, Vec<modpack::PackFailure>, Vec<&str>) = if mr {
            let plan = modrinth::parse_index(&rd_json(&tmp.join("modrinth.index.json"))?)?;
            let mut lock = vec![];
            for f in &plan.files {
                if !modpack::safe_rel(&f.path) {
                    return Err(Error::msg(format!("Paczka zawiera niebezpieczną ścieżkę pliku: {}", f.path)));
                }
                let norm = f.path.replace('\\', "/");
                let (folder, file_name) = norm.rsplit_once('/').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((String::new(), norm.clone()));
                lock.push(LockEntry { name: file_name.trim_end_matches(".jar").to_string(), kind: modpack::kind_for_folder(folder.split('/').next().unwrap_or("")).into(), file_name, folder, size: f.size, sha1: f.sha1.clone(), urls: f.urls.clone(), source: "modrinth".into(), ..Default::default() });
            }
            crate::mods::enrich_modrinth(&ctx.sub(0.2, 0.25), &mut lock).await;
            (plan.mc, plan.loader, lock, vec![], vec!["overrides", "client-overrides"])
        } else {
            let m = rd_json(&tmp.join("manifest.json"))?;
            let mc = m["minecraft"]["version"].as_str().ok_or_else(|| Error::msg("Manifest nie zawiera wersji Minecrafta."))?.to_string();
            let arr = m["minecraft"]["modLoaders"].as_array().cloned().unwrap_or_default();
            let entry = arr.iter().find(|l| l["primary"].as_bool().unwrap_or(false)).or(arr.first());
            let loader = match entry.and_then(|l| l["id"].as_str()) {
                Some(i) => Some(loaders::parse_loader_id(i)?),
                None => None,
            };
            let pairs: Vec<(u64, u64)> = m["files"].as_array().map(|a| a.iter().filter_map(|f| Some((f["projectID"].as_u64()?, f["fileID"].as_u64()?))).collect()).unwrap_or_default();
            let key = store.load_config().curseforge_api_key;
            let (lock, failures) = modpack::resolve_pack(&ctx.sub(0.2, 0.3), &CurseForge::new(&key), &pairs).await?;
            let ov = m["overrides"].as_str().unwrap_or("overrides").to_string();
            let ov: &str = if ov == "overrides" { "overrides" } else { "overrides" };
            (mc, loader, lock, failures, vec![ov])
        };
        let rt = modpack::prepare_runtime(&ctx.sub(0.3, 0.65), &v, &mc, &loader).await?;
        modpack::save_lock(ctx, &id, &lock)?;
        let (_, f2) = modpack::sync_pack(&ctx.sub(0.65, 0.95), &v, &lock, &game, Mode::Fast).await?;
        v.save();
        failures.extend(f2);
        modpack::copy_overrides(ctx, &tmp, &overrides, &game).await?;
        lock.clear();
        let inst = Instance { id: id.clone(), name: name.to_string(), pack_name: name.to_string(), mc_version: mc, loader: loader.map(|(kind, version)| LoaderRef { kind, version }), version_id: rt.version_id, java_major: rt.java_major, created: chrono::Utc::now().timestamp_millis(), warnings: failures.len() as u32, origin: "custom".into(), ..Default::default() };
        store.save_instance(&inst)?;
        Ok(inst)
    }
    .await;
    let _ = fs::remove_dir_all(&tmp);
    res
}

async fn import_prism(ctx: &Ctx, store: &Store, p: &Path, name: &str) -> Result<Instance> {
    let pack = rd_json(&p.join("mmc-pack.json")).map_err(|_| Error::msg("Brak pliku mmc-pack.json – nie wiem, jaka to wersja Minecrafta."))?;
    let mut mc = String::new();
    let mut loader: Option<(String, String)> = None;
    for c in pack["components"].as_array().cloned().unwrap_or_default() {
        let (uid, ver) = (c["uid"].as_str().unwrap_or(""), c["version"].as_str().unwrap_or("").to_string());
        match uid {
            "net.minecraft" => mc = ver,
            "net.fabricmc.fabric-loader" => loader = Some(("fabric".into(), ver)),
            "org.quiltmc.quilt-loader" => loader = Some(("quilt".into(), ver)),
            "net.minecraftforge" => loader = Some(("forge".into(), ver)),
            "net.neoforged" => loader = Some(("neoforge".into(), ver)),
            _ => {}
        }
    }
    if mc.is_empty() {
        return Err(Error::msg("Nie udało się odczytać wersji Minecrafta z tej instancji."));
    }
    let src = ["minecraft", ".minecraft"].iter().map(|d| p.join(d)).find(|d| d.is_dir()).ok_or_else(|| Error::msg("Nie znaleziono folderu gry (minecraft) w tej instancji."))?;
    let id = store.unique_instance_id(name, chrono::Utc::now().timestamp() as u64);
    let game = ctx.paths.game_dir(&id);
    let res = async {
        fs::create_dir_all(&game)?;
        let v = modpack::verifier(ctx);
        let rt = modpack::prepare_runtime(&ctx.sub(0.0, 0.55), &v, &mc, &loader).await?;
        ctx.report(0.55, "Kopiowanie plików…");
        let mut names: Vec<&str> = DIRS.to_vec();
        names.push("saves");
        for d in names.iter().chain(FILES.iter()) {
            let s = src.join(d);
            if s.is_dir() {
                let (s2, d2, c) = (s.clone(), game.join(d), ctx.cancel.clone());
                tokio::task::spawn_blocking(move || modpack::copy_dir(&s2, &d2, &c)).await??;
            } else if s.is_file() {
                fs::copy(&s, game.join(d))?;
            }
        }
        // rozpoznaj mody po sumach SHA1 (nazwy, ikony, możliwość aktualizacji)
        ctx.report(0.85, "Rozpoznawanie modów…");
        let mut lock: Vec<LockEntry> = vec![];
        for folder in crate::mods::FOLDERS {
            let dir = game.join(folder);
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                let (base, disabled) = match n.strip_suffix(".disabled") {
                    Some(b) => (b.to_string(), true),
                    None => (n.clone(), false),
                };
                if !(base.ends_with(".jar") || base.ends_with(".zip")) || !e.path().is_file() {
                    continue;
                }
                let path = e.path();
                let sha = tokio::task::spawn_blocking(move || crate::net::sha1_file(&path)).await?.ok();
                lock.push(LockEntry { name: base.trim_end_matches(".jar").trim_end_matches(".zip").to_string(), size: e.metadata().map(|m| m.len()).unwrap_or(0), file_name: base, folder: (*folder).to_string(), sha1: sha, source: "file".into(), disabled, kind: modpack::kind_for_folder(folder).into(), user: true, ..Default::default() });
            }
        }
        crate::mods::enrich_modrinth(&ctx.sub(0.85, 0.97), &mut lock).await;
        for e in lock.iter_mut() {
            if e.mr_project.is_some() {
                e.source = "modrinth".into();
            }
        }
        modpack::save_lock(ctx, &id, &lock)?;
        let inst = Instance { id: id.clone(), name: name.to_string(), pack_name: name.to_string(), mc_version: mc.clone(), loader: loader.clone().map(|(kind, version)| LoaderRef { kind, version }), version_id: rt.version_id, java_major: rt.java_major, created: chrono::Utc::now().timestamp_millis(), origin: "custom".into(), ..Default::default() };
        store.save_instance(&inst)?;
        Ok::<_, Error>(inst)
    }
    .await;
    if res.is_err() {
        let _ = fs::remove_dir_all(ctx.paths.instance_dir(&id));
    }
    res
}
