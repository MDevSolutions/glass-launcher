//! Application logic: handling of all the UI's IPC channels.
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::ctx::{Ctx, Progress};
use crate::error::{Error, Result};
use crate::launch::GameAccount;
use crate::net::{Endpoints, Http};
use crate::paths::Paths;
use crate::store::{Instance, Store};
use crate::{auth, crash, diagnose, launch, linfo, lwarn, meta, modpack, mods, providers, servers, snapshot, sync, transfer, updates, verify};
use crate::{ldebug, lerror};

pub enum WinCmd {
    Minimize,
    Restore,
}

pub type LoginFn = Arc<dyn Fn(String) -> tokio::sync::oneshot::Receiver<std::result::Result<String, String>> + Send + Sync>;

/// Connections to the window shell (UI thread).
#[derive(Clone)]
pub struct Hooks {
    pub emit: Arc<dyn Fn(&str, Value) + Send + Sync>,
    pub window: Arc<dyn Fn(WinCmd) + Send + Sync>,
    pub login: LoginFn,
}

#[derive(Clone)]
struct TaskState {
    title: String,
    pct: f64,
    label: String,
    cancellable: bool,
    /// Download speed (B/s, smoothed) and the sample used to compute it.
    speed: f64,
    base_bytes: u64,
    last_bytes: u64,
    last_sample: Instant,
}

impl TaskState {
    fn new(title: String) -> Self {
        let b = crate::net::dl_bytes();
        TaskState { title, pct: 0.0, label: "Start…".into(), cancellable: true, speed: 0.0, base_bytes: b, last_bytes: b, last_sample: Instant::now() }
    }
    /// Updates the smoothed speed (sampled every ≥ 400 ms).
    fn sample(&mut self) {
        let dt = self.last_sample.elapsed().as_secs_f64();
        if dt < 0.4 {
            return;
        }
        let now = crate::net::dl_bytes();
        let rate = now.saturating_sub(self.last_bytes) as f64 / dt;
        self.speed = if self.speed == 0.0 { rate } else { self.speed * 0.6 + rate * 0.4 };
        if rate == 0.0 && dt > 2.5 {
            self.speed = 0.0;
        }
        self.last_bytes = now;
        self.last_sample = Instant::now();
    }
}

/// Modrinth packs proposed on the first run: light, for everyone; a popular theme; a big adventure.
pub(crate) const STARTER_PACKS: [&str; 3] = ["fabulously-optimized", "cobblemon-fabric", "prominence-2-fabric"];

/// On/off settings without a field of their own.
pub(crate) const BOOL_SETTINGS: [&str; 3] = ["autoCloud", "sharedOptions", "welcomeDone"];

/// Where the game goes right after it starts.
#[derive(Default, Clone, Debug)]
pub struct Quick {
    pub join: Option<String>,
    pub world: Option<String>,
    /// The player already decided what to do about the cloud (after a conflict).
    pub skip_cloud: bool,
}

pub(crate) struct Inner {
    task: Option<TaskState>,
    cancel: Option<CancellationToken>,
    pub(crate) game: Option<(String, u32)>,
    stopped: bool,
    last_emit: Instant,
    queue: Vec<(u64, String, CancellationToken)>,
    next_qid: u64,
    mod_counts: std::collections::HashMap<String, (std::time::SystemTime, usize)>,
}

pub struct App {
    pub paths: Arc<Paths>,
    pub store: Store,
    pub http: Arc<Http>,
    pub ep: Arc<Endpoints>,
    hooks: Hooks,
    pub(crate) inner: Arc<Mutex<Inner>>,
    gate: Arc<tokio::sync::Mutex<()>>,
    /// Servers run by the player on this computer.
    pub hosted: crate::hosting::Hub,
    /// New versions of the installed modpacks.
    pub watch: crate::watch::Watch,
}

pub fn total_ram_mb() -> u64 {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) != 0 {
            return m.ullTotalPhys / 1048576;
        }
        8192
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|t| t.lines().find(|l| l.starts_with("MemTotal")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()))
            .map(|kb| kb / 1024)
            .unwrap_or(8192)
    }
}

pub(crate) fn dir_size(p: &Path) -> u64 {
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => total += dir_size(&e.path()),
                Ok(_) => total += e.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    total
}

fn is_secret(k: &str) -> bool {
    let k = k.to_lowercase();
    ["key", "token", "session", "password"].iter().any(|s| k.contains(s))
}
fn mask(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), if is_secret(k) { json!("***") } else { mask(x) })).collect()),
        Value::Array(a) => Value::Array(a.iter().map(mask).collect()),
        o => o.clone(),
    }
}

pub(crate) fn s_of(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}
pub(crate) fn u_of(v: &Value, k: &str) -> u64 {
    v[k].as_u64().or_else(|| v[k].as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}

impl App {
    pub fn new(paths: Arc<Paths>, ep: Endpoints, hooks: Hooks) -> Result<Arc<Self>> {
        let store = Store::new(paths.clone());
        let cfg = store.load_config();
        let proxy = if cfg.proxy.trim().is_empty() { None } else { Some(cfg.proxy.trim().to_string()) };
        let http = Arc::new(Http::new(proxy.as_deref())?);
        Ok(Arc::new(App { paths, store, http, ep: Arc::new(ep), hooks, inner: Arc::new(Mutex::new(Inner { task: None, cancel: None, game: None, stopped: false, last_emit: Instant::now() - Duration::from_secs(1), queue: vec![], next_qid: 1, mod_counts: Default::default() })), gate: Arc::new(tokio::sync::Mutex::new(())), hosted: Default::default(), watch: Default::default() }))
    }

    pub(crate) fn emit(&self, ch: &str, v: Value) {
        (self.hooks.emit)(ch, v);
    }

    pub(crate) fn quick_ctx(&self) -> Ctx {
        Ctx::new(self.paths.clone(), self.http.clone(), self.ep.clone(), Progress::noop(), CancellationToken::new())
    }

    /// Instance list for the UI (with the mod count).
    pub(crate) fn instances_json(&self) -> Value {
        let ctx = self.quick_ctx();
        let list: Vec<Value> = self
            .store
            .list_instances()
            .into_iter()
            .map(|i| {
                let lock_path = self.paths.instance_dir(&i.id).join("pack-lock.json");
                let mtime = std::fs::metadata(&lock_path).and_then(|m| m.modified()).ok();
                let cached = mtime.and_then(|t| self.inner.lock().unwrap().mod_counts.get(&i.id).filter(|c| c.0 == t).map(|c| c.1));
                let count = match cached {
                    Some(n) => n,
                    None => match modpack::load_lock(&ctx, &i.id) {
                    Some(l) => {
                        let n = l.iter().filter(|e| e.folder == "mods" && !e.disabled).count();
                        if let Some(t) = mtime {
                            self.inner.lock().unwrap().mod_counts.insert(i.id.clone(), (t, n));
                        }
                        n
                    }
                    None => std::fs::read_dir(self.paths.game_dir(&i.id).join("mods")).map(|r| r.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".jar")).count()).unwrap_or(0),
                    },
                };
                let mut v = serde_json::to_value(&i).unwrap_or(Value::Null);
                if let Some(o) = v.as_object_mut() {
                    o.insert("modCount".into(), json!(count));
                    o.insert("packUpdate".into(), json!(self.watch.has(&i.id)));
                    if i.origin.is_empty() {
                        o.insert("origin".into(), json!(if i.mr.is_some() { "modrinth" } else { "curseforge" }));
                    }
                }
                v
            })
            .collect();
        Value::Array(list)
    }

    pub(crate) fn public_config(&self) -> Value {
        let c = self.store.load_config();
        let signed = !c.ms_session.is_empty();
        let mut v = serde_json::to_value(&c).unwrap_or(json!({}));
        if let Some(o) = v.as_object_mut() {
            o.remove("msSession");
            o.remove("githubToken");
            o.insert(crate::accounts::KEY.into(), crate::accounts::public(&c));
            o.insert("sharedOptionsSaved".into(), json!(crate::gameopts::saved(&self.quick_ctx())));
            let ms = if !c.ms_profile.name.is_empty() { Some(c.ms_profile.clone()) } else if c.account.kind == "microsoft" { Some(c.account.clone()) } else { None };
            o.insert("msProfile".into(), if signed { serde_json::to_value(ms).unwrap_or(Value::Null) } else { Value::Null });
            o.insert("githubConnected".into(), json!(!c.github_token.is_empty() && !c.github_user.is_empty()));
            o.insert("microsoftSignedIn".into(), json!(signed));
            o.insert("githubSignInAvailable".into(), json!(crate::ghauth::available()));
        }
        v
    }

    pub(crate) fn guard_inst(&self, id: &str) -> Result<()> {
        if self.inner.lock().unwrap().game.as_ref().map(|g| g.0 == id).unwrap_or(false) {
            return Err(Error::msg("Close the game first – changing files while it runs can break something."));
        }
        Ok(())
    }

    fn guard_sync(&self) -> Result<()> {
        if self.inner.lock().unwrap().game.is_some() {
            return Err(Error::msg("Close the game before syncing saves – world files are being written continuously while it runs."));
        }
        Ok(())
    }

    fn task_json(t: &Option<TaskState>) -> Value {
        match t {
            Some(t) => json!({"title": t.title, "pct": t.pct, "label": t.label, "cancellable": t.cancellable, "speed": t.speed.round(), "downloaded": t.last_bytes.saturating_sub(t.base_bytes)}),
            None => Value::Null,
        }
    }

    fn emit_task(&self, force: bool) {
        let v = {
            let mut i = self.inner.lock().unwrap();
            if !force && i.last_emit.elapsed() < Duration::from_millis(80) {
                return;
            }
            i.last_emit = Instant::now();
            Self::task_json(&i.task)
        };
        self.emit("task", v);
    }

    /// Runs a background task with a progress bar and the ability to cancel. Only one at a time.
    pub(crate) async fn run_task<T, F, Fut>(self: &Arc<Self>, title: String, f: F) -> Result<T>
    where
        F: FnOnce(Ctx) -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let cancel = CancellationToken::new();
        // queue: tasks run one after another (FIFO); waiting ones can be removed from the queue
        let qid = {
            let mut i = self.inner.lock().unwrap();
            let id = i.next_qid;
            i.next_qid += 1;
            i.queue.push((id, title.clone(), cancel.clone()));
            id
        };
        self.emit_queue();
        let guard = tokio::select! {
            g = self.gate.lock() => g,
            _ = cancel.cancelled() => {
                self.inner.lock().unwrap().queue.retain(|q| q.0 != qid);
                self.emit_queue();
                return Err(Error::Cancelled);
            }
        };
        {
            let mut i = self.inner.lock().unwrap();
            i.queue.retain(|q| q.0 != qid);
            i.task = Some(TaskState::new(title));
            i.cancel = Some(cancel.clone());
        }
        self.emit_task(true);
        let app = self.clone();
        let progress = Progress::new(move |f, label| {
            {
                let mut i = app.inner.lock().unwrap();
                if let Some(t) = i.task.as_mut() {
                    t.sample();
                    if !t.cancellable {
                        return; // cancelling in progress – do not overwrite the label
                    }
                    if !f.is_nan() {
                        t.pct = f.clamp(0.0, 1.0);
                    }
                    if !label.is_empty() {
                        t.label = label.to_string();
                    }
                }
            }
            app.emit_task(false);
        });
        let ctx = Ctx::new(self.paths.clone(), self.http.clone(), self.ep.clone(), progress, cancel);
        let r = f(ctx).await;
        {
            let mut i = self.inner.lock().unwrap();
            i.task = None;
            i.cancel = None;
        }
        self.emit_task(true);
        drop(guard);
        self.emit_queue();
        r
    }

    fn emit_queue(&self) {
        let v: Vec<Value> = self.inner.lock().unwrap().queue.iter().map(|q| json!({"id": q.0, "title": q.1})).collect();
        // the first entry is the task that is just starting – the UI shows only the waiting ones (not the active one)
        self.emit("queue", Value::Array(v));
    }

    /// Entry point from the UI: always returns `{ok, data|error, cancelled}`.
    pub async fn handle(self: &Arc<Self>, channel: &str, arg: Value) -> Value {
        let quiet = channel == "state:get" || channel == "ui:log";
        let t0 = Instant::now();
        if !quiet {
            let s = mask(&arg).to_string();
            ldebug!("IPC {channel} {}", s.chars().take(300).collect::<String>());
        }
        match self.dispatch(channel, &arg).await {
            Ok(d) => {
                if !quiet {
                    ldebug!("IPC {channel} OK ({} ms)", t0.elapsed().as_millis());
                }
                json!({"ok": true, "data": d})
            }
            Err(e) if e.is_cancelled() => {
                lwarn!("Task cancelled ({channel}).");
                json!({"ok": false, "cancelled": true, "error": "Cancelled."})
            }
            Err(e) => {
                crate::logger::error_err(&format!("✗ IPC {channel} failed: {e}"), &e);
                json!({"ok": false, "error": e.to_string()})
            }
        }
    }

    async fn dispatch(self: &Arc<Self>, ch: &str, arg: &Value) -> Result<Value> {
        match ch {
            "state:get" => {
                let (task, running) = {
                    let i = self.inner.lock().unwrap();
                    (Self::task_json(&i.task), i.game.as_ref().map(|g| json!(g.0)).unwrap_or(Value::Null))
                };
                Ok(json!({
                    "config": self.public_config(),
                    "instances": self.instances_json(),
                    "paths": {"root": self.paths.root, "data": self.paths.data},
                    "totalRam": total_ram_mb(),
                    "task": task,
                    "running": running,
                    "logs": crate::logger::recent(600),
                    "version": env!("CARGO_PKG_VERSION"),
                }))
            }
            "config:set" => {
                let patch = arg.as_object().cloned().unwrap_or_default();
                let ram_max = total_ram_mb();
                self.store.update_config(|c| {
                    if let Some(v) = patch.get("curseforgeApiKey") {
                        c.curseforge_api_key = v.as_str().unwrap_or("").trim().to_string();
                    }
                    if let Some(v) = patch.get("ram") {
                        let n = v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(4096);
                        c.ram = n.clamp(1024, ram_max.max(1024)) as u32;
                    }
                    if let Some(v) = patch.get("javaArgs") {
                        c.java_args = v.as_str().unwrap_or("").to_string();
                    }
                    if let Some(v) = patch.get("minimizeOnPlay") {
                        c.minimize_on_play = v.as_bool().unwrap_or(true);
                    }
                    if let Some(v) = patch.get("verboseLog") {
                        c.verbose_log = v.as_bool().unwrap_or(false);
                    }
                    if let Some(v) = patch.get("jvmProfile") {
                        c.jvm_profile = if v.as_str() == Some("basic") { "basic".into() } else { "tuned".into() };
                    }
                    if let Some(v) = patch.get("checkUpdates") {
                        c.extra.insert("checkUpdates".into(), json!(v.as_bool().unwrap_or(true)));
                    }
                    for k in crate::app::BOOL_SETTINGS {
                        if let Some(b) = patch.get(k).and_then(Value::as_bool) {
                            c.extra.insert(k.into(), json!(b));
                        }
                    }
                    if let Some(v) = patch.get("lang") {
                        c.extra.insert("lang".into(), json!(if v.as_str() == Some("en") { "en" } else { "pl" }));
                    }
                })?;
                if let Some(v) = patch.get("verboseLog") {
                    crate::logger::set_ui_debug(v.as_bool().unwrap_or(false));
                }
                Ok(self.public_config())
            }
            "discover:search" => {
                let query = s_of(arg, "query");
                let (source, kind) = (s_of(arg, "source"), providers::valid_kind(&s_of(arg, "kind")));
                let cfg = self.store.load_config();
                let ctx = self.quick_ctx();
                if let Some(link) = providers::parse_link(&query) {
                    let card = providers::resolve_link(&ctx, &cfg.curseforge_api_key, &link).await?;
                    linfo!("Link recognised: {} ({}, {})", card.name, card.source, card.kind);
                    return Ok(json!({"type": "link", "card": card, "version": link.version}));
                }
                if providers::looks_like_url(&query) {
                    return Err(Error::msg("This link is not recognised. Supported: addresses from curseforge.com/minecraft/… and modrinth.com/…"));
                }
                let (mc, loader) = (arg["mc"].as_str().filter(|x| !x.is_empty()), arg["loader"].as_str().filter(|x| !x.is_empty()));
                let limit = u_of(arg, "limit").clamp(1, 50) as u32;
                let q = providers::Search { source: &source, kind, query: query.trim(), offset: u_of(arg, "offset") as u32, limit: if limit == 1 { 24 } else { limit }, mc, loader, sort: arg["sort"].as_str().unwrap_or("popular"), repos: &cfg.pack_repos };
                linfo!("Discover: {source}/{kind} \"{}\" (from {}, mc {:?}, loader {:?})", query.chars().take(80).collect::<String>(), q.offset, mc, loader);
                let (results, total) = providers::search(&ctx, &cfg.curseforge_api_key, &q).await?;
                linfo!("Results: {} of {total}", results.len());
                Ok(json!({"type": "results", "results": results, "total": total}))
            }
            "repos:list" => Ok(json!(crate::repo::status(&self.quick_ctx(), &self.store.load_config().pack_repos, arg["fresh"].as_bool() == Some(true)).await)),
            "repos:add" => crate::repo::add(&self.quick_ctx(), &self.store, &s_of(arg, "repo")).await,
            "repos:remove" => {
                crate::repo::remove(&self.store, &s_of(arg, "repo"))?;
                Ok(Value::Null)
            }
            "discover:versions" => {
                let cfg = self.store.load_config();
                let (mc, loader) = (arg["mc"].as_str().filter(|x| !x.is_empty()), arg["loader"].as_str().filter(|x| !x.is_empty()));
                let list = providers::versions(&self.quick_ctx(), &cfg.curseforge_api_key, &s_of(arg, "source"), providers::valid_kind(&s_of(arg, "kind")), &s_of(arg, "projectId"), mc, loader).await?;
                linfo!("Versions of project {}: {}", s_of(arg, "projectId"), list.len());
                Ok(json!(list))
            }
            "pack:install" => {
                let title = arg["title"].as_str().unwrap_or("pack").to_string();
                let source = arg["source"].as_str().unwrap_or("curseforge").to_string();
                let version_id = arg["versionId"].as_str().map(String::from).unwrap_or_else(|| u_of(arg, "fileId").to_string());
                let project_id = arg["projectId"].as_str().map(String::from).unwrap_or_else(|| u_of(arg, "projectId").to_string());
                let req = modpack::PackReq { source, project_id, version_id, name: arg["name"].as_str().map(String::from) };
                let app = self.clone();
                let res = self.run_task(format!("Installing: {title}"), |ctx| async move { modpack::install_pack(&ctx, &app.store, req).await }).await?;
                self.give_options(&res.instance.id);
                self.emit("instances", self.instances_json());
                if !res.failures.is_empty() {
                    lwarn!("⚠ {} file(s) could not be downloaded automatically:", res.failures.len());
                    for f in &res.failures {
                        lwarn!("   • {}{}", f.name, f.url.as_ref().map(|u| format!(" → {u}")).unwrap_or_default());
                    }
                }
                linfo!("✓ Installed: {}", res.instance.name);
                Ok(json!({"instance": res.instance, "failures": res.failures}))
            }
            "instance:create" => {
                let name = s_of(arg, "name");
                let mc = s_of(arg, "mc");
                let loader = arg["loader"].as_object().and_then(|l| Some((l.get("type")?.as_str()?.to_string(), l.get("version").and_then(Value::as_str).unwrap_or("").to_string())));
                let ram = Some(u_of(arg, "ram")).filter(|n| *n > 0).map(|n| n.max(1024) as u32);
                let app = self.clone();
                let title = format!("Creating instance: {name}");
                let inst = self.run_task(title, |ctx| async move { modpack::create_instance(&ctx, &app.store, &name, &mc, loader, ram).await }).await?;
                self.give_options(&inst.id);
                self.emit("instances", self.instances_json());
                linfo!("✓ Created instance: {}", inst.name);
                Ok(json!({"instance": inst}))
            }
            "meta:mcVersions" => Ok(json!(meta::mc_versions(&self.quick_ctx()).await?)),
            "meta:loaders" => Ok(json!(meta::loader_versions(&self.quick_ctx(), &s_of(arg, "type"), &s_of(arg, "mc")).await?)),
            "mods:list" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                let ctx = self.quick_ctx();
                Ok(json!(tokio::task::spawn_blocking(move || mods::list(&ctx, &id)).await?))
            }
            "mods:add" => {
                let id = s_of(arg, "id");
                let inst = self.store.get_instance(&id)?;
                if self.inner.lock().unwrap().game.as_ref().map(|g| g.0 == id).unwrap_or(false) {
                    return Err(Error::msg("Close the game first – changing files while it runs can break something."));
                }
                let title = arg["title"].as_str().unwrap_or("addon").to_string();
                let req = mods::AddReq { source: s_of(arg, "source"), kind: s_of(arg, "kind"), project_id: s_of(arg, "projectId"), version_id: arg["versionId"].as_str().filter(|v| !v.is_empty()).map(String::from) };
                let app = self.clone();
                let id2 = id.clone();
                let res = self.run_task(format!("Adding: {title} → {}", inst.name), |ctx| async move { mods::add(&ctx, &app.store, &id2, &req).await }).await?;
                self.emit("instances", self.instances_json());
                Ok(json!({"added": res.added, "deps": res.deps, "failures": res.failures}))
            }
            "mods:toggle" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                mods::toggle(&self.quick_ctx(), &id, &s_of(arg, "folder"), &s_of(arg, "fileName"), arg["enabled"].as_bool().unwrap_or(true))?;
                self.emit("instances", self.instances_json());
                Ok(json!(true))
            }
            "mods:remove" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                mods::remove(&self.quick_ctx(), &id, &s_of(arg, "folder"), &s_of(arg, "fileName"))?;
                self.emit("instances", self.instances_json());
                Ok(json!(true))
            }
            "instance:repair" => {
                let id = s_of(arg, "id");
                let app = self.clone();
                let out = self.run_task("Verifying files".into(), |ctx| async move { verify::verify_instance(&ctx, &app.store, &id).await }).await?;
                self.emit("instances", self.instances_json());
                for n in &out.notes {
                    linfo!("• {n}");
                }
                if !out.failures.is_empty() {
                    lwarn!("⚠ {} file(s) could not be downloaded:", out.failures.len());
                    for f in &out.failures {
                        lwarn!("   • {}{}", f.name, f.url.as_ref().map(|u| format!(" → {u}")).unwrap_or_default());
                    }
                }
                Ok(json!({"instance": out.instance, "failures": out.failures, "checked": out.checked, "repaired": out.repaired, "notes": out.notes}))
            }
            "task:cancel" => {
                lwarn!("The user cancelled the task – stopping downloads and helper processes…");
                let tok = {
                    let mut i = self.inner.lock().unwrap();
                    if let Some(t) = i.task.as_mut() {
                        t.label = "Cancelling…".into();
                        t.cancellable = false;
                    }
                    i.cancel.clone()
                };
                self.emit_task(true);
                if let Some(t) = tok {
                    t.cancel();
                }
                Ok(json!(true))
            }
            "instance:play" => {
                let opt = |k: &str| arg[k].as_str().filter(|x| !x.is_empty()).map(String::from);
                self.play(&s_of(arg, "id"), Quick { join: opt("join"), world: opt("world"), skip_cloud: arg["cloud"].as_bool() == Some(false) }).await
            }
            "instance:stop" => {
                let pid = self.inner.lock().unwrap().game.as_ref().map(|g| g.1);
                if let Some(pid) = pid {
                    self.inner.lock().unwrap().stopped = true;
                    // Normal quit first (the game saves the world and exits with code 0); force-kill only if it does not react.
                    if launch::request_close(pid) {
                        linfo!("Asked the game to close (it saves the world first)…");
                        let app = self.clone();
                        tokio::spawn(async move {
                            for _ in 0..40 {
                                tokio::time::sleep(Duration::from_millis(500)).await;
                                if app.inner.lock().unwrap().game.as_ref().map(|g| g.1 != pid).unwrap_or(true) {
                                    return;
                                }
                            }
                            lwarn!("The game did not close in 20 s – forcing it to quit.");
                            crate::proc::kill_tree(pid);
                        });
                    } else {
                        crate::proc::kill_tree(pid);
                    }
                }
                Ok(json!(true))
            }
            "instance:delete" => {
                let id = s_of(arg, "id");
                if self.inner.lock().unwrap().game.as_ref().map(|g| g.0 == id).unwrap_or(false) {
                    return Err(Error::msg("Close the game first."));
                }
                let inst = self.store.get_instance(&id)?;
                let item = crate::trash::put(&self.paths, &id, &inst.name)?;
                self.emit("instances", self.instances_json());
                Ok(json!(item))
            }
            "snapshot:list" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                Ok(json!(snapshot::list(&self.quick_ctx(), &id)))
            }
            "snapshot:create" => {
                let id = s_of(arg, "id");
                let inst = self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let reason = arg["reason"].as_str().map(str::trim).filter(|r| !r.is_empty()).unwrap_or("Manual snapshot").chars().take(80).collect::<String>();
                let id2 = id.clone();
                let snap = self.run_task(format!("Snapshot: {}", inst.name), |ctx| async move { tokio::task::spawn_blocking(move || snapshot::create_blocking(&ctx, &id2, &reason, true)).await? }).await?;
                Ok(json!(snap))
            }
            "snapshot:restore" => {
                let id = s_of(arg, "id");
                let inst = self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let (id2, sid) = (id.clone(), s_of(arg, "snapshot"));
                self.run_task(format!("Restoring snapshot: {}", inst.name), |ctx| async move { tokio::task::spawn_blocking(move || snapshot::restore_blocking(&ctx, &id2, &sid)).await? }).await?;
                self.emit("instances", self.instances_json());
                Ok(json!(true))
            }
            "snapshot:delete" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                snapshot::delete(&self.quick_ctx(), &id, &s_of(arg, "snapshot"))?;
                Ok(json!(true))
            }
            "update:checkPack" => {
                self.check_one(&s_of(arg, "id"), arg["fresh"].as_bool().unwrap_or(false)).await
            }
            // the player came back to the launcher
            "update:packs" => {
                self.watch.nudge();
                Ok(json!(true))
            }
            "update:pack" => {
                let id = s_of(arg, "id");
                let inst = self.store.get_instance(&id)?;
                let apply = arg["apply"].as_bool().unwrap_or(false);
                if apply {
                    self.guard_inst(&id)?;
                }
                let (app, vid, ow) = (self.clone(), s_of(arg, "versionId"), arg["overwriteConfig"].as_bool().unwrap_or(false));
                let title = if apply { format!("Updating pack: {}", inst.name) } else { format!("Checking changes: {}", inst.name) };
                let id2 = id.clone();
                let d = self.run_task(title, |ctx| async move { updates::update_pack(&ctx, &app.store, &id2, &vid, apply, ow).await }).await?;
                if apply {
                    self.watch.forget(&id);
                    self.emit("instances", self.instances_json());
                }
                Ok(json!(d))
            }
            "update:checkMods" => {
                let id = s_of(arg, "id");
                Ok(json!(updates::check_mods(&self.quick_ctx(), &self.store, &id).await?))
            }
            "update:mods" => {
                let id = s_of(arg, "id");
                let inst = self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let only: Vec<String> = arg["only"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                let (app, id2) = (self.clone(), id.clone());
                let r = self.run_task(format!("Updating mods: {}", inst.name), |ctx| async move { updates::apply_mods(&ctx, &app.store, &id2, &only).await }).await?;
                self.emit("instances", self.instances_json());
                Ok(json!({"updated": r.updated, "failures": r.failures, "snapshot": r.snapshot}))
            }
            "transfer:scan" => Ok(json!(transfer::scan(&self.quick_ctx()))),
            "transfer:export" => {
                let id = s_of(arg, "id");
                let inst = self.store.get_instance(&id)?;
                let (app, id2, fmt) = (self.clone(), id.clone(), s_of(arg, "format"));
                let (light, saves) = (arg["light"].as_bool().unwrap_or(true), arg["saves"].as_bool().unwrap_or(false));
                let r = self.run_task(format!("Exporting: {}", inst.name), |ctx| async move { tokio::task::spawn_blocking(move || transfer::export_blocking(&ctx, &app.store, &id2, &fmt, light, saves)).await? }).await?;
                Ok(json!(r))
            }
            "transfer:import" => {
                let path = s_of(arg, "path");
                let app = self.clone();
                let inst = self.run_task("Importing instance".into(), |ctx| async move { transfer::import(&ctx, &app.store, &path).await }).await?;
                self.emit("instances", self.instances_json());
                Ok(json!({"instance": inst}))
            }
            "transfer:openFolder" => {
                let dir = if s_of(arg, "which") == "import" { transfer::import_dir(&self.quick_ctx()) } else { transfer::export_dir(&self.quick_ctx()) };
                tokio::fs::create_dir_all(&dir).await?;
                open::that(&dir).map_err(|e| Error::msg(format!("Cannot open the folder: {e}")))?;
                Ok(json!(true))
            }
            "crash:analyze" => {
                let id = s_of(arg, "id");
                let inst = self.store.get_instance(&id)?;
                let ctx = self.quick_ctx();
                Ok(json!(tokio::task::spawn_blocking(move || crash::analyze(&ctx, &inst, None, 0)).await?))
            }
            "crash:openReport" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                let dir = self.paths.game_dir(&id).join(if s_of(arg, "what") == "logs" { "logs" } else { "crash-reports" });
                tokio::fs::create_dir_all(&dir).await?;
                open::that(&dir).map_err(|e| Error::msg(format!("Cannot open the folder: {e}")))?;
                Ok(json!(true))
            }
            "ram:recommend" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                let count = match modpack::load_lock(&self.quick_ctx(), &id) {
                    Some(l) => l.iter().filter(|e| e.folder == "mods" && !e.disabled).count(),
                    None => 0,
                };
                Ok(json!({"mods": count, "mb": crash::recommend_ram(count, total_ram_mb()), "totalMb": total_ram_mb()}))
            }
            "servers:list" => Ok(json!(servers::load(&self.paths))),
            "servers:save" => {
                let (name, address) = (s_of(arg, "name").trim().chars().take(40).collect::<String>(), s_of(arg, "address").trim().to_string());
                let (host, port) = servers::parse_addr(&address).ok_or_else(|| Error::msg("Enter a valid server address, e.g. mc.example.com or mc.example.com:25566."))?;
                let mut list = servers::load(&self.paths);
                let id = arg["id"].as_str().filter(|x| !x.is_empty()).map(String::from).unwrap_or_else(|| format!("s{}", chrono::Utc::now().timestamp_millis()));
                let srv = servers::Server { id: id.clone(), name: if name.is_empty() { host.clone() } else { name }, address: if port == 25565 { host } else { format!("{host}:{port}") }, instance: s_of(arg, "instance") };
                match list.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = srv,
                    None => list.push(srv),
                }
                servers::save(&self.paths, &list)?;
                Ok(json!(list))
            }
            "servers:remove" => {
                let id = s_of(arg, "id");
                let mut list = servers::load(&self.paths);
                list.retain(|x| x.id != id);
                servers::save(&self.paths, &list)?;
                Ok(json!(list))
            }
            "servers:ping" => Ok(json!(servers::ping(&s_of(arg, "address")).await)),
            "dialog:pick" => {
                let kind: &'static str = match s_of(arg, "kind").as_str() { "folder" => "folder", "exe" => "exe", _ => "file" };
                let default_title = match kind { "folder" => "Choose a folder to import", "exe" => if cfg!(windows) { "Choose the java.exe file" } else { "Choose the java executable" }, _ => "Choose a file to import" };
                let custom = s_of(arg, "title");
                let title: String = if custom.is_empty() { default_title.to_string() } else { custom };
                let p = crate::dialog::pick_async(kind, title).await;
                Ok(json!(p))
            }
            "screens:list" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                let ctx = self.quick_ctx();
                Ok(json!(tokio::task::spawn_blocking(move || crate::screens::list(&ctx, &id)).await?))
            }
            "screens:thumb" => {
                let (id, name) = (s_of(arg, "id"), s_of(arg, "name"));
                self.store.get_instance(&id)?;
                let ctx = self.quick_ctx();
                Ok(json!(tokio::task::spawn_blocking(move || crate::screens::thumb(&ctx, &id, &name)).await??))
            }
            "screens:open" => {
                let (id, name) = (s_of(arg, "id"), s_of(arg, "name"));
                self.store.get_instance(&id)?;
                let p = crate::screens::path_of(&self.quick_ctx(), &id, &name)?;
                open::that(&p).map_err(|e| Error::msg(format!("Cannot open the file: {e}")))?;
                Ok(json!(true))
            }
            "screens:folder" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                let dir = self.paths.game_dir(&id).join("screenshots");
                tokio::fs::create_dir_all(&dir).await?;
                open::that(&dir).map_err(|e| Error::msg(format!("Cannot open the folder: {e}")))?;
                Ok(json!(true))
            }
            "mods:bulk" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                if self.inner.lock().unwrap().game.as_ref().map(|g| g.0 == id).unwrap_or(false) {
                    return Err(Error::msg("Close the game first – changing files while it runs can break something."));
                }
                let items: Vec<(String, String)> = arg["items"].as_array().map(|a| a.iter().map(|i| (s_of(i, "folder"), s_of(i, "fileName"))).collect()).unwrap_or_default();
                let (ctx, action) = (self.quick_ctx(), s_of(arg, "action"));
                let r = tokio::task::spawn_blocking(move || mods::bulk(&ctx, &id, &action, &items)).await??;
                self.emit("instances", self.instances_json());
                Ok(json!(r))
            }
            "mods:info" => {
                let key = self.store.load_config().curseforge_api_key;
                let card = mods::card_of(&self.quick_ctx(), &key, &s_of(arg, "source"), &s_of(arg, "kind"), &s_of(arg, "projectId")).await?;
                Ok(json!(card))
            }
            "servers:importDat" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                let n = servers::import_dat(&self.paths, &id)?;
                Ok(json!({"added": n, "list": servers::load(&self.paths)}))
            }
            "selfupdate:check" => {
                let rel = crate::selfupdate::fetch_release(&self.quick_ctx()).await?;
                Ok(json!(rel.info))
            }
            "selfupdate:install" => {
                if self.inner.lock().unwrap().game.is_some() {
                    return Err(Error::msg("Close the game before updating the launcher."));
                }
                let exe = crate::selfupdate::installed_exe().map_err(|e| Error::msg(format!("Cannot determine the launcher path: {e}")))?;
                let v = self.run_task("Updating launcher".into(), |ctx| async move { crate::selfupdate::install(&ctx, &exe).await }).await?;
                Ok(json!({"version": v}))
            }
            "selfupdate:restart" => {
                if self.inner.lock().unwrap().game.is_some() {
                    return Err(Error::msg("Close the game first – restarting the launcher would stop it."));
                }
                if self.hosted.any() {
                    return Err(Error::msg("Stop your servers first."));
                }
                let exe = crate::selfupdate::installed_exe().map_err(|e| Error::msg(format!("Cannot determine the launcher path: {e}")))?;
                if !exe.is_file() {
                    return Err(Error::msg(format!("The launcher file {} was not found – start it manually.", exe.display())));
                }
                // starting a freshly written exe can stall for seconds (antivirus scan) – never on the UI/async thread
                let e2 = exe.clone();
                tokio::task::spawn_blocking(move || {
                    let mut cmd = std::process::Command::new(&e2);
                    cmd.arg("--updated");
                    if let Some(d) = e2.parent() {
                        cmd.current_dir(d);
                    }
                    cmd.spawn().map(|_| ())
                })
                .await
                .map_err(|e| Error::msg(e.to_string()))?
                .map_err(|e| Error::msg(format!("Could not start the new version: {e}")))?;
                self.shutdown();
                tokio::spawn(async {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    std::process::exit(0);
                });
                Ok(json!(true))
            }
            "location:get" => {
                let env = crate::installer::Env::system();
                Ok(json!({
                    "dir": self.paths.root.to_string_lossy(),
                    "defaultDir": env.default_dir().to_string_lossy(),
                    "installed": crate::installer::read_info(&self.paths.root).is_some(),
                }))
            }
            "location:move" => {
                use crate::installer as ins;
                if self.inner.lock().unwrap().game.is_some() {
                    return Err(Error::msg("Close the game before moving the launcher."));
                }
                if self.hosted.any() {
                    return Err(Error::msg("Stop your servers first."));
                }
                let env = ins::Env::system();
                let target = std::path::PathBuf::from(s_of(arg, "dir"));
                let delete_old = arg["deleteOld"].as_bool().unwrap_or(false);
                ins::validate_dir(&target)?;
                let dst = ins::effective_dir(&target);
                let src = self.paths.root.clone();
                if dst == src {
                    return Err(Error::msg("The launcher is already in this folder."));
                }
                let (src2, dst2) = (src.clone(), dst.clone());
                let n = self
                    .run_task("Moving the launcher".into(), |ctx| async move {
                        ctx.report(0.0, "Copying files…");
                        let c2 = ctx.clone();
                        tokio::task::spawn_blocking(move || {
                            ins::copy_launcher_folder(&src2, &dst2, &|d, t| c2.report(if t > 0 { d as f64 / t as f64 * 0.95 } else { 0.0 }, "Copying files…"), &|| c2.cancel.is_cancelled())
                        })
                        .await?
                    })
                    .await?;
                let shortcut_error = ins::finish_move(&env, &dst);
                linfo!("✓ Launcher folder copied to {} ({n} files).", dst.display());
                let exe = dst.join(ins::EXE_NAME);
                let mut cmd = std::process::Command::new(&exe);
                cmd.arg("--moved-from").arg(&src);
                if delete_old {
                    cmd.arg("--delete-old");
                }
                cmd.current_dir(&dst);
                cmd.spawn().map_err(|e| Error::msg(format!("The files were copied to {}, but the launcher could not be started there: {e}", dst.display())))?;
                self.shutdown();
                tokio::spawn(async {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    std::process::exit(0);
                });
                Ok(json!({"dir": dst.to_string_lossy(), "shortcutError": shortcut_error}))
            }
            "queue:cancel" => {
                let qid = arg["id"].as_u64().unwrap_or(0);
                let tok = self.inner.lock().unwrap().queue.iter().find(|q| q.0 == qid).map(|q| q.2.clone());
                if let Some(t) = tok {
                    t.cancel();
                }
                Ok(json!(true))
            }
            "instance:duplicate" => {
                let id = s_of(arg, "id");
                let src = self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let name: String = { let n = s_of(arg, "name"); let n = n.trim(); if n.is_empty() { format!("{} (copy)", src.name) } else { n.to_string() } }.chars().take(60).collect();
                let with_saves = arg["saves"].as_bool().unwrap_or(false);
                let new_id = self.store.unique_instance_id(&name, chrono::Utc::now().timestamp() as u64);
                let (app, paths) = (self.clone(), self.paths.clone());
                let (nid, sid) = (new_id.clone(), id.clone());
                let res = self.run_task(format!("Duplicating: {}", src.name), |ctx| async move {
                    let (from, to) = (paths.instance_dir(&sid), paths.instance_dir(&nid));
                    let c = ctx.cancel.clone();
                    ctx.report(0.05, "Copying files…");
                    let r = tokio::task::spawn_blocking(move || copy_instance(&from, &to, with_saves, &c)).await?;
                    if r.is_err() {
                        let _ = std::fs::remove_dir_all(paths.instance_dir(&nid));
                    }
                    r?;
                    let mut inst = app.store.get_instance(&sid)?;
                    inst.id = nid.clone();
                    inst.name = name;
                    inst.created = chrono::Utc::now().timestamp_millis();
                    inst.last_played = 0;
                    inst.extra.remove("shared"); // the link belongs to the original
                    inst.extra.remove("playSeconds");
                    inst.extra.remove("lastSessionSeconds");
                    app.store.save_instance(&inst)?;
                    ctx.report(1.0, "Done");
                    Ok(inst)
                }).await?;
                self.emit("instances", self.instances_json());
                Ok(json!({"instance": res}))
            }
            "saves:list" => Ok(sync::quick_list(&self.quick_ctx(), &self.store)),
            "sync:connect" => {
                let (user, repo, token) = (s_of(arg, "user").trim().to_string(), s_of(arg, "repo").trim().to_string(), s_of(arg, "token").trim().to_string());
                let token = if token.is_empty() { crate::auth::unseal(&self.store.load_config().github_token) } else { token };
                let repo = if repo.is_empty() { "glass-launcher-saves".to_string() } else { repo };
                let res = sync::connect(&self.quick_ctx(), &self.store, &user, &repo, &token, &s_of(arg, "deviceName"), arg["makePrivate"].as_bool().unwrap_or(false)).await?;
                Ok(json!({"result": res, "config": self.public_config()}))
            }
            "sync:authStart" => ghauth_start(&self.quick_ctx()).await,
            "sync:authPoll" => {
                let r = crate::ghauth::poll(&self.quick_ctx(), &self.store, &s_of(arg, "deviceCode")).await?;
                if r["status"] == "ok" {
                    return Ok(json!({"status": "ok", "user": r["user"], "config": self.public_config()}));
                }
                Ok(r)
            }
            "sync:disconnect" => {
                self.store.update_config(|c| {
                    c.github_token.clear();
                    c.github_oauth = false;
                })?;
                Ok(self.public_config())
            }
            "sync:status" => {
                self.guard_sync()?;
                let deep = arg["deep"].as_bool().unwrap_or(false);
                let app = self.clone();
                self.run_task("Checking saves…".into(), |ctx| async move { sync::status(&ctx, &app.store, deep).await }).await
            }
            "sync:push" => {
                self.guard_sync()?;
                let keys: Vec<String> = arg["keys"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                let force: Vec<String> = arg["force"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                let app = self.clone();
                let r = self.run_task("Uploading saves to GitHub".into(), |ctx| async move { sync::push(&ctx, &app.store, &keys, &force).await }).await?;
                Ok(serde_json::to_value(r)?)
            }
            "sync:pull" => {
                self.guard_sync()?;
                let req = sync::PullReq {
                    key: s_of(arg, "key"),
                    inst_id: arg["instId"].as_str().filter(|x| !x.is_empty()).map(String::from),
                    copy: arg["mode"].as_str() == Some("copy"),
                    confirm_overwrite: arg["confirmOverwrite"].as_bool().unwrap_or(false),
                    allow_version_mismatch: arg["allowVersionMismatch"].as_bool().unwrap_or(false),
                    at: arg["at"].as_str().filter(|x| !x.is_empty()).map(String::from),
                };
                let app = self.clone();
                let r = self.run_task("Downloading save from GitHub".into(), |ctx| async move { sync::pull(&ctx, &app.store, &req).await }).await?;
                self.emit("instances", self.instances_json());
                Ok(serde_json::to_value(r)?)
            }
            "sync:deleteRemote" => {
                self.guard_sync()?;
                let key = s_of(arg, "key");
                let app = self.clone();
                self.run_task("Deleting from cloud".into(), |ctx| async move { sync::delete_remote(&ctx, &app.store, &key).await }).await?;
                Ok(json!(true))
            }
            "sync:makePrivate" => {
                let c = self.store.load_config();
                let gh = crate::github::Gh::new(&c.github_user, &c.github_repo, &crate::auth::unseal(&c.github_token))?;
                gh.make_private(&self.quick_ctx()).await?;
                Ok(json!(true))
            }
            "sync:openBackups" => {
                let dir = self.paths.data.join("sync").join("backups");
                tokio::fs::create_dir_all(&dir).await?;
                open::that(&dir).map_err(|e| Error::msg(format!("Cannot open the folder: {e}")))?;
                Ok(json!(true))
            }
            "instance:folder" => {
                let id = s_of(arg, "id");
                self.store.get_instance(&id)?;
                let mut dir = self.paths.game_dir(&id);
                if let Some(sub) = arg["sub"].as_str().filter(|x| mods::FOLDERS.contains(x)) {
                    dir = dir.join(sub);
                }
                tokio::fs::create_dir_all(&dir).await?;
                open::that(&dir).map_err(|e| Error::msg(format!("Cannot open the folder: {e}")))?;
                Ok(json!(true))
            }
            "instance:update" => {
                let id = s_of(arg, "id");
                let patch = &arg["patch"];
                let mut inst = self.store.get_instance(&id)?;
                if let Some(n) = patch["name"].as_str().map(str::trim).filter(|n| !n.is_empty()) {
                    inst.name = n.chars().take(60).collect();
                }
                if patch.get("ram").is_some() {
                    let n = u_of(patch, "ram");
                    inst.ram = if n > 0 { Some(n.max(1024) as u32) } else { None };
                }
                if let Some(a) = patch["javaArgs"].as_str() {
                    inst.java_args = a.to_string();
                }
                let dim = |v: &Value| -> Result<u32> {
                    let n = v.as_u64().unwrap_or(0) as u32;
                    if n != 0 && !(320..=7680).contains(&n) {
                        return Err(Error::msg("The resolution must be between 320 and 7680 (or 0 = default)."));
                    }
                    Ok(n)
                };
                if patch.get("width").is_some() {
                    inst.width = dim(&patch["width"])?;
                }
                if patch.get("height").is_some() {
                    inst.height = dim(&patch["height"])?;
                }
                if let Some(b) = patch["fullscreen"].as_bool() {
                    inst.fullscreen = b;
                }
                if let Some(p) = patch["javaPath"].as_str() {
                    let p = p.trim().trim_matches('"');
                    if !p.is_empty() && !std::path::Path::new(p).is_file() {
                        return Err(Error::msg(format!("Java file not found: {p}")));
                    }
                    inst.java_path = p.to_string();
                }
                if let Some(e) = patch["env"].as_str() {
                    let (_, bad) = launch::parse_env(e);
                    if !bad.is_empty() {
                        return Err(Error::msg(format!("Environment variables: invalid line \"{}\". Format: NAME=value.", bad[0])));
                    }
                    inst.env = e.chars().take(2000).collect();
                }
                for (k, slot) in [("preLaunch", &mut inst.pre_launch), ("postExit", &mut inst.post_exit)] {
                    if let Some(c) = patch[k].as_str() {
                        *slot = c.trim().chars().take(600).collect();
                    }
                }
                if patch.get("accent").is_some() {
                    inst.accent = patch["accent"].as_u64().map(|n| (n % 360) as u32);
                }
                if let Some(e) = patch["emoji"].as_str() {
                    inst.emoji = e.trim().chars().take(2).collect();
                }
                if let Some(g) = patch["group"].as_str() {
                    inst.group = g.trim().chars().take(40).collect();
                }
                self.store.save_instance(&inst)?;
                self.emit("instances", self.instances_json());
                Ok(serde_json::to_value(inst)?)
            }
            "auth:microsoft" => {
                let ctx = self.quick_ctx();
                let url = auth::authorize_url(&ctx);
                let rx = (self.hooks.login)(url);
                let code = match rx.await {
                    Ok(Ok(code)) => code,
                    Ok(Err(m)) => return Err(Error::msg(m)),
                    Err(_) => return Err(Error::msg("The sign-in window was closed.")),
                };
                let s = auth::complete_login(&ctx, &code).await.map_err(|e| match e {
                    Error::Msg(m) if m.contains("Java Edition") || m.contains("Xbox") || m.contains("Microsoft") => Error::Msg(m),
                    e => Error::msg(format!("Microsoft sign-in failed: {}", e)),
                })?;
                self.store.update_config(|c| crate::accounts::signed_in(c, &s.name, &s.uuid, auth::seal(&s.refresh_token)))?;
                linfo!("Signed in as {}.", s.name);
                Ok(json!({"name": s.name, "config": self.public_config()}))
            }
            "auth:deviceStart" => auth::device_start(&self.quick_ctx()).await,
            "auth:devicePoll" => {
                let ctx = self.quick_ctx();
                match auth::device_poll(&ctx, s_of(arg, "deviceCode").trim()).await? {
                    auth::DevicePoll::Pending => Ok(json!({"status": "pending"})),
                    auth::DevicePoll::SlowDown => Ok(json!({"status": "slow_down", "interval": 10})),
                    auth::DevicePoll::Expired => Ok(json!({"status": "expired"})),
                    auth::DevicePoll::Denied => Ok(json!({"status": "denied"})),
                    auth::DevicePoll::Done(s) => {
                        self.store.update_config(|c| crate::accounts::signed_in(c, &s.name, &s.uuid, auth::seal(&s.refresh_token)))?;
                        linfo!("Signed in as {}.", s.name);
                        Ok(json!({"status": "ok", "name": s.name, "config": self.public_config()}))
                    }
                }
            }
            "auth:offline" => {
                let name = auth::clean_offline_name(&s_of(arg, "name"))?;
                self.store.update_config(|c| {
                    if c.account.kind == "microsoft" && c.ms_profile.name.is_empty() {
                        c.ms_profile = c.account.clone();
                    }
                    c.account = crate::store::Account { kind: "offline".into(), name: name.clone(), uuid: None };
                    c.nicks.retain(|n| !n.eq_ignore_ascii_case(&name));
                    c.nicks.insert(0, name);
                    c.nicks.truncate(16);
                })?;
                Ok(self.public_config())
            }
            "auth:removeNick" => {
                let name = s_of(arg, "name");
                self.store.update_config(|c| c.nicks.retain(|n| n != &name))?;
                Ok(self.public_config())
            }
            "auth:useMicrosoft" => {
                let mut ok = false;
                self.store.update_config(|c| ok = crate::accounts::switch(c, arg["uuid"].as_str()))?;
                if !ok {
                    return Err(Error::msg("You are not signed in with Microsoft."));
                }
                Ok(self.public_config())
            }
            "auth:logout" => {
                self.store.update_config(|c| crate::accounts::sign_out(c, arg["uuid"].as_str()))?;
                Ok(self.public_config())
            }
            "ui:log" => {
                let m = format!("[ui] {}", s_of(arg, "msg").chars().take(2000).collect::<String>());
                match arg["level"].as_str() {
                    Some("error") => lerror!("{m}"),
                    Some("warn") => lwarn!("{m}"),
                    _ => ldebug!("{m}"),
                }
                Ok(json!(true))
            }
            "net:diagnose" => Ok(diagnose::run_diagnostics(&self.quick_ctx(), &self.store.load_config().curseforge_api_key).await),
            "shell:openLogs" => {
                open::that(&self.paths.logs).map_err(|e| Error::msg(e.to_string()))?;
                Ok(json!(true))
            }
            "shell:openData" => {
                open::that(&self.paths.data).map_err(|e| Error::msg(e.to_string()))?;
                Ok(json!(true))
            }
            "shell:external" => {
                let url = s_of(arg, "url");
                if !url.to_lowercase().starts_with("https://") {
                    return Err(Error::msg("Only https links are allowed."));
                }
                open_external(&url);
                Ok(json!(true))
            }
            "storage:size" => {
                let p = self.paths.clone();
                Ok(tokio::task::spawn_blocking(move || json!({"total": dir_size(&p.data), "instances": dir_size(&p.instances), "runtime": dir_size(&p.runtime), "minecraft": dir_size(&p.minecraft)})).await?)
            }
            other => self.dispatch_more(other, arg).await,
        }
    }

    async fn resolve_account(&self, ctx: &Ctx) -> Result<GameAccount> {
        let cfg = self.store.load_config();
        if cfg.account.kind != "microsoft" {
            let name = if cfg.account.name.is_empty() { "Player".to_string() } else { cfg.account.name };
            return Ok(GameAccount { microsoft: false, uuid: auth::offline_uuid(&name), name, access_token: "0".into(), xuid: String::new() });
        }
        let refresh = auth::unseal(&cfg.ms_session);
        if refresh.is_empty() {
            return Err(Error::msg("The Microsoft session has expired. Sign in again in Settings."));
        }
        match auth::refresh(ctx, &refresh).await {
            Ok(s) => {
                let _ = self.store.update_config(|c| crate::accounts::refreshed(c, &s.name, &s.uuid, auth::seal(&s.refresh_token)));
                Ok(GameAccount { microsoft: true, name: s.name, uuid: s.uuid, access_token: s.mc_token, xuid: s.xuid })
            }
            Err(e) if e.is_cancelled() => Err(e),
            // no internet, or the Microsoft / Minecraft service is down: the remembered account can still play offline
            // (same UUID, so worlds keep the inventory); a rejected sign-in is a different matter
            Err(e) if account_unreachable(&e) && !cfg.account.name.is_empty() && cfg.account.uuid.as_deref().map(|u| !u.is_empty()).unwrap_or(false) => {
                lwarn!("The Microsoft account cannot be reached – starting offline as {}. {}", cfg.account.name, e.detail());
                self.emit("toast", json!({"kind": "warn", "text": format!("No connection to the Microsoft account – starting offline as {}. Online servers will not let you in.", cfg.account.name)}));
                Ok(GameAccount { microsoft: false, uuid: cfg.account.uuid.unwrap_or_default(), name: cfg.account.name, access_token: "0".into(), xuid: String::new() })
            }
            Err(e) => Err(Error::msg(format!("Could not refresh the Microsoft sign-in (sign in again in Settings). {e}"))),
        }
    }

    pub(crate) async fn play(self: &Arc<Self>, id: &str, quick: Quick) -> Result<Value> {
        if self.inner.lock().unwrap().game.is_some() {
            return Err(Error::msg("The game is already running."));
        }
        let inst0 = self.store.get_instance(id)?;
        let cfg = self.store.load_config();
        let (app, idc) = (self.clone(), id.to_string());
        let auto = crate::autocloud::enabled(&cfg);
        let cloud = auto && !quick.skip_cloud;
        // File verification MUST pass before launch: Java → Minecraft → loader → mods.
        let started_with = self
            .run_task(format!("Preparing: {}", inst0.name), |ctx| async move {
                let ctx = if cloud {
                    match crate::autocloud::before(&ctx.sub(0.0, 0.1), &app.store, &idc).await {
                        Ok(b) if !b.conflicts.is_empty() => return Ok(Err(b.conflicts)),
                        Ok(b) => {
                            if !b.pulled.is_empty() {
                                app.emit("toast", json!({"kind": "ok", "text": format!("Downloaded newer saves from the cloud: {}", b.pulled.join(", "))}));
                            }
                            if !b.skipped.is_empty() {
                                app.emit("sync:hint", json!({"text": format!("Newer saves were not downloaded by themselves: {}", b.skipped.join(", "))}));
                            }
                        }
                        Err(e) if e.is_cancelled() => return Err(e),
                        // no internet is no reason not to play
                        Err(e) => {
                            lwarn!("Automatic cloud: {}", e.detail());
                            app.emit("toast", json!({"kind": "warn", "text": "The cloud could not be checked – playing with the saves from this computer."}));
                        }
                    }
                    ctx.sub(0.1, 1.0)
                } else {
                    ctx
                };
                let out = verify::verify_instance(&ctx.sub(0.0, 0.93), &app.store, &idc).await?;
                ctx.report(0.95, "Signing in…");
                let account = app.resolve_account(&ctx.sub(0.95, 1.0)).await?;
                Ok(Ok((out, account)))
            })
            .await?;
        let (out, account) = match started_with {
            Ok(x) => x,
            Err(conflicts) => return Ok(json!({"conflicts": conflicts})),
        };
        for n in &out.notes {
            linfo!("• {n}");
        }
        if out.repaired > 0 {
            self.emit("toast", json!({"kind": "ok", "text": format!("Files repaired before launch: {}.", out.repaired)}));
        }
        if !out.failures.is_empty() {
            self.emit("toast", json!({"kind": "warn", "text": format!("{} {} could not be downloaded – the game may not work properly.", out.failures.len(), if out.failures.len() == 1 { "file" } else { "files" }), "missing": id}));
        }
        let mut inst: Instance = out.instance.clone();
        let mut java_exe = out.java_exe.clone();
        if !inst.java_path.trim().is_empty() {
            let p = std::path::PathBuf::from(inst.java_path.trim());
            if p.is_file() {
                linfo!("Custom Java: {}", p.display());
                java_exe = p;
            } else {
                return Err(Error::msg(format!("The custom Java from the instance settings does not exist: {}. Fix the path or clear the field.", inst.java_path)));
            }
        }
        let (env_pairs, env_bad) = launch::parse_env(&inst.env);
        for b in env_bad {
            lwarn!("Skipped an invalid environment variable line: {b}");
        }
        if !inst.pre_launch.trim().is_empty() {
            launch::run_hook("pre-launch", &inst.pre_launch, &self.paths.game_dir(id), &env_pairs, Duration::from_secs(60)).await?;
        }
        linfo!("▶ Launching {} as {} ({})", inst.name, account.name, if account.microsoft { "Microsoft account" } else { "offline" });
        let game_dir = self.paths.game_dir(id);
        let mut cmd = launch::build_command(&self.paths, &out.prepared, &inst, &account, &cfg, &java_exe, &game_dir);
        if let Some(w) = quick.world.as_deref() {
            crate::worlds::world_dir(&self.quick_ctx(), id, w)?;
            if servers::quick_play(&inst.mc_version) {
                linfo!("Opening the world “{w}”");
                cmd.args.extend(["--quickPlaySingleplayer".to_string(), w.to_string()]);
            } else {
                self.emit("toast", json!({"kind": "info", "text": "Starting straight into a world works from Minecraft 1.20 – pick the world in the game menu."}));
            }
        } else if let Some((host, port)) = quick.join.as_deref().and_then(servers::parse_addr) {
            linfo!("Joining server {host}:{port}");
            cmd.args.extend(servers::join_args(&inst.mc_version, &host, port));
        }
        let last_log = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(chrono::Utc::now().timestamp_millis()));
        let running = launch::launch_game(&self.paths, &out.prepared, &cmd, &account.access_token, {
            let folder = std::sync::Mutex::new(launch::Log4jFolder::default());
            let seen = last_log.clone();
            move |l: String| {
                seen.store(chrono::Utc::now().timestamp_millis(), std::sync::atomic::Ordering::Relaxed);
                let lines = folder.lock().map(|mut f| f.feed(&l)).unwrap_or_default();
                for (lvl, text) in lines {
                    crate::logger::log(lvl, &format!("[game] {text}"));
                }
            }
        }).await?;
        {
            let mut i = self.inner.lock().unwrap();
            i.game = Some((id.to_string(), running.pid));
            i.stopped = false;
        }
        let started = chrono::Utc::now().timestamp_millis();
        inst.last_played = chrono::Utc::now().timestamp_millis();
        self.store.save_instance(&inst)?;
        self.emit("game", json!({"id": id}));
        self.emit("instances", self.instances_json());

        // "game is up" detection for the UI status. Many modpacks stop printing to the console once mods are loaded, so we
        // also read the game's own logs/latest.log (only if written after launch) and look for the "client is up" markers.
        // Last resort: a visible window and 60 s of silence in both logs (long single mod loads are common, so be patient).
        {
            let (app3, idr, pid, seen) = (self.clone(), id.to_string(), running.pid, last_log.clone());
            let latest = game_dir.join("logs").join("latest.log");
            tokio::spawn(async move {
                let mut file_quiet_since = chrono::Utc::now().timestamp_millis();
                let mut last_len = 0u64;
                for _ in 0..1800 {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let still = app3.inner.lock().unwrap().game.as_ref().map(|g| g.0 == idr).unwrap_or(false);
                    if !still {
                        return;
                    }
                    let now = chrono::Utc::now().timestamp_millis();
                    if let Ok(md) = std::fs::metadata(&latest) {
                        let fresh = md.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64 >= started - 2000).unwrap_or(false);
                        if fresh {
                            if md.len() != last_len {
                                last_len = md.len();
                                file_quiet_since = now;
                            }
                            if let Some(tail) = read_tail(&latest, 96 * 1024) {
                                if ["Sound engine started", "OpenAL initialized", "Narrator library", "Backend library"].iter().any(|m| tail.contains(m)) {
                                    app3.emit("game", json!({"id": idr, "ready": true}));
                                    return;
                                }
                            }
                        }
                    }
                    let quiet = now - seen.load(std::sync::atomic::Ordering::Relaxed) >= 60_000 && now - file_quiet_since >= 60_000;
                    if quiet && launch::has_visible_window(pid) {
                        app3.emit("game", json!({"id": idr, "ready": true}));
                        return;
                    }
                }
            });
        }
        let app2 = self.clone();
        let idc = id.to_string();
        tokio::spawn(async move {
            let code = running.exited.await.ok().flatten();
            let stopped = {
                let mut i = app2.inner.lock().unwrap();
                i.game = None;
                std::mem::replace(&mut i.stopped, false)
            };
            let secs = ((chrono::Utc::now().timestamp_millis() - started) / 1000).max(0) as u64;
            app2.emit("game", json!({"id": Value::Null, "code": code}));
            (app2.hooks.window)(WinCmd::Restore);
            // play time
            if let Ok(mut inst) = app2.store.get_instance(&idc) {
                let total = inst.extra.get("playSeconds").and_then(Value::as_u64).unwrap_or(0) + secs;
                inst.extra.insert("playSeconds".into(), json!(total));
                inst.extra.insert("lastSessionSeconds".into(), json!(secs));
                let _ = app2.store.save_instance(&inst);
                app2.emit("instances", app2.instances_json());
            }
            if let Some(c) = code.filter(|c| *c != 0 && !stopped) {
                app2.emit("toast", json!({"kind": "error", "text": format!("The game exited with code {c}."), "view": "console"}));
                // diagnose the cause
                if let Ok(inst) = app2.store.get_instance(&idc) {
                    let ctx = app2.quick_ctx();
                    let rep = tokio::task::spawn_blocking(move || {
                        let r = crash::analyze(&ctx, &inst, Some(c), started);
                        (inst.name.clone(), r)
                    })
                    .await;
                    if let Ok((name, rep)) = rep {
                        app2.emit("crash", json!({"id": idc, "name": name, "report": rep}));
                    }
                }
            }
            if let Ok(inst) = app2.store.get_instance(&idc) {
                if !inst.post_exit.trim().is_empty() {
                    let (env, _) = launch::parse_env(&inst.env);
                    if let Err(e) = launch::run_hook("post-exit", &inst.post_exit, &app2.paths.game_dir(&idc), &env, Duration::from_secs(120)).await {
                        lwarn!("{}", e.detail());
                        app2.emit("toast", json!({"kind": "warn", "text": e.detail(), "view": "console"}));
                    }
                }
            }
            app2.watch.nudge();
            linfo!("■ Game finished (code {}, {} s).", code.map(|c| c.to_string()).unwrap_or_else(|| "null".into()), secs);
            if auto {
                app2.cloud_after(&idc).await;
            } else {
                app2.sync_reminder(true).await;
            }
        });
        if cfg.minimize_on_play {
            let app3 = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                if app3.inner.lock().unwrap().game.is_some() {
                    (app3.hooks.window)(WinCmd::Minimize);
                }
            });
        }
        Ok(json!(true))
    }


    /// Event channel for work that outlives a call (servers).
    pub(crate) fn emitter(&self) -> crate::hosting::Emit {
        self.hooks.emit.clone()
    }

    /// Shared game settings for a new instance.
    pub(crate) fn give_options(&self, id: &str) {
        if self.store.load_config().extra.get("sharedOptions").and_then(Value::as_bool) == Some(true) {
            match crate::gameopts::give(&self.quick_ctx(), id) {
                Ok(true) => linfo!("Your game settings were added to the new instance."),
                Ok(false) => {}
                Err(e) => lwarn!("Could not add the shared game settings: {}", e.detail()),
            }
        }
    }

    /// A Minecraft token of the chosen Microsoft account (for the skin); kept for 20 minutes.
    pub(crate) async fn mc_token(&self) -> Result<String> {
        static LAST: std::sync::Mutex<Option<(String, String, std::time::Instant)>> = std::sync::Mutex::new(None);
        let c = self.store.load_config();
        let uuid = c.ms_profile.uuid.clone().or(c.account.uuid.clone()).unwrap_or_default();
        if c.ms_session.is_empty() {
            return Err(Error::msg("You are not signed in with Microsoft."));
        }
        if let Some((u, t, at)) = LAST.lock().unwrap().as_ref() {
            if *u == uuid && at.elapsed() < Duration::from_secs(1200) {
                return Ok(t.clone());
            }
        }
        let s = auth::refresh(&self.quick_ctx(), &auth::unseal(&c.ms_session)).await?;
        self.store.update_config(|c| crate::accounts::refreshed(c, &s.name, &s.uuid, auth::seal(&s.refresh_token)))?;
        *LAST.lock().unwrap() = Some((s.uuid.clone(), s.mc_token.clone(), std::time::Instant::now()));
        Ok(s.mc_token)
    }

    /// Uploads the worlds of an instance after a game (automatic cloud).
    async fn cloud_after(self: &Arc<Self>, id: &str) {
        let Ok(inst) = self.store.get_instance(id) else { return };
        let (app, id) = (self.clone(), id.to_string());
        match self.run_task(format!("Uploading saves: {}", inst.name), |ctx| async move { crate::autocloud::after(&ctx, &app.store, &id).await }).await {
            Ok(r) => {
                if !r.pushed.is_empty() {
                    self.emit("toast", json!({"kind": "ok", "text": format!("Saves uploaded to the cloud: {}", r.pushed.join(", "))}));
                }
                if !r.left.is_empty() {
                    self.emit("sync:hint", json!({"text": format!("These saves need your decision (too big or changed on both sides): {}", r.left.join(", "))}));
                }
            }
            Err(e) if e.is_cancelled() => {}
            Err(e) => {
                lwarn!("Automatic cloud: {}", e.detail());
                self.emit("sync:hint", json!({"text": "The saves could not be uploaded to the cloud. They are safe on this computer – try again in Saves."}));
            }
        }
    }

    /// Silent check for a new launcher version (after startup); the result reaches the UI as the `app:update` event.
    pub async fn update_hint(self: &Arc<Self>) {
        if self.store.load_config().extra.get("checkUpdates").and_then(|v| v.as_bool()) == Some(false) {
            return;
        }
        match crate::selfupdate::fetch_release(&self.quick_ctx()).await {
            Ok(r) if r.info.available => {
                linfo!("A new launcher version is available: {} (current {}).", r.info.latest, r.info.current);
                self.emit("app:update", json!(r.info));
            }
            Ok(_) => ldebug!("The launcher is up to date."),
            Err(e) => ldebug!("Checking for launcher updates failed: {}", e.detail()),
        }
    }

    /// Silent saves check after startup / after a game – hints that something is waiting to be uploaded or downloaded.
    pub async fn sync_reminder(self: &Arc<Self>, after_play: bool) {
        let cfg = self.store.load_config();
        if cfg.github_token.is_empty() || cfg.github_user.is_empty() || self.inner.lock().unwrap().game.is_some() {
            return;
        }
        let _g = self.gate.lock().await;
        let ctx = self.quick_ctx();
        let Ok(st) = sync::status(&ctx, &self.store, false).await else { return };
        let worlds = st["worlds"].as_array().cloned().unwrap_or_default();
        let count = |s: &str| worlds.iter().filter(|w| w["state"].as_str() == Some(s)).count();
        let (push, pull, local_only) = (count("push"), count("pull") + count("remote_only"), count("local_only"));
        let text = if after_play && push + local_only > 0 {
            Some(format!("You have {} unsent changes in your saves – upload them to GitHub to keep playing on another computer.", push + local_only))
        } else if !after_play && pull > 0 {
            Some(format!("Newer saves are waiting on GitHub ({pull}) – download them before playing."))
        } else {
            None
        };
        if let Some(t) = text {
            self.emit("sync:hint", json!({"text": t, "push": push + local_only, "pull": pull}));
        }
    }

    /// On window close: kill the running game.
    pub fn shutdown(&self) {
        let game = self.inner.lock().unwrap().game.clone();
        if let Some((_, pid)) = game {
            crate::proc::kill_tree(pid);
        }
        self.stop_servers();
    }

    /// Lets the player's servers save their worlds and end (when the launcher closes).
    pub fn stop_servers(&self) {
        self.hosted.stop_all(Duration::from_secs(60));
    }
}

/// Failed because of the network or the service – as opposed to a sign-in that was rejected.
pub fn account_unreachable(e: &Error) -> bool {
    match e {
        Error::Net { .. } => true,
        Error::Http { status, .. } => *status >= 500 || *status == 429,
        _ => false,
    }
}

pub fn open_external(url: &str) {
    if let Err(e) = open::that_detached(url) {
        lwarn!("Cannot open the link {url}: {e}");
    }
}

/// Copies an instance folder (without worlds if `with_saves` is false, and without logs/screenshots).
pub fn copy_instance(from: &std::path::Path, to: &std::path::Path, with_saves: bool, cancel: &CancellationToken) -> Result<()> {
    fn rec(src: &std::path::Path, dst: &std::path::Path, rel: &str, with_saves: bool, cancel: &CancellationToken) -> Result<()> {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let e = e?;
            let name = e.file_name().to_string_lossy().to_string();
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let skip = (!with_saves && r == "game/saves") || r == "game/logs" || r == "game/crash-reports" || r == "game/screenshots" || r.ends_with(".tmp") || r.ends_with(".part");
            if skip {
                continue;
            }
            let ft = e.file_type()?;
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                rec(&e.path(), &dst.join(&name), &r, with_saves, cancel)?;
            } else {
                std::fs::copy(e.path(), dst.join(&name))?;
            }
        }
        Ok(())
    }
    rec(from, to, "", with_saves, cancel)
}

/// Last `max` bytes of a file as lossy text (None if unreadable).
fn read_tail(p: &std::path::Path, max: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(max))).ok()?;
    let mut b = Vec::new();
    f.read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

async fn ghauth_start(ctx: &Ctx) -> Result<Value> {
    crate::ghauth::start(ctx).await
}
