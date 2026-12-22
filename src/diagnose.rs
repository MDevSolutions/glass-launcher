//! Connectivity test for the servers the launcher needs: from the launcher (3 IP modes) and from Java.
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::io::AsyncReadExt;

use crate::ctx::Ctx;
use crate::net::Family;
use crate::{lerror, linfo, lwarn};

const NET_TEST_CLASS: &[u8] = include_bytes!("../tools/NetTest.class");

struct Target {
    name: &'static str,
    url: String,
    needs_key: bool,
}

fn targets(ctx: &Ctx) -> Vec<Target> {
    let ep = &ctx.ep;
    vec![
        Target { name: "CurseForge API", url: format!("{}/games/432", ep.curseforge_api), needs_key: true },
        Target { name: "CurseForge CDN", url: ep.cf_cdn.first().map(|u| u.replace("/files", "/")).unwrap_or_default(), needs_key: false },
        Target { name: "Mojang (version manifest)", url: ep.mojang_manifest.clone(), needs_key: false },
        Target { name: "Mojang (assets)", url: ep.resources.clone(), needs_key: false },
        Target { name: "Mojang (libraries)", url: ep.libraries.clone(), needs_key: false },
        Target { name: "Java (Adoptium)", url: "https://api.adoptium.net/v3/info/available_releases".into(), needs_key: false },
        Target { name: "Fabric", url: "https://meta.fabricmc.net/v2/versions/game".into(), needs_key: false },
        Target { name: "Forge", url: "https://maven.minecraftforge.net/".into(), needs_key: false },
        Target { name: "NeoForge", url: ep.neoforge_maven.clone(), needs_key: false },
    ]
}

fn find_java(ctx: &Ctx) -> Option<std::path::PathBuf> {
    let mut dirs: Vec<(u32, std::path::PathBuf)> = std::fs::read_dir(&ctx.paths.runtime)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.strip_prefix("java-").and_then(|v| v.parse::<u32>().ok()).map(|v| (v, e.path()))
        })
        .collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.0));
    dirs.into_iter().map(|(_, p)| p.join("bin").join(if cfg!(windows) { "java.exe" } else { "java" })).find(|p| p.exists())
}

async fn run_java(exe: &std::path::Path, args: &[String]) -> String {
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    crate::proc::configure(&mut cmd);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return e.to_string(),
    };
    let mut out = String::new();
    let (mut so, mut se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let read = async {
        let (mut a, mut b) = (String::new(), String::new());
        let _ = tokio::join!(so.read_to_string(&mut a), se.read_to_string(&mut b));
        a + &b
    };
    match tokio::time::timeout(Duration::from_secs(90), read).await {
        Ok(s) => out.push_str(&s),
        Err(_) => {
            if let Some(pid) = child.id() {
                crate::proc::kill_tree(pid);
            }
        }
    }
    let _ = child.wait().await;
    out
}

async fn java_diagnostics(ctx: &Ctx) -> usize {
    let Some(exe) = find_java(ctx) else {
        linfo!("Java test skipped: Java has not been downloaded yet (it is fetched on the first install).");
        return 0;
    };
    let dir = ctx.paths.tmp.join("tools");
    if std::fs::create_dir_all(&dir).is_err() || std::fs::write(dir.join("NetTest.class"), NET_TEST_CLASS).is_err() {
        lwarn!("Cannot write the Java test tool to {}", dir.display());
        return 0;
    }
    let urls = ["https://maven.neoforged.net/releases/", "https://maven.minecraftforge.net/", "https://libraries.minecraft.net/", "https://piston-data.mojang.com/", "https://resources.download.minecraft.net/"];
    let variants: [(&str, Vec<String>); 3] = [("default", vec![]), ("with system proxy", vec!["-Djava.net.useSystemProxies=true".into()]), ("IPv4 only", vec!["-Djava.net.preferIPv4Stack=true".into()])];
    let mut failed = 0;
    linfo!("--- Network test from Java ({}) ---", exe.display());
    for (label, flags) in variants {
        let mut args = flags;
        args.extend(["-cp".into(), dir.to_string_lossy().to_string(), "NetTest".into()]);
        args.extend(urls.iter().map(|s| s.to_string()));
        for line in run_java(&exe, &args).await.lines().filter(|l| !l.trim().is_empty()) {
            if line.starts_with("FAIL") {
                failed += 1;
                lerror!("✗ Java [{label}] {line}");
            } else {
                linfo!("{} Java [{label}] {line}", if line.starts_with("OK") { "✓" } else { " " });
            }
        }
    }
    failed
}

pub async fn run_diagnostics(ctx: &Ctx, api_key: &str) -> Value {
    linfo!("=== Network diagnostics: start ===");
    let proxies: Vec<&str> = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"].into_iter().filter(|k| std::env::var(k).is_ok() || std::env::var(k.to_lowercase()).is_ok()).collect();
    linfo!("Methods: {}", [Family::Auto, Family::V4, Family::V6].iter().map(|f| f.name()).collect::<Vec<_>>().join(", "));
    linfo!("Proxy variables in the system: {}", if proxies.is_empty() { "none".to_string() } else { proxies.join(", ") });
    let mut results = vec![];
    let mut failed = 0;
    for t in targets(ctx) {
        #[cfg(feature = "pocket")]
        if let Some(r) = {
            let hdr: Vec<(&str, &str)> = if t.needs_key && !api_key.is_empty() { vec![("x-api-key", api_key)] } else { vec![] };
            ctx.http.probe_browser(&t.url, &hdr, Duration::from_secs(20)).await
        } {
            match r {
                Ok(status) => {
                    linfo!("✓ {} [Chromium] HTTP {status}", t.name);
                    results.push(json!({"target": t.name, "impl": "Chromium", "ok": status < 500, "status": status}));
                }
                Err(e) => {
                    failed += 1;
                    lerror!("✗ {} [Chromium]: {e}", t.name);
                    results.push(json!({"target": t.name, "impl": "Chromium", "ok": false, "error": e}));
                }
            }
        }
        for fam in [Family::Auto, Family::V4, Family::V6] {
            let t0 = Instant::now();
            let hdr: Vec<(&str, &str)> = if t.needs_key && !api_key.is_empty() { vec![("x-api-key", api_key)] } else { vec![] };
            let r = ctx.http.probe(fam, &t.url, &hdr, Duration::from_secs(15)).await;
            let ms = t0.elapsed().as_millis() as u64;
            match r {
                Ok(status) => {
                    let ok = status < 500;
                    if !ok {
                        failed += 1;
                    }
                    let hint = if t.needs_key && status == 403 { " (403 = server reachable, but the API key is missing or wrong)" } else { "" };
                    let line = format!("{} {} [{}] HTTP {status}, {ms} ms{hint}", if ok { "✓" } else { "⚠" }, t.name, fam.name());
                    if ok { linfo!("{line}") } else { lwarn!("{line}") }
                    results.push(json!({"target": t.name, "impl": fam.name(), "ok": ok, "status": status, "ms": ms}));
                }
                Err(e) => {
                    failed += 1;
                    lerror!("✗ {} [{}] {ms} ms: {e}", t.name, fam.name());
                    results.push(json!({"target": t.name, "impl": fam.name(), "ok": false, "ms": ms, "error": e}));
                }
            }
        }
    }
    failed += java_diagnostics(ctx).await;
    linfo!("=== Network diagnostics: done (failed attempts: {failed}) ===");
    json!({"results": results, "failed": failed})
}
