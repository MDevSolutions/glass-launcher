//! Instances of other launchers: where they are and which Minecraft and loader they use. Copying is done by `transfer`.
//! Nothing is ever changed in the folders of another launcher.
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

pub type Loader = Option<(String, String)>;

#[derive(Debug, Clone, Default)]
pub struct Foreign {
    pub name: String,
    pub mc: String,
    pub loader: Loader,
    /// The game folder (mods, saves…).
    pub game: PathBuf,
    /// CurseForge project and file ids by file name (then the mods can be updated).
    pub cf: HashMap<String, (u64, u64, String)>,
}

fn rd(p: &Path) -> Option<Value> {
    serde_json::from_str(fs::read_to_string(p).ok()?.trim_start_matches('\u{feff}')).ok()
}

/// Which launcher an instance folder belongs to and what it is called.
pub fn kind_of(p: &Path) -> Option<(&'static str, String)> {
    let dir = || p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let name = |v: Option<Value>| v.and_then(|v| v["name"].as_str().map(String::from)).filter(|n| !n.is_empty()).unwrap_or_else(dir);
    if p.join("minecraftinstance.json").is_file() {
        return Some(("curseforge-app", name(rd(&p.join("minecraftinstance.json")))));
    }
    if p.join("instance.json").is_file() && rd(&p.join("instance.json")).is_some_and(|v| v["game_configuration"].is_object()) {
        return Some(("gdlauncher", name(rd(&p.join("instance.json")))));
    }
    if p.join("config.json").is_file() && rd(&p.join("config.json")).is_some_and(|v| v["loader"]["mcVersion"].is_string()) {
        return Some(("gdlauncher", dir()));
    }
    if p.join("launcher_profiles.json").is_file() || p.join("launcher_profiles_microsoft_store.json").is_file() {
        return Some(("minecraft", "Minecraft".into()));
    }
    let up = p.parent()?;
    if up.file_name().is_some_and(|n| n == "profiles") && up.parent().and_then(|u| u.file_name()).is_some_and(|n| n == "ModrinthApp" || n == "com.modrinth.theseus") {
        return Some(("modrinth-app", dir()));
    }
    None
}

pub fn label(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "curseforge-app" => "CurseForge App",
        "modrinth-app" => "Modrinth App",
        "gdlauncher" => "GDLauncher",
        "minecraft" => "Minecraft Launcher (.minecraft)",
        _ => return None,
    })
}

/// Folders whose subfolders are instances, and single instances. `roaming` = %APPDATA% (or its counterpart), `home` = the
/// user's folder.
pub fn places(roaming: &Path, home: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let many = vec![
        roaming.join("PrismLauncher/instances"),
        roaming.join("MultiMC/instances"),
        roaming.join("PolyMC/instances"),
        roaming.join("ModrinthApp/profiles"),
        roaming.join("com.modrinth.theseus/profiles"),
        roaming.join("gdlauncher_carbon/data/instances"),
        roaming.join("gdlauncher_next/instances"),
        home.join("curseforge/minecraft/Instances"),
        home.join("Documents/curseforge/minecraft/Instances"),
    ];
    let mac = home.join("Library/Application Support/minecraft");
    (many, vec![roaming.join(".minecraft"), home.join(".minecraft"), mac])
}

pub fn user_places() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    let home = env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let roaming = if cfg!(windows) {
        env("APPDATA").unwrap_or_default()
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"))
    };
    if home.as_os_str().is_empty() || roaming.as_os_str().is_empty() {
        return (vec![], vec![]);
    }
    places(&roaming, &home)
}

/// Name of a folder in `versions` (as the official launcher and the installers of loaders write it) → version and loader.
pub fn parse_version_id(id: &str) -> Option<(String, Loader)> {
    let re = |r: &str| Regex::new(r).unwrap();
    if let Some(c) = re(r"^(fabric|quilt)-loader-(.+?)-(\d+\.\d+.*|\d\dw\d\d\w)$").captures(id) {
        return Some((c[3].to_string(), Some((c[1].to_string(), c[2].to_string()))));
    }
    if let Some(c) = re(r"^neoforge-(\d+)\.(\d+)\.(\d+)(.*)$").captures(id) {
        return Some((neoforge_mc(&c[1], &c[2], &c[3]), Some(("neoforge".into(), id[9..].to_string()))));
    }
    if let Some(c) = re(r"(?i)^(\d+\.\d+(?:\.\d+)?)-forge-?(.+)$").captures(id) {
        let (mc, v) = (c[1].to_string(), c[2].to_string());
        let v = v.strip_prefix(&format!("{mc}-")).unwrap_or(&v).to_string();
        let v = v.strip_suffix(&format!("-{mc}")).unwrap_or(&v).to_string();
        return Some((mc, Some(("forge".into(), v))));
    }
    re(r"^\d+\.\d+(\.\d+)?$").is_match(id).then(|| (id.to_string(), None))
}

/// NeoForge 20.4.x is for 1.20.4, 21.0.x for 1.21, 26.1.0.x for 26.1.
fn neoforge_mc(a: &str, b: &str, c: &str) -> String {
    if a.parse::<u32>().unwrap_or(0) >= 25 {
        return if c == "0" { format!("{a}.{b}") } else { format!("{a}.{b}.{c}") };
    }
    if b == "0" { format!("1.{a}") } else { format!("1.{a}.{b}") }
}

/// The version from the last start of the game.
fn from_log(game: &Path) -> Option<(String, Loader)> {
    let mut b = vec![];
    fs::File::open(game.join("logs/latest.log")).ok()?.take(200_000).read_to_end(&mut b).ok()?;
    let t = String::from_utf8_lossy(&b);
    if let Some(c) = Regex::new(r"Loading Minecraft (\S+) with (Fabric|Quilt) Loader (\S+)").unwrap().captures(&t) {
        return Some((c[1].to_string(), Some((c[2].to_lowercase(), c[3].to_string()))));
    }
    let arg = |k: &str| Regex::new(&format!(r"--fml\.{k}, ([^,\]\s]+)")).unwrap().captures(&t).map(|c| c[1].to_string());
    let mc = arg("mcVersion")?;
    if let Some(v) = arg("neoForgeVersion") {
        return Some((mc, Some(("neoforge".into(), v))));
    }
    arg("forgeVersion").map(|v| (mc, Some(("forge".to_string(), v))))
}

/// What the mods themselves say (Modrinth knows them by their checksum).
async fn from_mods(ctx: &Ctx, game: &Path) -> Option<(String, Loader)> {
    let files: Vec<PathBuf> = fs::read_dir(game.join("mods")).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jar")).take(60).collect();
    let hashes: Vec<String> = tokio::task::spawn_blocking(move || files.iter().filter_map(|p| crate::net::sha1_file(p).ok()).collect()).await.ok()?;
    if hashes.is_empty() {
        return None;
    }
    let r: Value = ctx.http.post_json(ctx, &format!("{}/version_files", ctx.ep.modrinth_api), &[], &json!({"hashes": hashes, "algorithm": "sha1"})).await.ok()?;
    let (mut mcs, mut lds): (HashMap<String, usize>, HashMap<String, usize>) = Default::default();
    for v in r.as_object()?.values() {
        for (k, m) in [("game_versions", &mut mcs), ("loaders", &mut lds)] {
            for x in v[k].as_array().into_iter().flatten().filter_map(Value::as_str) {
                *m.entry(x.to_string()).or_default() += 1;
            }
        }
    }
    lds.retain(|k, _| ["fabric", "quilt", "forge", "neoforge"].contains(&k.as_str()));
    // most votes; on a tie the newer version (they are compared by length first: 1.21.1 beats 1.21)
    let mc = mcs.into_iter().max_by_key(|(k, n)| (*n, k.split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>()))?.0;
    let kind = lds.into_iter().max_by_key(|(k, n)| (*n, k != "quilt"))?.0;
    let ver = crate::meta::default_loader_version(ctx, &kind, &mc).await.ok()?;
    Some((mc, Some((kind, ver))))
}

/// Reads everything needed to rebuild an instance.
pub async fn read(ctx: &Ctx, p: &Path, kind: &str, name: &str) -> Result<Foreign> {
    let unknown = || Error::msg("Could not read the Minecraft version from this instance.");
    let mut f = Foreign { name: name.into(), game: p.to_path_buf(), ..Default::default() };
    match kind {
        "curseforge-app" => {
            let v = rd(&p.join("minecraftinstance.json")).ok_or_else(unknown)?;
            let l = &v["baseModLoader"];
            f.mc = v["gameVersion"].as_str().filter(|x| !x.is_empty()).or(l["minecraftVersion"].as_str()).unwrap_or("").to_string();
            if let Some(id) = l["name"].as_str().filter(|x| !x.is_empty()) {
                let (k, ver) = crate::loaders::parse_loader_id(id)?;
                f.loader = Some((k, ver.trim_end_matches(&format!("-{}", f.mc)).to_string()));
            }
            for a in v["installedAddons"].as_array().into_iter().flatten() {
                let file = &a["installedFile"];
                if let (Some(pid), Some(fid)) = (a["addonID"].as_u64(), file["id"].as_u64()) {
                    for k in ["fileName", "FileNameOnDisk", "fileNameOnDisk"] {
                        for n in [file[k].as_str(), a[k].as_str()].into_iter().flatten() {
                            f.cf.insert(n.trim_end_matches(".disabled").to_string(), (pid, fid, a["name"].as_str().unwrap_or("").to_string()));
                        }
                    }
                }
            }
        }
        "gdlauncher" => {
            if let Some(v) = rd(&p.join("instance.json")).filter(|v| v["game_configuration"].is_object()) {
                let v = &v["game_configuration"]["version"];
                f.mc = v["release"].as_str().unwrap_or("").to_string();
                let l = &v["modloaders"][0];
                if let (Some(t), Some(ver)) = (l["type"].as_str(), l["version"].as_str()) {
                    f.loader = Some((t.to_lowercase(), ver.trim_start_matches(&format!("{}-", f.mc)).to_string()));
                }
                f.game = p.join("instance");
            } else {
                let l = rd(&p.join("config.json")).map(|v| v["loader"].clone()).unwrap_or_default();
                f.mc = l["mcVersion"].as_str().unwrap_or("").to_string();
                let t = l["loaderType"].as_str().unwrap_or("").to_lowercase();
                if !t.is_empty() && t != "vanilla" {
                    f.loader = Some((t, l["loaderVersion"].as_str().unwrap_or("").trim_start_matches(&format!("{}-", f.mc)).to_string()));
                }
            }
        }
        "minecraft" => {
            let prof = rd(&p.join("launcher_profiles.json")).or_else(|| rd(&p.join("launcher_profiles_microsoft_store.json"))).unwrap_or_default();
            let mut l: Vec<(&str, &str)> = prof["profiles"].as_object().into_iter().flat_map(|o| o.values()).filter_map(|x| Some((x["lastUsed"].as_str().unwrap_or(""), x["lastVersionId"].as_str()?))).collect();
            l.sort();
            let mut found = l.last().and_then(|x| parse_version_id(x.1));
            if found.is_none() {
                // "latest release" or an unusual profile: the version that was installed last
                let mut d: Vec<(std::time::SystemTime, String)> = fs::read_dir(p.join("versions")).into_iter().flatten().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.file_name().to_string_lossy().to_string()))).collect();
                d.sort();
                found = d.iter().rev().find_map(|x| parse_version_id(&x.1));
            }
            (f.mc, f.loader) = found.ok_or_else(unknown)?;
        }
        _ => {
            // the Modrinth App keeps this in its own database, but the game and the mods know it too
            (f.mc, f.loader) = match from_log(p) {
                Some(x) => x,
                None => from_mods(ctx, p).await.ok_or_else(|| Error::msg("Could not tell which Minecraft version this is. Start the instance once in the Modrinth App and try again."))?,
            };
        }
    }
    if f.mc.is_empty() || !f.game.is_dir() {
        return Err(unknown());
    }
    if let Some((k, v)) = f.loader.clone() {
        if !["fabric", "quilt", "forge", "neoforge"].contains(&k.as_str()) {
            return Err(Error::msg(format!("Unsupported mod loader: {k}")));
        }
        if v.is_empty() {
            f.loader = Some((k.clone(), crate::meta::default_loader_version(ctx, &k, &f.mc).await?));
        }
    }
    Ok(f)
}

/// Worlds in a game folder (shown before importing).
pub fn worlds(p: &Path) -> usize {
    ["saves", "minecraft/saves", ".minecraft/saves", "instance/saves"].iter().filter_map(|d| fs::read_dir(p.join(d)).ok()).flatten().flatten().filter(|e| e.path().join("level.dat").is_file()).count()
}
