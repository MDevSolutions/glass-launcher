//! One-click help: adding missing mods after a crash, a crash report without personal data, and performance mods.
use regex::Regex;
use serde_json::{json, Value};

use crate::crash::Report;
use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::modpack::{self, PackFailure};
use crate::mods::{self, AddReq};
use crate::store::{Config, Instance, Store};
use crate::{linfo, lwarn, modrinth, providers, snapshot};

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Identifiers used inside mods that differ from the name of the project.
fn alias(dep: &str) -> &str {
    match dep {
        "fabric" | "fabric-api-base" => "fabric-api",
        "cloth-config2" | "cloth_config" => "cloth-config",
        "fabric-language-kotlin" => "fabric-language-kotlin",
        "kotlinforforge" => "kotlin-for-forge",
        "owo" => "owo-lib",
        "architectury" => "architectury-api",
        "puzzleslib" => "puzzles-lib",
        "forgeconfigapiport" => "forge-config-api-port",
        "trinkets" => "trinkets",
        "yet_another_config_lib_v3" | "yet_another_config_lib" => "yacl",
        "midnightlib" => "midnightlib",
        "playeranimator" | "player-animator" => "playeranimator",
        "azurelib" => "azurelib",
        "resourcefullib" => "resourceful-lib",
        "supermartijn642corelib" => "supermartijn642s-core-lib",
        "supermartijn642configlib" => "supermartijn642s-config-lib",
        d => d,
    }
}

/// The Modrinth project of a missing mod – only when the name really matches: a similar mod would be a guess.
async fn project_of(ctx: &Ctx, inst: &Instance, dep: &str) -> Option<(String, String)> {
    let want = alias(dep);
    if want.len() < 2 || !want.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        return None;
    }
    for slug in [want.to_string(), want.replace('_', "-")] {
        if let Ok(c) = modrinth::project(ctx, &slug).await {
            if c.kind == "mod" {
                return Some((c.id, c.name));
            }
        }
    }
    let loader = inst.loader.as_ref().map(|l| l.kind.as_str());
    let (l, _) = modrinth::search(ctx, "mod", &want.replace(['_', '-'], " "), 0, 10, Some(&inst.mc_version), loader, "relevance").await.ok()?;
    let k = norm(want);
    l.into_iter().find(|c| norm(&c.slug) == k || norm(&c.name) == k).map(|c| (c.id, c.name))
}

#[derive(Default)]
pub struct Added {
    pub added: Vec<String>,
    /// Mods that could not be recognised with certainty.
    pub unknown: Vec<String>,
    pub failures: Vec<PackFailure>,
}

pub async fn add_missing(ctx: &Ctx, store: &Store, id: &str, deps: &[String]) -> Result<Added> {
    let inst = store.get_instance(id)?;
    let mut r = Added::default();
    let n = deps.len().clamp(1, 12);
    for (i, d) in deps.iter().take(12).enumerate() {
        ctx.check()?;
        let c = ctx.sub(i as f64 / n as f64, (i + 1) as f64 / n as f64);
        let Some((pid, name)) = project_of(ctx, &inst, d).await else {
            r.unknown.push(d.clone());
            continue;
        };
        match mods::add(&c, store, id, &AddReq { source: "modrinth".into(), kind: "mod".into(), project_id: pid, version_id: None }).await {
            Ok(a) => {
                r.added.extend(a.added);
                r.failures.extend(a.failures);
            }
            Err(e) if e.is_cancelled() => return Err(e),
            Err(e) => {
                lwarn!("Could not add {name}: {}", e.detail());
                r.unknown.push(d.clone());
            }
        }
    }
    linfo!("Missing mods for “{}”: added {}, not found {}.", inst.name, r.added.join(", "), r.unknown.join(", "));
    Ok(r)
}

// ───────────────────────── report for a friend or a mod author ─────────────────────────

/// Removes what says who the player is: names, folders of the system account, addresses, sessions.
pub fn anonymous(text: &str, names: &[String]) -> String {
    let mut t = text.to_string();
    for (re, to) in [
        (r"eyJ[A-Za-z0-9_\-]{10,}(?:\.[A-Za-z0-9_\-]+)*", "<token>"),
        (r"(?i)(--accessToken[ ,=]+)\S+", "${1}<token>"),
        (r"(?i)([a-z]:[\\/]+users[\\/]+)[^\\/\r\n:]+", "${1}<user>"),
        (r"((?:/home|/Users)/)[^/\s:]+", "${1}<user>"),
        (r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}\b", "<e-mail>"),
        (r"(?i)\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b", "<uuid>"),
        // an address, not a version: those rarely have four parts, and "47.2.0.1-beta" goes on with a dash
        (r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)(?::\d{2,5})?\b", "<address>"),
    ] {
        t = Regex::new(re).unwrap().replace_all(&t, to).into_owned();
    }
    let mut names: Vec<&String> = names.iter().filter(|n| n.chars().count() >= 3 && !["player", "user", "admin", "minecraft", "steve", "alex"].contains(&n.to_lowercase().as_str())).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for n in names {
        t = Regex::new(&format!(r"(?i)(^|[^\p{{L}}\d_]){}($|[^\p{{L}}\d_])", regex::escape(n))).map(|re| {
            // neighbours share a separator, so one pass can miss every second one
            let once = re.replace_all(&t, "${1}<player>${2}").into_owned();
            re.replace_all(&once, "${1}<player>${2}").into_owned()
        }).unwrap_or(t);
    }
    t
}

pub fn personal_names(c: &Config) -> Vec<String> {
    let mut v = c.nicks.clone();
    v.extend([c.account.name.clone(), c.ms_profile.name.clone(), c.github_user.clone(), c.device_name.clone()]);
    v.extend(crate::accounts::list(c).into_iter().map(|a| a.name));
    v.extend(["USERNAME", "USER", "COMPUTERNAME"].iter().filter_map(|k| std::env::var(k).ok()));
    v
}

/// The whole crash as text, ready to paste.
pub fn report_text(ctx: &Ctx, inst: &Instance, r: &Report, c: &Config) -> String {
    let mut t = format!("Glass Launcher {} – crash report\n", env!("CARGO_PKG_VERSION"));
    t += &format!("Minecraft {}, {}, Java {}, {} MB of memory (computer: {} MB), exit code {}\n", inst.mc_version, inst.loader.as_ref().map(|l| format!("{} {}", l.kind, l.version)).unwrap_or_else(|| "no loader".into()), inst.java_major, inst.ram.unwrap_or(c.ram), crate::app::total_ram_mb(), r.code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()));
    if !inst.pack_name.is_empty() {
        t += &format!("Pack: {} {}\n", inst.pack_name, inst.pack_version);
    }
    t += "\n== What the launcher found ==\n";
    for f in &r.findings {
        t += &format!("- {}: {}\n", f.title, f.detail);
    }
    let rows = mods::list(ctx, &inst.id);
    let l: Vec<_> = rows.iter().filter(|r| r.folder == "mods").collect();
    t += &format!("\n== Mods ({}) ==\n", l.len());
    for m in l {
        t += &format!("{}{}\n", m.file_name, if m.enabled { "" } else { " (off)" });
    }
    if let Some(f) = &r.report_file {
        if let Ok(b) = std::fs::read(ctx.paths.game_dir(&inst.id).join("crash-reports").join(f)) {
            let b = String::from_utf8_lossy(&b).to_string();
            t += &format!("\n== {f} ==\n{}\n", b.lines().take(150).collect::<Vec<_>>().join("\n"));
        }
    }
    t += &format!("\n== End of the log ==\n{}\n", r.tail.join("\n"));
    anonymous(&t, &personal_names(c))
}

// ───────────────────────── more FPS ─────────────────────────

/// Projects that do the same thing (the first with a version for this game is taken), and what it is for.
const FPS: [(&[&str], &str); 6] = [
    (&["sodium", "embeddium"], "Draws the world much faster"),
    (&["lithium"], "Faster game logic (animals, blocks, chunks)"),
    (&["ferrite-core"], "Uses less memory"),
    (&["entityculling"], "Does not draw what you cannot see"),
    (&["immediatelyfast"], "Faster interface, text and particles"),
    (&["modernfix"], "Quicker start and less memory"),
];
/// Other mods that replace how the world is drawn. Two of them at once do not start.
const RENDERERS: [&str; 7] = ["sodium", "embeddium", "rubidium", "optifine", "optifabric", "vulkanmod", "canvas"];

fn clash(files: &[String], names: &[&str]) -> Option<String> {
    files.iter().find(|f| names.iter().any(|n| f.starts_with(&norm(n)))).cloned()
}

/// Performance mods for an instance: which it has, which can be added.
pub async fn fps_plan(ctx: &Ctx, store: &Store, id: &str) -> Result<Vec<Value>> {
    let inst = store.get_instance(id)?;
    let loader = inst.loader.as_ref().map(|l| l.kind.clone()).ok_or_else(|| Error::msg("Performance mods need a mod loader. Choose “Change Minecraft or loader version…” in the menu of this instance and add Fabric – your worlds stay."))?;
    let files: Vec<String> = mods::list(ctx, id).iter().filter(|r| r.folder == "mods").map(|r| norm(&r.file_name)).collect();
    let mut out = vec![];
    for (slugs, what) in FPS {
        ctx.check()?;
        let group: &[&str] = if slugs[0] == "sodium" { &RENDERERS } else { slugs };
        if clash(&files, group).is_some() {
            out.push(json!({"slug": slugs[0], "name": title(slugs[0]), "what": what, "state": "have"}));
            continue;
        }
        let mut row = json!({"slug": slugs[0], "name": title(slugs[0]), "what": what, "state": "none"});
        for s in slugs {
            let l = providers::versions(ctx, "", "modrinth", "mod", s, Some(&inst.mc_version), Some(&loader)).await?;
            if let Some(v) = providers::pick_best(&l) {
                row = json!({"slug": s, "name": title(s), "what": what, "state": "add", "version": v.name, "size": v.size});
                break;
            }
        }
        out.push(row);
    }
    Ok(out)
}

fn title(slug: &str) -> &'static str {
    match slug {
        "sodium" => "Sodium",
        "embeddium" => "Embeddium",
        "lithium" => "Lithium",
        "ferrite-core" => "FerriteCore",
        "entityculling" => "Entity Culling",
        "immediatelyfast" => "ImmediatelyFast",
        _ => "ModernFix",
    }
}

/// Adds the chosen performance mods, with a snapshot first.
pub async fn fps_apply(ctx: &Ctx, store: &Store, id: &str, slugs: &[String]) -> Result<Added> {
    store.get_instance(id)?;
    let known: Vec<&String> = slugs.iter().filter(|s| FPS.iter().any(|f| f.0.contains(&s.as_str()))).collect();
    if known.is_empty() {
        return Err(Error::msg("Choose at least one mod."));
    }
    let (c, i) = (ctx.sub(0.0, 0.2), id.to_string());
    tokio::task::spawn_blocking(move || snapshot::create_blocking(&c, &i, "Before performance mods", false)).await??;
    let mut r = Added::default();
    let before = modpack::load_lock(ctx, id).unwrap_or_default().len();
    for (k, s) in known.iter().enumerate() {
        let c = ctx.sub(0.2 + 0.8 * k as f64 / known.len() as f64, 0.2 + 0.8 * (k + 1) as f64 / known.len() as f64);
        match mods::add(&c, store, id, &AddReq { source: "modrinth".into(), kind: "mod".into(), project_id: s.to_string(), version_id: None }).await {
            Ok(a) => {
                r.added.extend(a.added);
                r.failures.extend(a.failures);
            }
            Err(e) if e.is_cancelled() => return Err(e),
            Err(e) => {
                lwarn!("{s}: {}", e.detail());
                r.unknown.push(title(s).into());
            }
        }
    }
    linfo!("Performance mods: {} ({before} files before).", r.added.join(", "));
    Ok(r)
}
