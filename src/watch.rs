//! Looks for new versions of the installed modpacks (CurseForge, Modrinth, GitHub and packs from friends) for as long as
//! the launcher is open: after the start, every 15 minutes, when the player comes back to the window and after a game.
//!
//! What was found reaches the interface as events: `pack:state` for every checked instance, and `pack:new` once per new
//! version. The versions already announced are kept in the settings, so a restart does not repeat the message.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::Result;
use crate::store::{Instance, Store};
use crate::{ldebug, linfo, share, updates};

/// How often to look while the launcher is just open.
pub const EVERY: Duration = Duration::from_secs(15 * 60);
/// Coming back to the window does not ask the servers more often than this.
pub const GAP: Duration = Duration::from_secs(5 * 60);
const SEEN: &str = "packSeen";

#[derive(Default)]
pub struct Watch {
    /// Instances for which a newer version is waiting: id → that version.
    waiting: Mutex<HashMap<String, String>>,
    /// From when another look is allowed (None = the first one has not happened yet).
    next: Mutex<Option<Instant>>,
    wake: tokio::sync::Notify,
}

impl Watch {
    pub fn has(&self, id: &str) -> bool {
        self.waiting.lock().unwrap().contains_key(id)
    }
    /// After an update of the instance.
    pub fn forget(&self, id: &str) {
        self.waiting.lock().unwrap().remove(id);
    }
    /// A good moment to look again (does nothing when the last look was a moment ago).
    pub fn nudge(&self) {
        if self.next.lock().unwrap().is_some_and(|t| Instant::now() >= t) {
            self.wake.notify_one();
        }
    }
}

/// What a check of one instance says.
struct Found {
    /// "pack" (a modpack from CurseForge, Modrinth or GitHub) | "friend" (a pack shared by a friend)
    kind: &'static str,
    /// Newer version: its id and the name to show.
    newer: Option<(String, String)>,
    info: Value,
}

/// The version an instance has now: a check that started before an update must not count after it.
fn installed(i: &Instance) -> String {
    format!("{:?}|{:?}|{:?}|{}", i.cf.as_ref().map(|c| c.file_id), i.mr.as_ref().map(|m| &m.version_id), i.gh.as_ref().map(|g| &g.version), i.extra.get("share").unwrap_or(&Value::Null))
}

/// `None` = the instance does not come from a pack.
async fn look(ctx: &Ctx, store: &Store, i: &Instance) -> Result<Option<Found>> {
    if share::followed(i) {
        let d = share::check(ctx, i).await?;
        let newer = (d["available"] == true).then(|| (d["version"].to_string(), d["user"].as_str().unwrap_or("").to_string()));
        return Ok(Some(Found { kind: "friend", newer, info: d }));
    }
    let info = updates::check_pack(ctx, store, &i.id).await?;
    if !info.supported {
        return Ok(None);
    }
    let newer = info.latest.as_ref().filter(|_| info.available).map(|l| (l.id.clone(), l.name.clone()));
    Ok(Some(Found { kind: "pack", newer, info: json!(info) }))
}

impl App {
    /// Runs for as long as the launcher is open.
    pub async fn watch_packs(self: Arc<Self>) {
        loop {
            self.check_packs().await;
            tokio::select! {
                _ = tokio::time::sleep(EVERY) => {}
                _ = self.watch.wake.notified() => {}
            }
        }
    }

    fn playing(&self) -> bool {
        self.inner.lock().unwrap().game.is_some()
    }

    /// One look at all instances, one after another to spare the network. Not during a game: nobody would see the result.
    pub async fn check_packs(self: &Arc<Self>) {
        if self.playing() {
            *self.watch.next.lock().unwrap() = Some(Instant::now());
            return;
        }
        *self.watch.next.lock().unwrap() = Some(Instant::now() + GAP);
        let ctx = self.quick_ctx();
        let list = self.store.list_instances();
        let mut fresh: Vec<Value> = vec![];
        let mut changed = false;
        for i in &list {
            if self.playing() {
                break;
            }
            match look(&ctx, &self.store, i).await {
                Ok(Some(f)) => {
                    let Some(marker) = self.pack_state(i, &f) else { continue };
                    changed |= marker;
                    if let Some((version, name)) = &f.newer {
                        fresh.push(json!({"id": i.id, "name": i.name, "kind": f.kind, "version": version, "label": name}));
                    }
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                Ok(None) => {}
                // no internet or a service that is down is no reason to bother the player: what was known stays
                Err(e) => ldebug!("New version of “{}”: {}", i.name, e.detail()),
            }
        }
        if changed {
            self.emit("instances", self.instances_json());
        }
        fresh.retain(|f| !self.announced(f["id"].as_str().unwrap_or(""), f["version"].as_str().unwrap_or("")));
        if fresh.is_empty() {
            return;
        }
        for f in &fresh {
            linfo!("A new version of the pack in “{}”: {}.", f["name"].as_str().unwrap_or(""), f["label"].as_str().unwrap_or(""));
        }
        self.remember(&fresh.iter().map(|f| (f["id"].as_str().unwrap_or("").to_string(), f["version"].as_str().unwrap_or("").to_string())).collect::<Vec<_>>());
        self.emit("pack:new", Value::Array(fresh));
    }

    /// Notes the result for one instance. `Some(true)` = its marker in the library changes, `None` = the result is out of date.
    fn pack_state(&self, before: &Instance, f: &Found) -> Option<bool> {
        let now = self.store.get_instance(&before.id).ok()?;
        if installed(&now) != installed(before) {
            return None;
        }
        let was = {
            let mut w = self.watch.waiting.lock().unwrap();
            match &f.newer {
                Some((v, _)) => w.insert(before.id.clone(), v.clone()).is_some(),
                None => w.remove(&before.id).is_some(),
            }
        };
        self.emit("pack:state", json!({"id": before.id, "kind": f.kind, "info": f.info}));
        Some(was != f.newer.is_some())
    }

    /// The player asked about one instance (or is looking at it): no separate message is needed for what this finds.
    pub(crate) async fn check_one(self: &Arc<Self>, id: &str, fresh: bool) -> Result<Value> {
        let i = self.store.get_instance(id)?;
        if let Some(g) = i.gh.as_ref().filter(|_| fresh) {
            crate::repo::forget(&g.pack);
        }
        let info = updates::check_pack(&self.quick_ctx(), &self.store, id).await?;
        let newer = info.latest.as_ref().filter(|_| info.available).map(|l| (l.id.clone(), l.name.clone()));
        let f = Found { kind: "pack", newer, info: json!(info) };
        if info.supported {
            if let Some((v, _)) = &f.newer {
                if !self.announced(id, v) {
                    self.remember(&[(id.to_string(), v.clone())]);
                }
            }
            if self.pack_state(&i, &f) == Some(true) {
                self.emit("instances", self.instances_json());
            }
        }
        Ok(f.info)
    }

    fn announced(&self, id: &str, version: &str) -> bool {
        self.store.load_config().extra.get(SEEN).and_then(|m| m.get(id)).and_then(Value::as_str) == Some(version)
    }

    fn remember(&self, new: &[(String, String)]) {
        let have: Vec<String> = self.store.list_instances().into_iter().map(|i| i.id).collect();
        let _ = self.store.update_config(|c| {
            let mut m = c.extra.get(SEEN).and_then(Value::as_object).cloned().unwrap_or_default();
            m.extend(new.iter().map(|(i, v)| (i.clone(), json!(v))));
            m.retain(|i, _| have.contains(i));
            c.extra.insert(SEEN.into(), Value::Object(m));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Coming back to the window looks again only when the last look was long enough ago.
    #[tokio::test]
    async fn nudges_are_limited() {
        let w = Watch::default();
        let woken = || async { tokio::time::timeout(Duration::from_millis(20), w.wake.notified()).await.is_ok() };
        w.nudge();
        assert!(!woken().await, "the first look comes by itself");
        *w.next.lock().unwrap() = Some(Instant::now() + GAP);
        w.nudge();
        assert!(!woken().await, "a moment after a look");
        *w.next.lock().unwrap() = Some(Instant::now());
        w.nudge();
        assert!(woken().await);
    }
}
