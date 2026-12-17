//! Loadery modów: Fabric/Quilt (profil JSON) oraz Forge/NeoForge (instalator .jar).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use regex::Regex;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::files::{sync_files, FileSpec, Mode, Verifier};
use crate::net::DlOpts;
use crate::{ldebug, linfo, lwarn};

pub fn parse_loader_id(id: &str) -> Result<(String, String)> {
    let Some((t, v)) = id.split_once('-') else {
        return Err(Error::msg(format!("Nieznany format loadera: {id}")));
    };
    let t = t.to_lowercase();
    if !["forge", "neoforge", "fabric", "quilt"].contains(&t.as_str()) {
        return Err(Error::msg(format!("Nieobsługiwany loader modów: {t}")));
    }
    Ok((t, v.to_string()))
}

pub fn find_installed_forge(ctx: &Ctx, ty: &str, mc: &str, version: &str) -> Option<String> {
    for e in std::fs::read_dir(&ctx.paths.versions).ok()?.flatten() {
        let v = e.file_name().to_string_lossy().to_string();
        let low = v.to_lowercase();
        if (ty == "neoforge") != low.contains("neoforge") || !low.contains("forge") || !v.ends_with(version) {
            continue;
        }
        if ty == "forge" && !v.starts_with(mc) {
            continue;
        }
        if ctx.paths.versions.join(&v).join(format!("{v}.json")).exists() {
            return Some(v);
        }
    }
    None
}

async fn install_profile_loader(ctx: &Ctx, ty: &str, mc: &str, version: &str) -> Result<String> {
    let tpl = if ty == "fabric" { &ctx.ep.fabric_profile } else { &ctx.ep.quilt_profile };
    let url = tpl.replace("{mc}", mc).replace("{loader}", version);
    let json = match ctx.http.get_json(ctx, &url, &[]).await {
        Ok(j) => j,
        Err(Error::Http { status: 404, .. }) => {
            return Err(Error::msg(format!("{} {version} nie obsługuje Minecrafta {mc}.", if ty == "fabric" { "Fabric" } else { "Quilt" })));
        }
        Err(e) => return Err(e),
    };
    let id = json["id"].as_str().ok_or_else(|| Error::msg("Profil loadera nie zawiera identyfikatora."))?.to_string();
    let dir = ctx.paths.versions.join(&id);
    tokio::fs::create_dir_all(&dir).await?;
    tokio::fs::write(dir.join(format!("{id}.json")), serde_json::to_vec(&json)?).await?;
    Ok(id)
}

/// Biblioteki instalatora pobieramy sami (stosem sieciowym launchera), by Java nie musiała łączyć się z siecią.
async fn prefetch_installer_libs(ctx: &Ctx, v: &Arc<Verifier>, installer: &Path) -> Result<()> {
    let (inst, cancel) = (installer.to_path_buf(), ctx.cancel.clone());
    let docs: Vec<Value> = tokio::task::spawn_blocking(move || -> Result<Vec<Value>> {
        let _ = &cancel;
        let mut out = vec![];
        for n in ["install_profile.json", "version.json"] {
            if let Some(b) = crate::zipx::read_entry(&inst, n)? {
                let t = String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string();
                if let Ok(j) = serde_json::from_str::<Value>(&t) {
                    out.push(j);
                }
            }
        }
        Ok(out)
    })
    .await??;
    let mut libs: BTreeMap<String, FileSpec> = BTreeMap::new();
    for j in &docs {
        for l in j["libraries"].as_array().into_iter().flatten().chain(j["versionInfo"]["libraries"].as_array().into_iter().flatten()) {
            let a = &l["downloads"]["artifact"];
            if let (Some(url), Some(p)) = (a["url"].as_str().filter(|u| !u.is_empty()), a["path"].as_str()) {
                libs.insert(
                    p.to_string(),
                    FileSpec { path: ctx.paths.libraries.join(p.replace('/', std::path::MAIN_SEPARATOR_STR)), urls: vec![url.to_string()], sha1: a["sha1"].as_str().map(String::from), size: a["size"].as_u64() },
                );
            }
        }
    }
    linfo!("Biblioteki instalatora: {} plików – sprawdzam i pobieram przez launcher.", libs.len());
    // niepowodzenie pojedynczej biblioteki nie jest tu fatalne – instalator spróbuje sam
    match sync_files(ctx, v, libs.into_values().collect(), Mode::Fast, "biblioteki loadera", false, 8).await {
        Ok(st) => {
            for f in st.failed {
                lwarn!("Nie udało się pobrać {} ({}) – spróbuje instalator.", f.name, f.reason);
            }
            Ok(())
        }
        Err(e) if e.is_cancelled() => Err(e),
        Err(e) => {
            lwarn!("Prefetch bibliotek instalatora: {}", e.detail());
            Ok(())
        }
    }
}

async fn run_installer(ctx: &Ctx, java: &Path, args: &[String], cwd: &Path) -> Result<()> {
    let net_fail = Regex::new(r"Connect timed out|Read timed out|UnknownHostException|ConnectException|No route to host|Network is unreachable").unwrap();
    let dl_re = Regex::new(r"Downloading library from (\S+)").unwrap();
    let existing = std::env::var("JAVA_TOOL_OPTIONS").unwrap_or_default();
    let opts = format!("-Djava.net.useSystemProxies=true {existing}").trim().to_string();
    let mut cmd = tokio::process::Command::new(java);
    cmd.args(args).current_dir(cwd).env("JAVA_TOOL_OPTIONS", opts).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::proc::configure(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| Error::msg(format!("Nie można uruchomić Javy ({}): {e}", java.display())))?;
    let pid = child.id().unwrap_or(0);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    for s in [child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>)].into_iter().flatten() {
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);
    let mut tail: Vec<String> = vec![];
    let (mut fails, mut last_url, mut lines_n) = (0, String::new(), 0u32);
    loop {
        tokio::select! {
            _ = ctx.cancel.cancelled() => {
                crate::proc::kill_tree(pid);
                let _ = child.wait().await;
                return Err(Error::Cancelled);
            }
            line = rx.recv() => {
                let Some(line) = line else { break };
                if line.trim().is_empty() { continue; }
                tail.push(line.clone());
                if tail.len() > 40 { tail.remove(0); }
                if let Some(m) = dl_re.captures(&line) { last_url = m[1].to_string(); }
                if line.trim_start().starts_with("at ") || line.starts_with("Caused by:") { ldebug!("[installer] {line}"); } else { linfo!("[installer] {line}"); }
                lines_n += 1;
                let short: String = line.chars().take(70).collect();
                ctx.report((0.0 + lines_n as f64 / 600.0).min(0.95), &short);
                if net_fail.is_match(&line) {
                    fails += 1;
                    if fails >= 3 {
                        crate::proc::kill_tree(pid);
                        let _ = child.wait().await;
                        let host = crate::error::host_of(&last_url);
                        let host = if host.is_empty() { "serwerem bibliotek".to_string() } else { host };
                        return Err(Error::msg(format!("Java (instalator loadera) nie może połączyć się z {host}. Launcher łączy się z internetem poprawnie, więc blokowany jest sam plik java.exe: sprawdź Zaporę Windows / antywirus (zezwól na {}), VPN lub proxy. Uruchom Ustawienia → Diagnostyka → „Test połączenia z serwerami” (sekcja Java).", java.display())));
                    }
                }
            }
        }
    }
    let st = child.wait().await?;
    ctx.check()?;
    if st.success() {
        Ok(())
    } else {
        Err(Error::msg(format!("Instalator loadera zakończył się błędem (kod {}).\n{}", st.code().unwrap_or(-1), tail.iter().rev().take(8).rev().cloned().collect::<Vec<_>>().join("\n"))))
    }
}

fn installer_urls(ctx: &Ctx, ty: &str, mc: &str, version: &str) -> Vec<String> {
    if ty == "forge" {
        let b = &ctx.ep.forge_maven;
        let a = format!("{mc}-{version}");
        vec![format!("{b}{a}/forge-{a}-installer.jar"), format!("{b}{a}-{mc}/forge-{a}-{mc}-installer.jar")]
    } else if mc == "1.20.1" && version.starts_with("47.") {
        vec![format!("{}net/neoforged/forge/{mc}-{version}/forge-{mc}-{version}-installer.jar", ctx.ep.neoforge_maven)]
    } else {
        vec![format!("{}net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar", ctx.ep.neoforge_maven)]
    }
}

/// `force` – uruchom instalator także wtedy, gdy wersja jest już zarejestrowana (naprawa plików generowanych).
async fn install_forge_like(ctx: &Ctx, v: &Arc<Verifier>, ty: &str, mc: &str, version: &str, java: &Path, force: bool) -> Result<String> {
    if !force {
        if let Some(id) = find_installed_forge(ctx, ty, mc, version) {
            linfo!("Loader {ty} {version} już zainstalowany ({id}).");
            return Ok(id);
        }
    }
    let name = if ty == "forge" { "Forge" } else { "NeoForge" };
    let installer = ctx.paths.cache.join(format!("{ty}-{mc}-{version}-installer.jar"));
    linfo!("Pobieranie instalatora {ty} {version} dla Minecrafta {mc}…");
    ctx.report(0.0, &format!("Pobieranie instalatora {name}…"));
    let c2 = ctx.clone();
    let dl = DlOpts { retries: 3, on_progress: Some(Arc::new(move |d, t| c2.report(if t > 0 { d as f64 / t as f64 * 0.2 } else { 0.1 }, "Pobieranie instalatora loadera…"))), ..Default::default() };
    let urls = installer_urls(ctx, ty, mc, version);
    if let Err(e) = ctx.http.download_any(ctx, &urls, &installer, &dl).await {
        if e.is_cancelled() {
            return Err(e);
        }
        return Err(Error::msg(format!("Nie udało się pobrać instalatora {ty} {version} dla {mc}: {}", e.detail())));
    }
    ctx.check()?;
    let profiles = ctx.paths.minecraft.join("launcher_profiles.json");
    if !profiles.exists() {
        tokio::fs::write(&profiles, br#"{"profiles":{},"version":3}"#).await?;
    }
    prefetch_installer_libs(&ctx.sub(0.2, 0.45), v, &installer).await?;
    ctx.check()?;
    let before: std::collections::HashSet<String> = std::fs::read_dir(&ctx.paths.versions)?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    let args = vec!["-jar".to_string(), installer.to_string_lossy().to_string(), "--installClient".to_string(), ctx.paths.minecraft.to_string_lossy().to_string()];
    linfo!("Uruchamianie instalatora: {} -jar {} --installClient {}", java.display(), installer.display(), ctx.paths.minecraft.display());
    ctx.report(0.45, "Instalowanie loadera (to może potrwać kilka minut)…");
    run_installer(&ctx.sub(0.45, 0.95), java, &args, &ctx.paths.minecraft).await?;
    let created: Vec<String> = std::fs::read_dir(&ctx.paths.versions)?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| !before.contains(n)).collect();
    let id = created.into_iter().find(|n| n.to_lowercase().contains("forge")).or_else(|| find_installed_forge(ctx, ty, mc, version));
    let Some(id) = id else {
        return Err(Error::msg("Instalator zakończył pracę, ale nie znaleziono zainstalowanej wersji loadera."));
    };
    linfo!("Loader zainstalowany jako {id}.");
    let _ = tokio::fs::remove_file(&installer).await;
    ctx.report(1.0, "Loader zainstalowany");
    Ok(id)
}

/// Zwraca identyfikator wersji do uruchomienia (np. "fabric-loader-0.15.11-1.20.1").
pub async fn install_loader(ctx: &Ctx, v: &Arc<Verifier>, ty: &str, version: &str, mc: &str, java: &Path, force: bool) -> Result<String> {
    if ty == "fabric" || ty == "quilt" {
        ctx.report(0.3, "Pobieranie profilu loadera…");
        linfo!("Instalacja loadera {ty} {version} dla {mc}…");
        let id = install_profile_loader(ctx, ty, mc, version).await?;
        linfo!("Loader zainstalowany jako {id}.");
        ctx.report(1.0, "Loader gotowy");
        return Ok(id);
    }
    install_forge_like(ctx, v, ty, mc, version, java, force).await
}

#[allow(dead_code)]
fn _unused(_: PathBuf) {}
