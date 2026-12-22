//! The player's own server on this computer: made from an instance, started and stopped from the launcher.
//! Everything of one server lives in `data/hosted/<id>/` (the world too, in the folder `world`).
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::net::DlOpts;
use crate::paths::Paths;
use crate::store::{read_json, write_json_atomic, LoaderRef, Store};
use crate::{java, linfo, loaders, lwarn, modpack, mojang, worlds};

const LINES: usize = 400;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Hosted {
    pub id: String,
    pub name: String,
    /// The instance it was made from (used by "Join").
    pub instance: String,
    pub mc: String,
    pub loader: Option<LoaderRef>,
    pub java_major: u32,
    pub ram: u32,
    pub port: u16,
    /// Only players with a bought game are let in.
    pub online_mode: bool,
    /// What is started: a jar, or the argument file of Forge / NeoForge (`@libraries/…`).
    pub run: String,
    /// Extra Java options (safety settings of old versions).
    pub jvm: Vec<String>,
    pub created: i64,
}

pub fn root(p: &Paths) -> PathBuf {
    p.data.join("hosted")
}

pub fn dir(p: &Paths, id: &str) -> Result<PathBuf> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(Error::msg("Server not found."));
    }
    Ok(root(p).join(id))
}

pub fn get(p: &Paths, id: &str) -> Result<Hosted> {
    read_json(&dir(p, id)?.join("hosted.json")).ok_or_else(|| Error::msg("Server not found."))
}

fn save(p: &Paths, h: &Hosted) -> Result<()> {
    write_json_atomic(&dir(p, &h.id)?.join("hosted.json"), h)
}

pub fn list(p: &Paths) -> Vec<Hosted> {
    let mut v: Vec<Hosted> = std::fs::read_dir(root(p)).into_iter().flatten().flatten().filter_map(|e| get(p, &e.file_name().to_string_lossy()).ok()).collect();
    v.sort_by_key(|h| h.created);
    v
}

/// Address of this computer in the home network. No packet is sent: the system only picks the network card.
pub fn lan_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("203.0.113.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}

// ───────────────────────── server.properties ─────────────────────────

/// The format of Java `.properties`: everything outside ASCII as `\uXXXX`.
fn escape(v: &str) -> String {
    let mut o = String::new();
    for u in v.encode_utf16() {
        match u {
            0x5c => o.push_str("\\\\"),
            0x20..=0x7e => o.push(u as u8 as char),
            0..=0x1f => o.push(' '),
            _ => o.push_str(&format!("\\u{u:04X}")),
        }
    }
    o
}

/// Changes the given keys and leaves the rest of the file as it is.
pub fn set_props(f: &Path, set: &[(&str, String)]) -> Result<()> {
    let old = std::fs::read(f).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
    let mut lines: Vec<String> = old.lines().map(String::from).collect();
    for (k, v) in set {
        let line = format!("{k}={}", escape(v));
        match lines.iter_mut().find(|l| l.split('=').next().map(str::trim) == Some(k)) {
            Some(l) => *l = line,
            None => lines.push(line),
        }
    }
    std::fs::write(f, lines.join("\n") + "\n")?;
    Ok(())
}

// ───────────────────────── creating ─────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Req {
    pub name: String,
    pub instance: String,
    /// World copied from the instance (empty = a new one).
    pub world: String,
    pub ram: u32,
    pub port: u16,
    pub online_mode: bool,
    pub gamemode: String,
    pub difficulty: String,
    /// The player accepted Mojang's EULA.
    pub eula: bool,
}

/// (major, minor, patch) of "1.20.4"; versions like "26.1" count as newer than any "1.x".
fn parts(mc: &str) -> (u32, u32, u32) {
    let v: Vec<u32> = mc.split(['.', '-']).map(|x| x.parse().unwrap_or(0)).collect();
    let g = |i: usize| v.get(i).copied().unwrap_or(0);
    (g(0), g(1), g(2))
}

/// Minecraft 1.7–1.18 carries a logging library with a hole that lets a chat message run a program (Log4Shell).
/// These are the settings Mojang published for servers: (Java option, file to download with its checksum).
fn log4shell(mc: &str) -> (Option<&'static str>, Option<(&'static str, &'static str, &'static str)>) {
    match parts(mc) {
        (1, 7..=11, _) => (Some("-Dlog4j.configurationFile=log4j2_17-111.xml"), Some(("log4j2_17-111.xml", "https://launcher.mojang.com/v1/objects/dd2b723346a8dcd48e7f4d245f6bf09e98db9696/log4j2_17-111.xml", "dd2b723346a8dcd48e7f4d245f6bf09e98db9696"))),
        (1, 12..=16, _) => (Some("-Dlog4j.configurationFile=log4j2_112-116.xml"), Some(("log4j2_112-116.xml", "https://launcher.mojang.com/v1/objects/02937d122c86ce73319ef9975b58896fc1b491d1/log4j2_112-116.xml", "02937d122c86ce73319ef9975b58896fc1b491d1"))),
        (1, 17, _) | (1, 18, 0) => (Some("-Dlog4j2.formatMsgNoLookups=true"), None),
        _ => (None, None),
    }
}

/// Mods that only make sense in the player's game; many of them stop a server from starting.
async fn client_only(ctx: &Ctx, files: &[PathBuf]) -> std::collections::HashSet<PathBuf> {
    let fs = files.to_vec();
    let read = tokio::task::spawn_blocking(move || {
        fs.into_iter()
            .map(|p| {
                let entry = |n: &str| crate::zipx::read_entry(&p, n).ok().flatten().map(|b| String::from_utf8_lossy(&b).to_string());
                let fabric = entry("fabric.mod.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_some_and(|v| v["environment"] == "client");
                let forge = ["META-INF/mods.toml", "META-INF/neoforge.mods.toml"].iter().filter_map(|n| entry(n)).any(|t| t.lines().any(|l| l.replace(' ', "").to_lowercase().starts_with("clientsideonly=true")));
                let sha = crate::net::sha1_file(&p).ok();
                (p, fabric || forge, sha)
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    let mut out: std::collections::HashSet<PathBuf> = read.iter().filter(|r| r.1).map(|r| r.0.clone()).collect();
    // Modrinth knows for most mods whether a server can use them
    let hashes: Vec<&String> = read.iter().filter_map(|r| r.2.as_ref()).collect();
    if hashes.is_empty() {
        return out;
    }
    let ask = async {
        let v = ctx.http.post_json(ctx, &format!("{}/version_files", ctx.ep.modrinth_api), &[], &json!({"hashes": hashes, "algorithm": "sha1"})).await?;
        let of: HashMap<String, String> = v.as_object().into_iter().flatten().filter_map(|(h, x)| Some((h.clone(), x["project_id"].as_str()?.to_string()))).collect();
        let mut ids: Vec<&String> = of.values().collect();
        ids.sort();
        ids.dedup();
        let mut off = std::collections::HashSet::new();
        for c in ids.chunks(80) {
            let url = url::Url::parse_with_params(&format!("{}/projects", ctx.ep.modrinth_api), &[("ids", serde_json::to_string(c)?)]).map_err(|e| Error::msg(e.to_string()))?;
            let l = ctx.http.get_json(ctx, url.as_str(), &[]).await?;
            off.extend(l.as_array().into_iter().flatten().filter(|p| p["server_side"] == "unsupported").filter_map(|p| p["id"].as_str().map(String::from)));
        }
        Ok::<_, Error>((of, off))
    };
    match ask.await {
        Ok((of, off)) => out.extend(read.iter().filter(|r| r.2.as_ref().and_then(|h| of.get(h)).is_some_and(|p| off.contains(p))).map(|r| r.0.clone())),
        Err(e) => lwarn!("Could not check which mods work on a server: {}", e.detail()),
    }
    out
}

fn find_args_file(d: &Path) -> Option<String> {
    let want = if cfg!(windows) { "win_args.txt" } else { "unix_args.txt" };
    let mut stack = vec![d.join("libraries").join("net")];
    while let Some(p) = stack.pop() {
        for e in std::fs::read_dir(&p).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.file_name() == want {
                return e.path().strip_prefix(d).ok().map(|r| format!("@{}", r.to_string_lossy().replace('\\', "/")));
            }
        }
    }
    None
}

pub struct Created {
    pub server: Hosted,
    /// Mods left out, because they are only for the game itself.
    pub skipped: Vec<String>,
}

pub async fn create(ctx: &Ctx, store: &Store, r: &Req) -> Result<Created> {
    if !r.eula {
        return Err(Error::msg("To run a server you have to accept Minecraft's EULA."));
    }
    let inst = store.get_instance(&r.instance)?;
    let name: String = r.name.trim().chars().filter(|c| !c.is_control()).take(50).collect();
    let name = if name.is_empty() { inst.name.clone() } else { name };
    if inst.loader.as_ref().is_some_and(|l| l.kind == "quilt") {
        return Err(Error::msg("Servers for Quilt are not supported yet. Fabric, Forge, NeoForge and a server without mods work."));
    }
    let pick = |v: &str, l: &[&str]| if l.contains(&v) { v.to_string() } else { l[0].to_string() };
    let (gamemode, difficulty) = (pick(&r.gamemode, &["survival", "creative", "adventure"]), pick(&r.difficulty, &["normal", "peaceful", "easy", "hard"]));
    let taken: Vec<String> = list(&ctx.paths).into_iter().map(|h| h.id).collect();
    let base = crate::store::slugify(&name);
    let mut id = base.clone();
    let mut k = 2;
    while taken.contains(&id) || dir(&ctx.paths, &id)?.exists() {
        id = format!("{base}-{k}");
        k += 1;
    }
    let d = dir(&ctx.paths, &id)?;
    let res: Result<Created> = async {
        std::fs::create_dir_all(&d)?;
        ctx.report(0.01, "Preparing the server…");
        let mc = inst.mc_version.clone();
        let vanilla = mojang::get_version_json(ctx, &mc).await?;
        let major = mojang::java_major_for(&vanilla);
        let (jx, _) = java::verify_java(&ctx.sub(0.02, 0.2), major).await?;
        let mut run = "server.jar".to_string();
        let kind = inst.loader.as_ref().map(|l| l.kind.clone()).unwrap_or_default();
        let sv = &vanilla["downloads"]["server"];
        let url = sv["url"].as_str().ok_or_else(|| Error::msg(format!("Minecraft {mc} has no server to download.")))?;
        let dl = |a: f64, b: f64| {
            let c = ctx.sub(a, b);
            DlOpts { retries: 3, on_progress: Some(Arc::new(move |d, t| c.report(if t > 0 { d as f64 / t as f64 } else { 0.5 }, "Downloading the server…"))), ..Default::default() }
        };
        match (kind.as_str(), &inst.loader) {
            ("fabric", Some(l)) => {
                let v = ctx.http.get_json(ctx, &ctx.ep.fabric_installers, &[]).await?;
                let ins = v.as_array().and_then(|a| a.iter().find(|x| x["stable"] == true).or(a.first())).and_then(|x| x["version"].as_str()).ok_or_else(|| Error::msg("Fabric did not say which server to download."))?;
                run = "fabric-server-launch.jar".into();
                let u = format!("{}/{}/{ins}/server/jar", ctx.ep.fabric_loaders.replace("{mc}", &mc), l.version);
                ctx.http.download(ctx, &u, &d.join(&run), &dl(0.2, 0.5)).await?;
            }
            ("forge" | "neoforge", Some(l)) => {
                loaders::install_server(&ctx.sub(0.2, 0.7), &l.kind, &mc, &l.version, &jx, &d).await?;
                run = match find_args_file(&d) {
                    Some(a) => a,
                    // before 1.17: a jar next to the server
                    None => std::fs::read_dir(&d)?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).find(|n| n.starts_with("forge-") && n.ends_with(".jar") && !n.contains("installer")).ok_or_else(|| Error::msg("The installer finished, but the server was not found."))?,
                };
            }
            _ => {
                let o = DlOpts { sha1: sv["sha1"].as_str().map(String::from), size: sv["size"].as_u64(), ..dl(0.2, 0.7) };
                ctx.http.download(ctx, url, &d.join(&run), &o).await?;
            }
        }
        ctx.check()?;
        let (opt, file) = log4shell(&mc);
        if let Some((n, u, sha)) = file {
            ctx.http.download(ctx, u, &d.join(n), &DlOpts { sha1: Some(sha.into()), retries: 3, ..Default::default() }).await?;
        }

        // the same mods and settings as in the instance, without those only for the game
        let game = ctx.paths.game_dir(&inst.id);
        let mut skipped = vec![];
        if !kind.is_empty() {
            ctx.report(0.72, "Choosing mods for the server…");
            let jars: Vec<PathBuf> = std::fs::read_dir(game.join("mods")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jar")).collect();
            let off = client_only(ctx, &jars).await;
            std::fs::create_dir_all(d.join("mods"))?;
            for p in &jars {
                let n = p.file_name().unwrap_or_default();
                if off.contains(p) {
                    skipped.push(n.to_string_lossy().to_string());
                } else {
                    std::fs::copy(p, d.join("mods").join(n))?;
                }
            }
        }
        let (g, d2, c, w) = (game.clone(), d.clone(), ctx.clone(), r.world.clone());
        let world = if w.is_empty() { None } else { Some(worlds::world_dir(ctx, &inst.id, &w)?) };
        let modded = !kind.is_empty();
        tokio::task::spawn_blocking(move || -> Result<()> {
            for x in ["config", "defaultconfigs", "kubejs", "scripts"] {
                if modded && g.join(x).is_dir() {
                    modpack::copy_dir(&g.join(x), &d2.join(x), &c.cancel)?;
                }
            }
            if let Some(w) = world {
                c.report(0.9, "Copying the world…");
                modpack::copy_dir(&w, &d2.join("world"), &c.cancel)?;
                let _ = std::fs::remove_file(d2.join("world").join("session.lock"));
            }
            Ok(())
        })
        .await??;

        let h = Hosted { id: id.clone(), name: name.clone(), instance: inst.id.clone(), mc, loader: inst.loader.clone(), java_major: major, ram: r.ram.clamp(1024, 32768), port: if r.port == 0 { 25565 } else { r.port }, online_mode: r.online_mode, run, jvm: opt.iter().map(|s| s.to_string()).collect(), created: chrono::Utc::now().timestamp_millis() };
        std::fs::write(d.join("eula.txt"), "# Accepted by the player in Glass Launcher (https://aka.ms/MinecraftEULA)\neula=true\n")?;
        set_props(&d.join("server.properties"), &[("gamemode", gamemode), ("difficulty", difficulty), ("level-name", "world".into()), ("max-players", "10".into()), ("motd", name.clone())])?;
        apply(&ctx.paths, &h)?;
        ctx.report(1.0, "Done!");
        linfo!("Server “{}” created ({} {}), mods left out: {}.", h.name, h.mc, kind, skipped.len());
        Ok(Created { server: h, skipped })
    }
    .await;
    if res.is_err() {
        let _ = std::fs::remove_dir_all(&d);
    }
    res
}

/// Writes a server's settings to its files.
fn apply(p: &Paths, h: &Hosted) -> Result<()> {
    let mut set = vec![("server-port", h.port.to_string()), ("online-mode", h.online_mode.to_string())];
    if !h.online_mode {
        // without Microsoft accounts there are no signed chat messages either
        set.push(("enforce-secure-profile", "false".into()));
    }
    set_props(&dir(p, &h.id)?.join("server.properties"), &set)?;
    save(p, h)
}

pub fn update(p: &Paths, id: &str, a: &Value) -> Result<Hosted> {
    let mut h = get(p, id)?;
    if let Some(n) = a["name"].as_str().map(str::trim).filter(|n| !n.is_empty()) {
        h.name = n.chars().take(50).collect();
    }
    if let Some(m) = a["ram"].as_u64() {
        h.ram = m.clamp(1024, 32768) as u32;
    }
    if let Some(x) = a["port"].as_u64() {
        h.port = u16::try_from(x).ok().filter(|x| *x >= 1024).ok_or_else(|| Error::msg("The port must be a number from 1024 to 65535."))?;
    }
    if let Some(o) = a["onlineMode"].as_bool() {
        h.online_mode = o;
    }
    apply(p, &h)?;
    Ok(h)
}

/// Copies the world of a server to its instance as a new world. Returns the folder name.
pub fn world_out(ctx: &Ctx, id: &str, inst: &str) -> Result<String> {
    let h = get(&ctx.paths, id)?;
    let from = dir(&ctx.paths, id)?.join("world");
    if !from.join("level.dat").is_file() {
        return Err(Error::msg("This server has no world yet. Start it once."));
    }
    let base: String = h.name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '_' }).collect();
    let saves = ctx.paths.game_dir(inst).join("saves");
    let mut n = format!("{} (server)", base.trim());
    let mut k = 2;
    while saves.join(&n).exists() {
        n = format!("{} (server {k})", base.trim());
        k += 1;
    }
    let to = saves.join(&n);
    if let Err(e) = modpack::copy_dir(&from, &to, &ctx.cancel) {
        let _ = std::fs::remove_dir_all(&to);
        return Err(e);
    }
    let _ = std::fs::remove_file(to.join("session.lock"));
    Ok(n)
}

// ───────────────────────── running ─────────────────────────

pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

struct Live {
    pid: u32,
    input: tokio::sync::mpsc::UnboundedSender<String>,
    lines: Arc<Mutex<VecDeque<String>>>,
    ready: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
}

/// Running servers.
#[derive(Default, Clone)]
pub struct Hub(Arc<Mutex<HashMap<String, Live>>>);

fn arguments(h: &Hosted) -> Vec<String> {
    let mut a = vec![format!("-Xmx{}M", h.ram), format!("-Xms{}M", (h.ram / 2).min(2048)), "-Dfile.encoding=UTF-8".into()];
    a.extend(h.jvm.clone());
    if h.run.starts_with('@') {
        a.push(h.run.clone());
    } else {
        a.extend(["-jar".to_string(), h.run.clone()]);
    }
    a.push("nogui".into());
    a
}

impl Hub {
    pub fn running(&self, id: &str) -> bool {
        self.0.lock().unwrap().contains_key(id)
    }
    pub fn any(&self) -> bool {
        !self.0.lock().unwrap().is_empty()
    }
    pub fn state(&self, id: &str) -> Value {
        match self.0.lock().unwrap().get(id) {
            Some(l) => json!({"running": true, "ready": l.ready.load(Ordering::Relaxed), "stopping": l.stopping.load(Ordering::Relaxed)}),
            None => json!({"running": false}),
        }
    }
    pub fn lines(&self, id: &str) -> Vec<String> {
        self.0.lock().unwrap().get(id).map(|l| l.lines.lock().unwrap().iter().cloned().collect()).unwrap_or_default()
    }

    /// Starts a server; `exe` = Java.
    pub async fn start(&self, paths: &Paths, h: &Hosted, exe: &Path, emit: Emit) -> Result<()> {
        if self.running(&h.id) {
            return Err(Error::msg("This server is already running."));
        }
        if std::net::TcpListener::bind(("0.0.0.0", h.port)).is_err() {
            return Err(Error::msg(format!("Port {} is taken by another program (maybe another server). Stop it or choose a different port.", h.port)));
        }
        let d = dir(paths, &h.id)?;
        let mut c = tokio::process::Command::new(exe);
        c.args(arguments(h)).current_dir(&d).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        crate::proc::configure(&mut c);
        let mut child = c.spawn().map_err(|e| Error::msg(format!("Cannot start Java ({}): {e}", exe.display())))?;
        let pid = child.id().unwrap_or(0);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let lines: Arc<Mutex<VecDeque<String>>> = Arc::default();
        let (ready, stopping) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        self.0.lock().unwrap().insert(h.id.clone(), Live { pid, input: tx, lines: lines.clone(), ready: ready.clone(), stopping: stopping.clone() });
        linfo!("Server “{}” is starting (port {}).", h.name, h.port);
        emit("hosted", json!({"id": h.id, "running": true}));
        if let Some(mut i) = child.stdin.take() {
            tokio::spawn(async move {
                while let Some(l) = rx.recv().await {
                    if i.write_all(format!("{l}\n").as_bytes()).await.is_err() || i.flush().await.is_err() {
                        break;
                    }
                }
            });
        }
        let mut readers = vec![];
        for s in [child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>)].into_iter().flatten() {
            let (lines, ready, emit, id) = (lines.clone(), ready.clone(), emit.clone(), h.id.clone());
            readers.push(tokio::spawn(async move {
                let mut r = BufReader::new(s);
                let mut b = vec![];
                // read as bytes: one odd character must not end the console
                while matches!(r.read_until(b'\n', &mut b).await, Ok(n) if n > 0) {
                    let l = String::from_utf8_lossy(&b).trim_end().to_string();
                    b.clear();
                    if l.is_empty() {
                        continue;
                    }
                    if l.contains("Done (") && l.contains("For help") && !ready.swap(true, Ordering::Relaxed) {
                        emit("hosted", json!({"id": id, "running": true, "ready": true}));
                    }
                    let mut q = lines.lock().unwrap();
                    q.push_back(l.clone());
                    while q.len() > LINES {
                        q.pop_front();
                    }
                    drop(q);
                    emit("hosted:line", json!({"id": id, "line": l}));
                }
            }));
        }
        let (me, id, name) = (self.clone(), h.id.clone(), h.name.clone());
        tokio::spawn(async move {
            let code = child.wait().await.ok().and_then(|s| s.code());
            for r in readers {
                let _ = tokio::time::timeout(Duration::from_secs(2), r).await;
            }
            me.0.lock().unwrap().remove(&id);
            linfo!("Server “{name}” stopped (code {code:?}).");
            let asked = stopping.load(Ordering::Relaxed);
            emit("hosted", json!({"id": id, "running": false, "code": code, "failed": !asked && code != Some(0)}));
            if !asked && code != Some(0) {
                emit("toast", json!({"kind": "error", "text": format!("The server “{name}” stopped with an error. The reason is in its console.")}));
            }
        });
        Ok(())
    }

    /// A command typed by the player (`say hi`, `op nick`…).
    pub fn command(&self, id: &str, cmd: &str) -> Result<()> {
        let cmd: String = cmd.trim().trim_start_matches('/').chars().filter(|c| !c.is_control()).take(500).collect();
        if cmd.is_empty() {
            return Ok(());
        }
        let m = self.0.lock().unwrap();
        let l = m.get(id).ok_or_else(|| Error::msg("This server is not running."))?;
        if cmd == "stop" {
            l.stopping.store(true, Ordering::Relaxed);
        }
        l.input.send(cmd).map_err(|_| Error::msg("This server is not running."))
    }

    /// Asks a server to save the world and end; after two minutes it is ended by force.
    pub fn stop(&self, id: &str) -> Result<()> {
        self.command(id, "stop")?;
        let pid = self.0.lock().unwrap().get(id).map(|l| l.pid);
        let (me, id) = (self.clone(), id.to_string());
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(120)).await;
            if me.0.lock().unwrap().get(&id).map(|l| l.pid) == pid {
                if let Some(p) = pid {
                    lwarn!("The server {id} does not answer – ending it.");
                    crate::proc::kill_tree(p);
                }
            }
        });
        Ok(())
    }

    /// The launcher is closing: all servers save their worlds and end.
    pub fn stop_all(&self, wait: Duration) {
        let ids: Vec<String> = self.0.lock().unwrap().keys().cloned().collect();
        for id in &ids {
            let _ = self.command(id, "stop");
        }
        let t = Instant::now();
        while self.any() && t.elapsed() < wait {
            std::thread::sleep(Duration::from_millis(50));
        }
        for l in self.0.lock().unwrap().values() {
            crate::proc::kill_tree(l.pid);
        }
    }
}
