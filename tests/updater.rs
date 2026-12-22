//! Launcher self-update: version detection, checksum verification, safe file swap and rollback.
use std::sync::Arc;

use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::selfupdate::{self, parse_version};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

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

/// First bytes of a native executable of the platform the tests run on.
fn magic() -> &'static [u8] {
    if cfg!(windows) {
        b"MZ"
    } else if cfg!(target_os = "macos") {
        &[0xCF, 0xFA, 0xED, 0xFE]
    } else {
        b"\x7fELF"
    }
}
fn new_pkg() -> Vec<u8> {
    [magic(), b"-NEW-VERSION"].concat()
}

fn server(mode: Mode) -> String {
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", srv.server_addr().to_ip().unwrap().port());
    let b = base.clone();
    let pkg: Vec<u8> = match mode {
        Mode::NoExe => Vec::new(),
        Mode::NotPe => b"ELF-not-windows".to_vec(),
        _ => new_pkg(),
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
            let mut assets = vec![json!({"name": selfupdate::asset_name(), "browser_download_url": format!("{b}/dl/{}", selfupdate::asset_name()), "size": pkg.len(), "digest": digest})];
            if matches!(mode, Mode::Sidecar) {
                assets.push(json!({"name": format!("{}.sha256", selfupdate::asset_name()), "browser_download_url": format!("{b}/dl/sum.sha256"), "size": 80}));
            }
            let body: Option<Vec<u8>> = match path.as_str() {
                "/repos/MDevSolutions/glass-launcher/releases/latest" => Some(serde_json::to_vec(&json!({"tag_name": tag, "body": "## What is new\n- faster", "html_url": "https://github.com/MDevSolutions/glass-launcher/releases/tag/x", "assets": assets})).unwrap()),
                p if p == format!("/dl/{}", selfupdate::asset_name()) => Some(pkg.clone()),
                "/dl/sum.sha256" => Some(format!("{good}  {}\n", selfupdate::asset_name()).into_bytes()),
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
    assert!(rel.info.notes.contains("faster"));
    let b = server(Mode::Old);
    let (c, _r) = ctx(&b);
    assert!(!selfupdate::fetch_release(&c).await.unwrap().info.available);
    // a release without a checksum is not "installable"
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
        let v = selfupdate::install(&c, &exe).await.expect("installation");
        assert_eq!(v, "99.1.0");
        assert_eq!(std::fs::read(&exe).unwrap(), new_pkg());
        assert_eq!(std::fs::read(d.path().join("WebView2Loader.dll")).unwrap(), b"DLL-OLD", "only the exe is replaced");
        assert_eq!(std::fs::read(d.path().join("GlassLauncher.exe.old")).unwrap(), b"MZ-OLD-VERSION", "the old version waits as .old");
        assert_eq!(std::fs::read(d.path().join("data/config.json")).unwrap(), b"{\"moje\":1}", "player data untouched");
        selfupdate::cleanup_old(d.path());
        assert!(!d.path().join("GlassLauncher.exe.old").exists());
        assert!(!c.paths.tmp.join("selfupdate").exists(), "temporary files cleaned up");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_bad_packages_and_leaves_install_untouched() {
    for (mode, why) in [(Mode::BadDigest, "checksum"), (Mode::NoDigest, "checksum"), (Mode::NoExe, selfupdate::asset_name()), (Mode::NotPe, "not a launcher program"), (Mode::Old, "latest")] {
        let b = server(mode);
        let (c, _r) = ctx(&b);
        let (d, exe) = install_dir();
        let e = selfupdate::install(&c, &exe).await.expect_err("should refuse");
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
    assert!(!rel.info.installable && rel.asset_url.is_none(), "a URL from the API response outside the repository is rejected");
}

#[test]
fn restart_path_never_points_at_the_renamed_old_exe() {
    use glass_launcher::selfupdate::strip_update_suffix;
    use std::path::Path;
    // after an update the running exe has been renamed to *.old; a restart must start the NEW GlassLauncher.exe
    assert_eq!(strip_update_suffix(Path::new("C:/L/GlassLauncher.exe.old")), Path::new("C:/L/GlassLauncher.exe"));
    assert_eq!(strip_update_suffix(Path::new("C:/L/GlassLauncher.exe.NEW")), Path::new("C:/L/GlassLauncher.exe"));
    assert_eq!(strip_update_suffix(Path::new("C:/L/GlassLauncher.exe")), Path::new("C:/L/GlassLauncher.exe"));
}

#[tokio::test(flavor = "multi_thread")]
async fn second_install_before_restart_is_refused_and_flagged() {
    let b = server(Mode::Good);
    let (c, _r) = ctx(&b);
    let (_d, exe) = install_dir();
    selfupdate::install(&c, &exe).await.unwrap();
    let rel = selfupdate::fetch_release(&c).await.unwrap();
    assert!(rel.info.pending_restart, "the UI must offer a restart, not another download");
    let e = selfupdate::install(&c, &exe).await.expect_err("must not download again");
    assert!(e.to_string().contains("restart"), "{e}");
}

/// The version shown in the properties of the Windows file is written separately.
#[test]
fn windows_file_properties_show_this_version() {
    let (rc, v) = (include_str!("../app.rc"), env!("CARGO_PKG_VERSION"));
    let n = v.replace('.', ",");
    for line in [format!("FILEVERSION {n},0"), format!("PRODUCTVERSION {n},0"), format!("\"FileVersion\", \"{v}\""), format!("\"ProductVersion\", \"{v}\"")] {
        assert!(rc.contains(&line), "app.rc: {line}");
    }
}
