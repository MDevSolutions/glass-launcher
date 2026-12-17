//! Instalacja i weryfikacja Minecrafta: manifest wersji, jar klienta, biblioteki, natywne dll, zasoby.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::files::{sync_files, FileSpec, Mode, SyncStats, Verifier};
use crate::{ldebug, linfo};

pub const OS_NAME: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "osx"
} else {
    "linux"
};
pub const OS_ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else if cfg!(target_arch = "x86") {
    "x86"
} else {
    "x86_64"
};

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

// ---------------------------------------------------------------- reguły
fn rule_matches(rule: &Value, features: &Value) -> bool {
    if let Some(os) = rule.get("os") {
        if let Some(n) = s(os, "name") {
            if n != OS_NAME {
                return false;
            }
        }
        if let Some(a) = s(os, "arch") {
            if a != OS_ARCH {
                return false;
            }
        }
        // reguła "version" (regex wersji systemu) dotyczy tylko starych wpisów macOS – ignorujemy ją
    }
    if let Some(f) = rule.get("features").and_then(Value::as_object) {
        for (k, want) in f {
            let have = features.get(k).and_then(Value::as_bool).unwrap_or(false);
            if have != want.as_bool().unwrap_or(false) {
                return false;
            }
        }
    }
    true
}

pub fn rules_allow(rules: Option<&Value>, features: &Value) -> bool {
    let Some(arr) = rules.and_then(Value::as_array) else { return true };
    if arr.is_empty() {
        return true;
    }
    let mut allowed = false;
    for r in arr {
        if rule_matches(r, features) {
            allowed = s(r, "action") == Some("allow");
        }
    }
    allowed
}

// ---------------------------------------------------------------- maven
pub fn maven_path(name: &str) -> String {
    let (coords, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = coords.split(':').collect();
    let (g, a, v) = (p.first().copied().unwrap_or(""), p.get(1).copied().unwrap_or(""), p.get(2).copied().unwrap_or(""));
    let c = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    format!("{}/{a}/{v}/{a}-{v}{c}.{ext}", g.replace('.', "/"))
}

pub fn lib_key(lib: &Value) -> String {
    let name = s(lib, "name").unwrap_or("");
    let (coords, ext) = name.split_once('@').unwrap_or((name, ""));
    let p: Vec<&str> = coords.split(':').collect();
    format!("{}:{}:{}:{}", p.first().unwrap_or(&""), p.get(1).unwrap_or(&""), p.get(3).unwrap_or(&""), ext)
}

// ---------------------------------------------------------------- wersje
static MANIFEST: Mutex<Option<(String, Value)>> = Mutex::new(None);

pub async fn get_manifest(ctx: &Ctx) -> Result<Value> {
    if let Some((u, v)) = MANIFEST.lock().unwrap().as_ref() {
        if *u == ctx.ep.mojang_manifest {
            return Ok(v.clone());
        }
    }
    linfo!("Pobieranie manifestu wersji Minecrafta…");
    let m = ctx.http.get_json(ctx, &ctx.ep.mojang_manifest, &[]).await?;
    linfo!("Manifest wersji: {} wersji.", m["versions"].as_array().map(|a| a.len()).unwrap_or(0));
    *MANIFEST.lock().unwrap() = Some((ctx.ep.mojang_manifest.clone(), m.clone()));
    Ok(m)
}

pub async fn get_version_json(ctx: &Ctx, id: &str) -> Result<Value> {
    let local = ctx.paths.versions.join(id).join(format!("{id}.json"));
    if let Ok(text) = tokio::fs::read_to_string(&local).await {
        if let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
            if v.get("id").is_some() {
                return Ok(v);
            }
        }
        crate::lwarn!("Plik opisu wersji {} jest uszkodzony – pobieram ponownie.", local.display());
    }
    let manifest = get_manifest(ctx).await?;
    let entry = manifest["versions"].as_array().and_then(|a| a.iter().find(|v| s(v, "id") == Some(id))).cloned();
    let Some(entry) = entry else {
        return Err(Error::msg(format!("Nie znaleziono wersji Minecrafta „{id}” w manifeście Mojang.")));
    };
    linfo!("Pobieranie opisu wersji {id}…");
    let url = s(&entry, "url").unwrap_or("").to_string();
    let json = ctx.http.get_json(ctx, &url, &[]).await?;
    if let Some(d) = local.parent() {
        tokio::fs::create_dir_all(d).await?;
    }
    tokio::fs::write(&local, serde_json::to_vec(&json)?).await?;
    Ok(json)
}

pub fn merge_versions(parent: &Value, child: &Value) -> Value {
    let mut out = parent.clone();
    if let (Some(o), Some(c)) = (out.as_object_mut(), child.as_object()) {
        for (k, v) in c {
            o.insert(k.clone(), v.clone());
        }
    }
    let mut seen = HashSet::new();
    let mut libs = Vec::new();
    for l in child["libraries"].as_array().into_iter().flatten().chain(parent["libraries"].as_array().into_iter().flatten()) {
        if seen.insert(lib_key(l)) {
            libs.push(l.clone());
        }
    }
    out["libraries"] = Value::Array(libs);
    if parent.get("arguments").is_some() || child.get("arguments").is_some() {
        let cat = |k: &str| -> Value {
            let mut v: Vec<Value> = parent["arguments"][k].as_array().cloned().unwrap_or_default();
            v.extend(child["arguments"][k].as_array().cloned().unwrap_or_default());
            Value::Array(v)
        };
        out["arguments"] = json!({ "game": cat("game"), "jvm": cat("jvm") });
    }
    let jar = s(child, "jar").map(String::from).or_else(|| s(parent, "_jarId").map(String::from)).or_else(|| s(parent, "id").map(String::from)).unwrap_or_default();
    out["_jarId"] = Value::String(jar);
    out["id"] = child["id"].clone();
    out
}

pub async fn resolve_version(ctx: &Ctx, id: &str) -> Result<Value> {
    let mut chain = vec![get_version_json(ctx, id).await?];
    while let Some(parent) = s(chain.last().unwrap(), "inheritsFrom").map(String::from) {
        if chain.len() > 8 {
            return Err(Error::msg("Zbyt głębokie dziedziczenie wersji."));
        }
        chain.push(get_version_json(ctx, &parent).await?);
    }
    let mut it = chain.into_iter().rev();
    let mut base = it.next().unwrap();
    base["_jarId"] = Value::String(s(&base, "jar").or(s(&base, "id")).unwrap_or("").to_string());
    for child in it {
        base = merge_versions(&base, &child);
    }
    Ok(base)
}

pub fn java_major_for(json: &Value) -> u32 {
    json["javaVersion"]["majorVersion"].as_u64().unwrap_or(8) as u32
}

// ---------------------------------------------------------------- biblioteki
#[derive(Debug, Clone)]
pub struct LibDl {
    pub path: String,
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct NativeDl {
    pub dl: LibDl,
    pub exclude: Vec<String>,
}

pub struct Libs {
    pub cp: Vec<String>,
    pub downloads: Vec<LibDl>,
    pub natives: Vec<NativeDl>,
}

pub fn collect_libraries(ctx: &Ctx, json: &Value) -> Libs {
    let features = json!({});
    let mut out = Libs { cp: vec![], downloads: vec![], natives: vec![] };
    let lib_base = ctx.ep.libraries.clone();
    for lib in json["libraries"].as_array().into_iter().flatten() {
        if !rules_allow(lib.get("rules"), &features) {
            continue;
        }
        let name = s(lib, "name").unwrap_or("");
        let dl = lib.get("downloads");
        // stary format "natives"
        if let Some(cls) = lib["natives"][OS_NAME].as_str() {
            let arch_bits = if cfg!(target_arch = "x86") { "32" } else { "64" };
            let classifier = cls.replace("${arch}", arch_bits);
            let c = dl.and_then(|d| d["classifiers"].get(&classifier));
            let path = c.and_then(|c| s(c, "path")).map(String::from).unwrap_or_else(|| maven_path(&format!("{name}:{classifier}")));
            let url = c.and_then(|c| s(c, "url")).map(String::from).unwrap_or_else(|| format!("{}{}", s(lib, "url").unwrap_or(&lib_base), path));
            let exclude: Vec<String> = lib["extract"]["exclude"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_else(|| vec!["META-INF/".into()]);
            out.natives.push(NativeDl { dl: LibDl { path, url: Some(url), sha1: c.and_then(|c| s(c, "sha1")).map(String::from), size: c.and_then(|c| c["size"].as_u64()) }, exclude });
        }
        if let Some(d) = dl {
            if let Some(a) = d.get("artifact") {
                if let Some(p) = s(a, "path") {
                    out.cp.push(p.to_string());
                    let url = s(a, "url").filter(|u| !u.is_empty()).map(String::from);
                    out.downloads.push(LibDl { path: p.to_string(), url, sha1: s(a, "sha1").map(String::from), size: a["size"].as_u64() });
                }
            }
        } else if lib.get("natives").is_none() {
            let p = maven_path(name);
            out.cp.push(p.clone());
            let url = format!("{}{}", s(lib, "url").unwrap_or(&lib_base), p);
            out.downloads.push(LibDl { path: p, url: Some(url), sha1: None, size: None });
        }
    }
    out
}

fn lib_spec(ctx: &Ctx, l: &LibDl) -> FileSpec {
    FileSpec { path: ctx.paths.libraries.join(l.path.replace('/', std::path::MAIN_SEPARATOR_STR)), urls: l.url.iter().cloned().collect(), sha1: l.sha1.clone(), size: l.size }
}

async fn install_natives(ctx: &Ctx, id: &str, natives: &[NativeDl]) -> Result<PathBuf> {
    let dir = ctx.paths.natives.join(id);
    let marker = dir.join(".ok");
    // odcisk: zmiana któregokolwiek jara z natywnymi bibliotekami wymusza ponowne rozpakowanie
    let mut fp = String::new();
    for n in natives {
        let p = ctx.paths.libraries.join(n.dl.path.replace('/', std::path::MAIN_SEPARATOR_STR));
        let md = tokio::fs::metadata(&p).await.ok();
        fp.push_str(&format!("{}:{}:{};", n.dl.path, md.as_ref().map(|m| m.len()).unwrap_or(0), n.dl.sha1.clone().unwrap_or_default()));
    }
    if let Ok(cur) = tokio::fs::read_to_string(&marker).await {
        if cur == fp {
            return Ok(dir);
        }
    }
    ldebug!("Rozpakowywanie natywnych bibliotek do {}", dir.display());
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::create_dir_all(&dir).await?;
    for n in natives {
        let jar = ctx.paths.libraries.join(n.dl.path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !jar.exists() {
            continue;
        }
        let excl = n.exclude.clone();
        let (d, cancel) = (dir.clone(), ctx.cancel.clone());
        tokio::task::spawn_blocking(move || {
            let f = move |name: &str| !name.ends_with('/') && !excl.iter().any(|e| name.starts_with(e.as_str()));
            crate::zipx::extract_zip(&jar, &d, 0, Some(&f), &cancel, None)
        })
        .await??;
    }
    tokio::fs::write(&marker, fp).await?;
    Ok(dir)
}

// ---------------------------------------------------------------- zasoby
pub struct AssetsInfo {
    pub index_name: String,
    pub virtual_dir: Option<PathBuf>,
    pub map_to_resources: bool,
}

async fn install_assets(ctx: &Ctx, v: &Arc<Verifier>, json: &Value, mode: Mode, stats: &mut SyncStats) -> Result<AssetsInfo> {
    let Some(ai) = json.get("assetIndex") else {
        return Ok(AssetsInfo { index_name: s(json, "assets").unwrap_or("legacy").to_string(), virtual_dir: None, map_to_resources: false });
    };
    let id = s(ai, "id").unwrap_or("legacy").to_string();
    let index_path = ctx.paths.assets.join("indexes").join(format!("{id}.json"));
    let spec = FileSpec { path: index_path.clone(), urls: s(ai, "url").map(String::from).into_iter().collect(), sha1: s(ai, "sha1").map(String::from), size: ai["size"].as_u64() };
    stats.merge(sync_files(&ctx.sub(0.0, 0.02), v, vec![spec], mode, "indeks zasobów", true, 1).await?);
    let index: Value = serde_json::from_str(&tokio::fs::read_to_string(&index_path).await?).map_err(|e| Error::msg(format!("Uszkodzony indeks zasobów {id}: {e}")))?;
    let objects = index["objects"].as_object().cloned().unwrap_or_default();

    let mut seen = HashSet::new();
    let mut specs = Vec::new();
    for (_, o) in objects.iter() {
        let hash = s(o, "hash").unwrap_or("");
        if hash.len() < 2 || !seen.insert(hash.to_string()) {
            continue;
        }
        let h2 = &hash[..2];
        specs.push(FileSpec {
            path: ctx.paths.assets.join("objects").join(h2).join(hash),
            urls: vec![format!("{}{}/{}", ctx.ep.resources, h2, hash)],
            sha1: Some(hash.to_string()),
            size: o["size"].as_u64(),
        });
    }
    stats.merge(sync_files(&ctx.sub(0.02, 1.0), v, specs, mode, "zasoby gry", true, 24).await?);

    let mut virtual_dir = None;
    let virt = index["virtual"].as_bool().unwrap_or(false) || index["map_to_resources"].as_bool().unwrap_or(false);
    if virt {
        let vd = ctx.paths.assets.join("virtual").join(&id);
        for (name, o) in &objects {
            let dest = vd.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
            if dest.exists() {
                continue;
            }
            let hash = s(o, "hash").unwrap_or("");
            if hash.len() < 2 {
                continue;
            }
            if let Some(p) = dest.parent() {
                tokio::fs::create_dir_all(p).await?;
            }
            tokio::fs::copy(ctx.paths.assets.join("objects").join(&hash[..2]).join(hash), &dest).await?;
        }
        virtual_dir = Some(vd);
    }
    Ok(AssetsInfo { index_name: id, virtual_dir, map_to_resources: index["map_to_resources"].as_bool().unwrap_or(false) })
}

// ---------------------------------------------------------------- główna funkcja
pub struct Prepared {
    pub json: Value,
    pub classpath: Vec<PathBuf>,
    pub natives_dir: PathBuf,
    pub assets: AssetsInfo,
    pub log_config: Option<PathBuf>,
    pub log_arg: Option<String>,
    pub jar_path: PathBuf,
    pub stats: SyncStats,
    /// Pliki bez źródła do pobrania (tworzone przez instalator loadera), których brakuje.
    pub generated_missing: Vec<PathBuf>,
}

/// Upewnia się, że wersja (także wersja loadera) jest w pełni zainstalowana i – w trybie `Verify` – poprawna.
pub async fn ensure_version(ctx: &Ctx, v: &Arc<Verifier>, id: &str, mode: Mode) -> Result<Prepared> {
    ctx.report(0.0, "Sprawdzanie wersji Minecrafta…");
    linfo!("{} wersji {id}…", if mode == Mode::Verify { "Weryfikacja" } else { "Sprawdzanie" });
    let json = resolve_version(ctx, id).await?;
    let mut stats = SyncStats::default();

    // 1. jar klienta
    let jar_id = s(&json, "_jarId").unwrap_or(id).to_string();
    let jar_path = ctx.paths.versions.join(&jar_id).join(format!("{jar_id}.jar"));
    let mut client = json["downloads"]["client"].clone();
    if client.is_null() && jar_id != s(&json, "id").unwrap_or("") {
        if let Ok(pj) = get_version_json(ctx, &jar_id).await {
            client = pj["downloads"]["client"].clone();
        }
    }
    if !client.is_null() {
        let spec = FileSpec { path: jar_path.clone(), urls: s(&client, "url").map(String::from).into_iter().collect(), sha1: s(&client, "sha1").map(String::from), size: client["size"].as_u64() };
        stats.merge(sync_files(&ctx.sub(0.0, 0.15), v, vec![spec], mode, "klient Minecrafta", true, 1).await?);
    }
    ctx.check()?;

    // 2. biblioteki i natywne
    let libs = collect_libraries(ctx, &json);
    let mut specs: Vec<FileSpec> = libs.downloads.iter().map(|l| lib_spec(ctx, l)).collect();
    specs.extend(libs.natives.iter().map(|n| lib_spec(ctx, &n.dl)));
    let ls = sync_files(&ctx.sub(0.15, 0.4), v, specs, mode, "biblioteki", true, 12).await?;
    let generated_missing = ls.no_source.clone();
    stats.merge(ls);
    ctx.check()?;
    let natives_dir = install_natives(ctx, id, &libs.natives).await?;

    // 3. zasoby
    let assets = install_assets(&ctx.sub(0.4, 0.95), v, &json, mode, &mut stats).await?;

    // 4. konfiguracja logowania log4j
    let mut log_config = None;
    let mut log_arg = None;
    if let Some(lc) = json["logging"]["client"].as_object() {
        let file = &lc["file"];
        if let (Some(url), Some(fid)) = (s(file, "url"), s(file, "id")) {
            let p = ctx.paths.assets.join("log_configs").join(fid);
            let spec = FileSpec { path: p.clone(), urls: vec![url.to_string()], sha1: s(file, "sha1").map(String::from), size: file["size"].as_u64() };
            stats.merge(sync_files(&ctx.sub(0.95, 1.0), v, vec![spec], mode, "konfiguracja logowania", true, 1).await?);
            log_config = Some(p);
            log_arg = lc.get("argument").and_then(Value::as_str).map(String::from);
        }
    }
    v.save();

    let mut classpath: Vec<PathBuf> = Vec::new();
    let mut seen = HashSet::new();
    for p in &libs.cp {
        if seen.insert(p.clone()) {
            classpath.push(ctx.paths.libraries.join(p.replace('/', std::path::MAIN_SEPARATOR_STR)));
        }
    }
    // Nowoczesny Forge/NeoForge (1.17+) sam składa klienta z bibliotek i wyklucza `${version_name}.jar` przez -DignoreList.
    // Surowy jar vanilla na classpath powoduje wtedy konflikt modułów, więc go pomijamy (jak oficjalny launcher).
    let modular_loader = json["arguments"]["jvm"].as_array().map(|a| a.iter().any(|x| x.as_str().map(|t| t.contains("${version_name}.jar")).unwrap_or(false))).unwrap_or(false);
    if modular_loader {
        ldebug!("Loader używa własnego klienta z bibliotek – pomijam {} na classpath.", jar_path.display());
    } else if jar_path.exists() {
        classpath.push(jar_path.clone());
    }
    linfo!("Wersja {id} gotowa (classpath: {} plików).", classpath.len());
    ctx.report(1.0, "Minecraft gotowy");
    Ok(Prepared { json, classpath, natives_dir, assets, log_config, log_arg, jar_path, stats, generated_missing })
}

pub fn exists(p: &Path) -> bool {
    p.exists()
}
