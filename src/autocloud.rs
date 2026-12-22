//! Automatic cloud saves: newer worlds are downloaded before a game, changes are uploaded after it. A conflict is never
//! resolved here – the player always decides.
use serde::Serialize;
use serde_json::Value;

use crate::ctx::Ctx;
use crate::error::Result;
use crate::store::{Config, Store};
use crate::sync::{self, PullReq, St};
use crate::{linfo, lwarn};

/// GitHub is not a backup disk: bigger worlds are left for the player to upload by hand, knowingly.
pub const MAX_WORLD: u64 = 1536 * 1024 * 1024;
pub const MAX_CHANGE: u64 = 300 * 1024 * 1024;

pub fn enabled(c: &Config) -> bool {
    c.extra.get("autoCloud").and_then(Value::as_bool).unwrap_or(false) && !c.github_token.is_empty() && !c.github_user.is_empty()
}

#[derive(Serialize, Clone, Debug)]
pub struct Conflict {
    pub key: String,
    pub name: String,
    /// When the world was last saved on each side (ms, 0 = unknown).
    pub local: i64,
    pub remote: i64,
    pub device: String,
}

#[derive(Default, Debug)]
pub struct Before {
    pub pulled: Vec<String>,
    pub conflicts: Vec<Conflict>,
    pub skipped: Vec<String>,
}

/// Before the game: downloads worlds that are newer in the cloud, reports conflicts.
pub async fn before(ctx: &Ctx, store: &Store, inst: &str) -> Result<Before> {
    let mut out = Before::default();
    let worlds = sync::instance_states(&ctx.sub(0.0, 0.3), store, inst).await?;
    let pull: Vec<_> = worlds.iter().filter(|w| matches!(w.state, St::Pull | St::RemoteOnly)).collect();
    let k = pull.len().max(1) as f64;
    for (i, w) in pull.iter().enumerate() {
        if w.pull_bytes > MAX_CHANGE {
            out.skipped.push(w.name.clone());
            continue;
        }
        let c = ctx.sub(0.3 + 0.7 * i as f64 / k, 0.3 + 0.7 * (i + 1) as f64 / k);
        let req = PullReq { key: w.key.clone(), inst_id: Some(inst.into()), copy: false, confirm_overwrite: false, allow_version_mismatch: false, at: None };
        match sync::pull(&c, store, &req).await {
            Ok(_) => out.pulled.push(w.name.clone()),
            Err(e) if e.is_cancelled() => return Err(e),
            Err(e) => {
                lwarn!("Automatic download of “{}” failed: {}", w.name, e.detail());
                out.skipped.push(w.name.clone());
            }
        }
    }
    for w in worlds.iter().filter(|w| w.state == St::Conflict) {
        out.conflicts.push(Conflict { key: w.key.clone(), name: w.name.clone(), local: w.local_mtime, remote: w.meta["time"].as_str().and_then(ms).unwrap_or(0), device: w.meta["device"]["name"].as_str().unwrap_or("").into() });
    }
    Ok(out)
}

fn ms(t: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp_millis())
}

#[derive(Default, Debug)]
pub struct After {
    pub pushed: Vec<String>,
    /// Left for the player: too big or changed on both sides.
    pub left: Vec<String>,
}

/// After the game: uploads changed and new worlds of this instance.
pub async fn after(ctx: &Ctx, store: &Store, inst: &str) -> Result<After> {
    let mut out = After::default();
    let worlds = sync::instance_states(&ctx.sub(0.0, 0.2), store, inst).await?;
    let mut keys = vec![];
    for w in worlds {
        match w.state {
            St::Push | St::LocalOnly if w.local_bytes <= MAX_WORLD && w.push_bytes <= MAX_CHANGE => keys.push(w.key),
            St::Push | St::LocalOnly | St::Conflict => out.left.push(w.name),
            _ => {}
        }
    }
    if !keys.is_empty() {
        let r = sync::push(&ctx.sub(0.2, 1.0), store, &keys, &[]).await?;
        let short = |k: &str| k.split_once('/').map(|x| x.1.to_string()).unwrap_or_else(|| k.to_string());
        out.pushed = r.pushed.iter().map(|k| short(k)).collect();
        out.left.extend(r.skipped.iter().map(|(k, _)| short(k)));
        linfo!("Automatic cloud: {} worlds uploaded, {} left for the player.", out.pushed.len(), out.left.len());
    }
    Ok(out)
}

