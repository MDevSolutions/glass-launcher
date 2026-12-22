//! Plain-language crash diagnosis: rules matched against the game log and the report from `crash-reports/`.
//! Each diagnosis has suggested actions (e.g. raise RAM, disable a mod, repair files) that the UI runs in one click.
use std::fs;
use std::path::Path;

use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::store::Instance;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    /// "ram" | "repair" | "search" | "disable" | "clearJavaArgs" | "openCrash" | "openLogs"
    pub kind: String,
    pub label: String,
    pub arg: Value,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub title: String,
    pub detail: String,
    /// "error" | "warn" | "info"
    pub severity: String,
    pub actions: Vec<Action>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub code: Option<i32>,
    pub findings: Vec<Finding>,
    pub suspects: Vec<String>,
    pub report_file: Option<String>,
    pub tail: Vec<String>,
}

pub struct Env {
    pub ram_mb: u32,
    pub total_ram_mb: u64,
    pub java_major: u32,
    pub mc: String,
    pub loader: Option<String>,
    /// (file name, display name)
    pub mods: Vec<(String, String)>,
    pub custom_java_args: bool,
}

fn act(kind: &str, label: &str, arg: Value) -> Action {
    Action { kind: kind.into(), label: label.into(), arg }
}

fn find(id: &str, title: &str, detail: &str, sev: &str, actions: Vec<Action>) -> Finding {
    Finding { id: id.into(), title: title.into(), detail: detail.into(), severity: sev.into(), actions }
}

/// Recommended RAM (MB) for a given mod count and system memory.
pub fn recommend_ram(mod_count: usize, total_mb: u64) -> u32 {
    let want: u64 = match mod_count {
        0 => 2048,
        1..=30 => 3072,
        31..=80 => 4096,
        81..=150 => 5120,
        151..=250 => 6144,
        _ => 8192,
    };
    // leave at least 35% of memory to the system
    let cap = if total_mb > 0 { (total_mb * 65 / 100).max(2048) } else { 8192 };
    let v = want.min(cap).min(16384);
    ((v + 255) / 512 * 512) as u32
}

fn gb(mb: u32) -> String {
    format!("{:.1}", mb as f64 / 1024.0)
}

fn re(p: &str) -> Regex {
    Regex::new(p).unwrap()
}

/// Matches a mod identifier to a file in the instance (by file name or name).
fn match_mod(env: &Env, id: &str) -> Option<String> {
    let k: String = id.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    if k.len() < 3 {
        return None;
    }
    env.mods
        .iter()
        .find(|(f, n)| {
            let f: String = f.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
            let n: String = n.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
            f.contains(&k) || n == k
        })
        .map(|(f, _)| f.clone())
}

pub fn analyze_text(log: &str, report: &str, code: Option<i32>, env: &Env) -> Report {
    let all = format!("{log}\n{report}");
    let mut out = Report { code, ..Default::default() };
    let mut f: Vec<Finding> = vec![];

    // 1. missing dependency (Fabric/Quilt)
    let mut missing: Vec<(String, String)> = vec![];
    for c in re(r"(?i)Mod '([^']+)' \(([^)]+)\)[^\n]*?requires[^\n]*?'?([a-z0-9_\-\.]+)'?,? which is missing").captures_iter(&all) {
        missing.push((c[1].to_string(), c[3].to_string()));
    }
    // Forge / NeoForge
    for c in re(r"(?i)Mod ID: '([a-z0-9_\-\.]+)'(?:, Requested by: '([^']+)')?").captures_iter(&all) {
        if all.to_lowercase().contains("missing or unsupported mandatory dependencies") {
            missing.push((c.get(2).map(|m| m.as_str().to_string()).unwrap_or_default(), c[1].to_string()));
        }
    }
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        let mut acts = vec![];
        let mut names = vec![];
        let mut deps: Vec<String> = vec![];
        for (by, dep) in missing.iter().take(6) {
            if dep.is_empty() || matches!(dep.as_str(), "minecraft" | "java" | "fabricloader" | "forge" | "neoforge" | "fabric-loader") {
                continue;
            }
            let label = if dep == "fabric-api" || dep == "fabric" { "Fabric API".to_string() } else { dep.clone() };
            names.push(if by.is_empty() { label.clone() } else { format!("{label} (required by: {by})") });
            if !deps.contains(dep) {
                deps.push(dep.clone());
                acts.push(act("search", &format!("Find “{label}”"), json!({"query": label})));
            }
        }
        if !names.is_empty() {
            acts.truncate(2);
            acts.insert(0, act("addDeps", if deps.len() == 1 { "Add the missing mod" } else { "Add the missing mods" }, json!({"deps": deps})));
            f.push(find("missing-dep", "A required mod is missing", &format!("One of your mods needs additional mods that are not in the instance: {}.", names.join(", ")), "error", acts));
        }
    }

    // 2. out of memory
    let oom = all.contains("OutOfMemoryError") || all.contains("Could not reserve enough space") || all.contains("There is insufficient memory") || all.contains("GC overhead limit exceeded");
    if oom {
        let rec = recommend_ram(env.mods.len(), env.total_ram_mb).max(env.ram_mb + 1024).min(if env.total_ram_mb > 0 { (env.total_ram_mb * 75 / 100) as u32 } else { 16384 });
        let acts = if rec > env.ram_mb { vec![act("ram", &format!("Set {} GB of RAM", gb(rec)), json!({"mb": rec}))] } else { vec![] };
        let detail = if rec > env.ram_mb { format!("The game ran out of its allocated memory ({} GB). Raising it to {} GB should help.", gb(env.ram_mb), gb(rec)) } else { "The game ran out of memory and this computer has no more to give. Disable some mods, lower the render distance or close other programs.".to_string() };
        f.push(find("oom", "Not enough RAM", &detail, "error", acts));
    }

    // 3. wrong Java version
    if let Some(c) = re(r"class file version (\d+)\.\d+").captures(&all).filter(|_| all.contains("UnsupportedClassVersionError") || all.contains("more recent version of the Java Runtime")) {
        let need = c[1].parse::<u32>().unwrap_or(0).saturating_sub(44);
        f.push(find("java-version", "A mod needs a newer Java", &format!("One of the files was built for Java {need}, but the game runs on Java {}. Usually it is a mod made for a newer Minecraft version – check that all mods match version {}.", env.java_major, env.mc), "error", vec![act("repair", "Repair files and Java", json!({}))]));
    }

    // 4. duplicate mods
    if let Some(c) = re(r"(?i)(?:duplicate mods? ?(?:found|id)?|Found duplicate mods?)[:\s]*([^\n]*)").captures(&all) {
        let d = c[1].trim().to_string();
        f.push(find("duplicate", "The same mod is added twice", &format!("The mods folder has two copies of the same mod{}. Keep just one.", if d.is_empty() { String::new() } else { format!(" ({})", d.chars().take(120).collect::<String>()) }), "error", vec![act("openMods", "Show mods", json!({}))]));
    }

    // 5. wrong Minecraft/loader version
    if let Some(c) = re(r"(?i)Mod '([^']+)' \(([^)]+)\)[^\n]*?requires[^\n]*?(?:of )?minecraft").captures(&all) {
        let mut acts = vec![];
        if let Some(file) = match_mod(env, &c[2]) {
            acts.push(act("disable", &format!("Disable “{}”", &c[1]), json!({"fileName": file})));
        }
        f.push(find("wrong-mc", "A mod does not match this Minecraft version", &format!("“{}” was built for a different game version than {}. Disable or update it.", &c[1], env.mc), "error", acts));
    }

    // 6. corrupted file
    if all.contains("ZipException") || all.contains("Invalid or corrupt jarfile") || all.contains("zip END header not found") || all.contains("Error opening zip file") {
        f.push(find("corrupt", "Corrupted file", "A game or mod file is corrupted (e.g. an interrupted download). Repair will download it again.", "error", vec![act("repair", "Repair files", json!({}))]));
    }

    // 6b. incompatible mod/library versions (NoSuchMethodError, NoClassDefFoundError…)
    {
        let mut who: Vec<String> = vec![];
        for c in re(r"(?i)(NoSuchMethodError|NoSuchFieldError|NoClassDefFoundError|AbstractMethodError|IncompatibleClassChangeError)[:\s]+([^\n]{0,160})").captures_iter(&all) {
            who.push(format!("{}: {}", &c[1], c[2].trim()));
        }
        who.dedup();
        if !who.is_empty() && !all.contains("OutOfMemoryError") {
            let mut acts = vec![act("openMods", "Show mods", json!({}))];
            acts.push(act("repair", "Repair files", json!({})));
            f.push(find("incompatible", "Mods are incompatible with each other", &format!("A mod uses code that is missing from the installed version of another mod or the game ({}). Updating mods or disabling the most recently added one usually helps.", who[0].chars().take(140).collect::<String>()), "error", acts));
        }
    }

    // 6c. Mixin – an error in a specific mod
    {
        let mut acts = vec![];
        let mut name = String::new();
        if let Some(c) = re(r"(?i)Mixin (?:apply|transformation)[^\n]*?failed[^\n]*?(?:from mod |mod[: ]+|\[)([a-z0-9_\-\.]+)").captures(&all) {
            name = c[1].to_string();
        } else if let Some(c) = re(r"(?i)\.?([a-z0-9_\-]+)\.mixins?\.json[^\n]*?(?:failed|could not|error)").captures(&all) {
            name = c[1].to_string();
        }
        if !name.is_empty() && !matches!(name.as_str(), "minecraft" | "mixin") {
            if let Some(file) = match_mod(env, &name) {
                acts.push(act("disable", &format!("Disable “{name}”"), json!({"fileName": file})));
            }
            f.push(find("mixin", "A mod cannot hook into the game", &format!("The mod “{name}” reported an error while modifying game code (Mixin). It is most often built for a different Minecraft version or conflicts with another mod."), "error", acts));
        }
    }

    // 6d. missing main class
    if all.contains("Could not find or load main class") || all.contains("Error: Unable to access jarfile") {
        f.push(find("main-class", "The game cannot start", "Client or loader files are missing – the installation is incomplete. Repair will download them again.", "error", vec![act("repair", "Repair files", json!({}))]));
    }

    // 7. graphics
    if all.contains("GLFW error") || all.contains("Pixel format not accelerated") || all.contains("OpenGL") && all.contains("driver") && all.contains("not appear to support") {
        f.push(find("gpu", "Graphics driver problem", "The game could not start graphics. Update your graphics drivers (NVIDIA / AMD / Intel) or try disabling shaders.", "error", vec![]));
    }

    // 8. bad Java arguments
    if (all.contains("Unrecognized VM option") || all.contains("Error: Could not create the Java Virtual Machine") || all.contains("Invalid maximum heap size")) && env.custom_java_args {
        f.push(find("jvm-args", "Invalid Java arguments", "The instance has custom JVM arguments this Java does not understand. Removing them restores the defaults.", "error", vec![act("clearJavaArgs", "Remove custom arguments", json!({}))]));
    }

    // 9. suspect mods from the report
    let mut suspects: Vec<String> = vec![];
    if let Some(c) = re(r"(?m)^\s*Suspected Mods?:\s*(.+)$").captures(report) {
        let line = c[1].trim().to_string();
        if !line.eq_ignore_ascii_case("none") && !line.eq_ignore_ascii_case("unknown") && !line.starts_with("None") {
            for part in line.split("), ") {
                let part = part.trim_end_matches(')').trim();
                if let Some((n, id)) = part.rsplit_once(" (") {
                    suspects.push(format!("{} ({})", n.trim(), id.trim()));
                } else if !part.is_empty() {
                    suspects.push(part.to_string());
                }
            }
        }
    }
    for c in re(r"(?m)^\s*Mod File:\s*(.+\.jar)").captures_iter(report) {
        let n = Path::new(c[1].trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !n.is_empty() && !suspects.contains(&n) {
            suspects.push(n);
        }
    }
    suspects.truncate(6);
    let have_cause = !f.is_empty();
    if !suspects.is_empty() {
        let mut acts = vec![];
        for s in &suspects {
            let id = s.rsplit_once('(').map(|(_, i)| i.trim_end_matches(')').to_string()).unwrap_or_else(|| s.clone());
            if let Some(file) = match_mod(env, &id).or_else(|| match_mod(env, s)) {
                acts.push(act("disable", &format!("Disable “{}”", s.split(" (").next().unwrap_or(s)), json!({"fileName": file})));
            }
        }
        acts.truncate(3);
        f.push(find("suspects", "Likely cause of the crash", &format!("The crash report points to: {}. Disabling the mod usually lets the game start – you can always turn it back on.", suspects.join(", ")), if have_cause { "warn" } else { "error" }, acts));
    }

    // 10. nothing matches
    if f.is_empty() && code.map(|c| c != 0).unwrap_or(false) {
        f.push(find("unknown", "The game closed with an error", "No specific cause was recognised. Check the log, and if it keeps happening, restore the latest instance snapshot or disable recently added mods.", "warn", vec![act("openLogs", "Open logs", json!({}))]));
    }
    if !report.is_empty() {
        f.push(find("report", "Crash report", "The game saved a full crash report – useful if you ask the mod author for help.", "info", vec![act("openCrash", "Open report", json!({}))]));
    }
    out.findings = f;
    out.suspects = suspects;
    out
}

fn tail_lines(p: &Path, n: usize) -> Vec<String> {
    let Ok(t) = fs::read(p) else { return vec![] };
    let t = String::from_utf8_lossy(&t[t.len().saturating_sub(300_000)..]).to_string();
    let v: Vec<&str> = t.lines().collect();
    v[v.len().saturating_sub(n)..].iter().map(|s| s.to_string()).collect()
}

/// Reads the log and the newest report (not older than `since_ms`) and analyses them.
pub fn analyze(ctx: &Ctx, inst: &Instance, code: Option<i32>, since_ms: i64) -> Report {
    let game = ctx.paths.game_dir(&inst.id);
    let log_tail = tail_lines(&game.join("logs").join("latest.log"), 800);
    let mut report_text = String::new();
    let mut report_file = None;
    if let Ok(rd) = fs::read_dir(game.join("crash-reports")) {
        let mut best: Option<(i64, std::path::PathBuf)> = None;
        for e in rd.flatten() {
            let m = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
            if m >= since_ms.saturating_sub(5000) && best.as_ref().map(|b| m > b.0).unwrap_or(true) {
                best = Some((m, e.path()));
            }
        }
        if let Some((_, p)) = best {
            report_text = fs::read(&p).map(|b| String::from_utf8_lossy(&b[..b.len().min(400_000)]).to_string()).unwrap_or_default();
            report_file = p.file_name().map(|n| n.to_string_lossy().to_string());
        }
    }
    let rows = crate::mods::list(ctx, &inst.id);
    let env = Env {
        ram_mb: inst.ram.unwrap_or(4096),
        total_ram_mb: crate::app::total_ram_mb(),
        java_major: inst.java_major,
        mc: inst.mc_version.clone(),
        loader: inst.loader.as_ref().map(|l| l.kind.clone()),
        mods: rows.iter().filter(|r| r.folder == "mods").map(|r| (r.file_name.clone(), r.name.clone())).collect(),
        custom_java_args: !inst.java_args.trim().is_empty(),
    };
    let mut r = analyze_text(&log_tail.join("\n"), &report_text, code, &env);
    // going back to the last working set of mods helps when nothing more precise is known
    if let Some(s) = crate::snapshot::list(ctx, &inst.id).first() {
        for f in r.findings.iter_mut().filter(|f| ["unknown", "suspects", "incompatible", "mixin"].contains(&f.id.as_str()) && f.actions.len() < 4) {
            f.actions.push(act("restore", "Go back to the last snapshot", json!({"snapshot": s.id})));
        }
    }
    r.report_file = report_file;
    let n = log_tail.len();
    r.tail = log_tail[n.saturating_sub(40)..].to_vec();
    r
}
