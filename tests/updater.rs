//! Samoaktualizacja launchera: wykrywanie wersji, weryfikacja sumy, bezpieczna podmiana plików i cofanie.
use std::io::{Cursor, Write};
use std::sync::Arc;

use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::selfupdate::{self, parse_version};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, d) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(d).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

#[derive(Clone, Copy)]
enum Mode {
    Good,
    BadDigest,
    NoDigest,
    Sidecar,
    Old,
    NoExe,
    NotPe,
}

fn server(mode: Mode) -> String {
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", srv.server_addr().to_ip().unwrap().port());
    let b = base.clone();
    let pkg = match mode {
        Mode::NoExe => zip_bytes(&[("GlassLauncher/README.txt", b"x")]),
        Mode::NotPe => zip_bytes(&[("GlassLauncher/GlassLauncher.exe", b"ELF-not-windows")]),
        _ => zip_bytes(&[("GlassLauncher/GlassLauncher.exe", b"MZ-NEW-VERSION"), ("GlassLauncher/WebView2Loader.dll", b"DLL-NEW"), ("GlassLauncher/CZYTAJ.txt", b"nowe info")]),
    };
    let good = sha(&pkg);
    std::thread::spawn(move || {
        for req in srv.incoming_requests() {
            let path = req.url().split('?').next().unwrap().to_string();
            let tag = if matches!(mode, Mode::Old) { "v0.0.1" } else { "v99.1.0" };
            let digest = match mode {
                Mode::BadDigest => Some(format!("sha256:{}", "0".repeat(64))),
                Mode::NoDigest | Mode::Sidecar => None,
                _ => Some(format!("sha256:{good}")),
            };
            let mut assets = vec![json!({"name": "GlassLauncher-win-x64.zip", "browser_download_url": format!("{b}/dl/GlassLauncher-win-x64.zip"), "size": pkg.len(), "digest": digest})];
            if matches!(mode, Mode::Sidecar) {
                assets.push(json!({"name": "GlassLauncher-win-x64.zip.sha256", "browser_download_url": format!("{b}/dl/sum.sha256"), "size": 80}));
            }
            let body: Option<Vec<u8>> = match path.as_str() {
                "/repos/MDevSolutions/glass-launcher/releases/latest" => Some(serde_json::to_vec(&json!({"tag_name": tag, "body": "## Co nowego\n- szybciej", "html_url": "https://github.com/MDevSolutions/glass-launcher/releases/tag/x", "assets": assets})).unwrap()),
                "/dl/GlassLauncher-win-x64.zip" => Some(pkg.clone()),
                "/dl/sum.sha256" => Some(format!("{good}  GlassLauncher-win-x64.zip\n").into_bytes()),
                _ => None,
            };
            let _ = match body {
                Some(d) => req.respond(tiny_http::Response::from_data(d)),
                None => req.respond(tiny_http::Response::from_data(b"{}".to_vec()).with_status_code(404)),
            };
        }
    });
    base
}

fn ctx(base: &str) -> (Ctx, tempfile::TempDir) {
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    std::env::set_var("no_proxy", "127.0.0.1,localhost");
    let root = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(root.path()));
    paths.ensure().unwrap();
    let ep = Endpoints { github_api: base.to_string(), update_download_prefix: format!("{base}/dl/"), ..Endpoints::default() };
    (Ctx::new(paths, Arc::new(Http::new(None).unwrap()), Arc::new(ep), Progress::noop(), CancellationToken::new()), root)
}

fn install_dir() -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("GlassLauncher.exe"), b"MZ-OLD-VERSION").unwrap();
    std::fs::write(d.path().join("WebView2Loader.dll"), b"DLL-OLD").unwrap();
    std::fs::create_dir_all(d.path().join("data")).unwrap();
    std::fs::write(d.path().join("data/config.json"), b"{\"moje\":1}").unwrap();
    let exe = d.path().join("GlassLauncher.exe");
    (d, exe)
}

#[test]
fn version_parsing() {
    assert_eq!(parse_version("v2.5.0"), Some((2, 5, 0)));
    assert_eq!(parse_version("2.10"), Some((2, 10, 0)));
    assert!(parse_version("v2.5.0-beta.1").is_none() && parse_version("abc").is_none() && parse_version("1.2.3.4").is_none());
    assert!(parse_version("v2.10.0") > parse_version("v2.9.9"));
}

#[tokio::test(flavor = "multi_thread")]
async fn detects_newer_and_not_newer_release() {
    let b = server(Mode::Good);
    let (c, _r) = ctx(&b);
    let rel = selfupdate::fetch_release(&c).await.unwrap();
    assert!(rel.info.available && rel.info.installable, "{:?}", rel.info);
    assert_eq!(rel.info.latest, "99.1.0");
    assert!(rel.info.notes.contains("szybciej"));
    let b = server(Mode::Old);
    let (c, _r) = ctx(&b);
    assert!(!selfupdate::fetch_release(&c).await.unwrap().info.available);
    // wydanie bez sumy kontrolnej nie jest „instalowalne”
    let b = server(Mode::NoDigest);
    let (c, _r) = ctx(&b);
    assert!(!selfupdate::fetch_release(&c).await.unwrap().info.installable);
}

#[tokio::test(flavor = "multi_thread")]
async fn installs_verified_package_and_keeps_user_data() {
    for mode in [Mode::Good, Mode::Sidecar] {
        let b = server(mode);
        let (c, _r) = ctx(&b);
        let (d, exe) = install_dir();
        let v = selfupdate::install(&c, &exe).await.expect("instalacja");
        assert_eq!(v, "99.1.0");
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-NEW-VERSION");
        assert_eq!(std::fs::read(d.path().join("WebView2Loader.dll")).unwrap(), b"DLL-NEW");
        assert_eq!(std::fs::read(d.path().join("GlassLauncher.exe.old")).unwrap(), b"MZ-OLD-VERSION", "stara wersja czeka jako .old");
        assert_eq!(std::fs::read(d.path().join("data/config.json")).unwrap(), b"{\"moje\":1}", "dane gracza nietknięte");
        selfupdate::cleanup_old(d.path());
        assert!(!d.path().join("GlassLauncher.exe.old").exists());
        assert!(!c.paths.tmp.join("selfupdate").exists(), "pliki tymczasowe posprzątane");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_bad_packages_and_leaves_install_untouched() {
    for (mode, why) in [(Mode::BadDigest, "suma"), (Mode::NoDigest, "sum"), (Mode::NoExe, "GlassLauncher.exe"), (Mode::NotPe, "Windows"), (Mode::Old, "najnowszą")] {
        let b = server(mode);
        let (c, _r) = ctx(&b);
        let (d, exe) = install_dir();
        let e = selfupdate::install(&c, &exe).await.expect_err("powinno odmówić");
        assert!(e.to_string().to_lowercase().contains(&why.to_lowercase()), "{why}: {e}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-OLD-VERSION");
        assert_eq!(std::fs::read(d.path().join("WebView2Loader.dll")).unwrap(), b"DLL-OLD");
        assert!(!d.path().join("GlassLauncher.exe.old").exists() && !d.path().join("GlassLauncher.exe.new").exists());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rejects_download_urls_outside_the_release_host() {
    let b = server(Mode::Good);
    let (mut c, _r) = ctx(&b);
    let mut ep = (*c.ep).clone();
    ep.update_download_prefix = "https://github.com/MDevSolutions/glass-launcher/releases/download/".into();
    c.ep = Arc::new(ep);
    let rel = selfupdate::fetch_release(&c).await.unwrap();
    assert!(!rel.info.installable && rel.asset_url.is_none(), "adres z odpowiedzi API spoza repozytorium jest odrzucany");
}
