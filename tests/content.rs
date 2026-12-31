//! Content tests: Modrinth (search, .mrpack), adding mods with dependencies, enabling/disabling,
//! removal, custom instances and verification after changes.
use std::io::{Cursor, Write};
use std::sync::Arc;

use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::Store;
use glass_launcher::{meta, modpack, mods, providers, snapshot, transfer, updates, verify};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tokio_util::sync::CancellationToken;

fn sha1(b: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(b);
    h.finalize().iter().map(|x| format!("{x:02x}")).collect()
}

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (n, d) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(d).unwrap();
    }
    z.finish().unwrap().into_inner()
}

const SODIUM: &[u8] = b"SODIUM-X-JAR";
const LIB: &[u8] = b"LIB-JAR";
const PACKMOD: &[u8] = b"PACK-MOD-JAR";
const SODIUM2: &[u8] = b"SODIUM-X-JAR-V2";
const EXTRA: &[u8] = b"EXTRA-MOD-JAR";

fn start_server() -> String {
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = srv.server_addr().to_ip().unwrap().port();
    let base = format!("http://127.0.0.1:{port}");
    let b = base.clone();
    let client = b"CLIENT-JAR".to_vec();
    let index = serde_json::to_vec(&json!({"objects": {}})).unwrap();
    let vjson = json!({
        "id": "1.20.1", "type": "release", "mainClass": "net.minecraft.client.main.Main", "javaVersion": {"majorVersion": 17},
        "assetIndex": {"id": "12", "url": format!("{b}/assets/12.json"), "sha1": sha1(&index), "size": index.len()}, "assets": "12",
        "downloads": {"client": {"url": format!("{b}/client.jar"), "sha1": sha1(&client), "size": client.len()}},
        "libraries": [], "arguments": {"game": [], "jvm": ["-cp", "${classpath}"]}
    });
    let mrpack_index = json!({"formatVersion": 1, "game": "minecraft", "name": "MR Pack", "dependencies": {"minecraft": "1.20.1", "fabric-loader": "0.15.0"},
        "files": [
            {"path": "mods/packmod.jar", "hashes": {"sha1": sha1(PACKMOD)}, "downloads": [format!("{b}/cdn/packmod.jar")], "fileSize": PACKMOD.len(), "env": {"client": "required", "server": "required"}},
            {"path": "mods/serveronly.jar", "hashes": {"sha1": "00"}, "downloads": [format!("{b}/cdn/none.jar")], "fileSize": 1, "env": {"client": "unsupported", "server": "required"}}
        ]});
    let mrpack = zip_bytes(&[("modrinth.index.json", &serde_json::to_vec(&mrpack_index).unwrap()), ("overrides/config/pack.txt", b"hello"), ("client-overrides/options.txt", b"fov:90")]);
    let mrpack2_index = json!({"formatVersion": 1, "game": "minecraft", "name": "MR Pack", "dependencies": {"minecraft": "1.20.1", "fabric-loader": "0.15.0"},
        "files": [
            {"path": "mods/packmod.jar", "hashes": {"sha1": sha1(PACKMOD)}, "downloads": [format!("{b}/cdn/packmod.jar")], "fileSize": PACKMOD.len(), "env": {"client": "required", "server": "required"}},
            {"path": "mods/extra.jar", "hashes": {"sha1": sha1(EXTRA)}, "downloads": [format!("{b}/cdn/extra.jar")], "fileSize": EXTRA.len(), "env": {"client": "required", "server": "required"}}
        ]});
    let mrpack2 = zip_bytes(&[("modrinth.index.json", &serde_json::to_vec(&mrpack2_index).unwrap()), ("overrides/config/pack.txt", b"hello v2"), ("overrides/config/new.txt", b"new")]);
    let ver = move |id: &str, pid: &str, name: &str, file: &str, data: &[u8], deps: Value| {
        json!({"id": id, "project_id": pid, "name": name, "version_number": "1.0", "date_published": "2024-01-02T00:00:00Z", "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
            "files": [{"url": format!("{b}/cdn/{file}"), "filename": file, "primary": true, "size": data.len(), "hashes": {"sha1": sha1(data)}}], "dependencies": deps})
    };
    let proj = |id: &str, slug: &str, title: &str, ty: &str| json!({"id": id, "project_id": id, "slug": slug, "title": title, "description": "opis", "icon_url": "", "author": "autor", "downloads": 10, "project_type": ty, "categories": ["fabric"]});
    let b2 = base.clone();
    std::thread::spawn(move || {
        for mut req in srv.incoming_requests() {
            let (b, client, index, vjson, mrpack, hits_proj) = (b2.clone(), client.clone(), index.clone(), vjson.clone(), mrpack.clone(), ());
            let mrpack2 = mrpack2.clone();
            let _ = hits_proj;
            let sodium_v = ver("V1", "AAA", "Sodium X 1.0", "sodiumx.jar", SODIUM, json!([{"project_id": "BBB", "dependency_type": "required"}, {"project_id": "CCC", "dependency_type": "optional"}]));
            // an older version, and one with a file name that tries to lead out of the folder
            let sodium_old = ver("V0", "AAA", "Sodium X 0.9", "sodiumx0.jar", SODIUM2, json!([]));
            let sodium_bad = ver("V9", "AAA", "Sodium X 0.1", "../outside.jar", SODIUM2, json!([]));
            let lib_v = ver("V2", "BBB", "Lib 1.0", "libx.jar", LIB, json!([]));
            let projects = vec![proj("AAA", "sodium-x", "Sodium X", "mod"), proj("BBB", "lib-x", "Lib X", "mod"), proj("MMM", "pack-mod", "Pack Mod", "mod"), proj("PPP", "mr-pack", "MR Pack", "modpack")];
            let packmod = SODIUM.len() + 0;
            let _ = packmod;
            std::thread::spawn(move || {
                let full = req.url().to_string();
                let path = full.split('?').next().unwrap().to_string();
                let query = percent_decode(full.split_once('?').map(|x| x.1).unwrap_or(""));
                let mut body = String::new();
                let _ = req.as_reader().read_to_string(&mut body);
                let j = |v: Value| Some(serde_json::to_vec(&v).unwrap());
                let out: Option<Vec<u8>> = match (req.method().as_str(), path.as_str()) {
                    (_, "/manifest.json") => j(json!({"versions": [{"id": "1.20.1", "type": "release", "releaseTime": "2023-06-12", "url": format!("{b}/v/1.20.1.json")}, {"id": "23w01a", "type": "snapshot", "releaseTime": "2023-01-01", "url": "x"}]})),
                    (_, "/v/1.20.1.json") => j(vjson),
                    (_, "/assets/12.json") => Some(index),
                    (_, "/client.jar") => Some(client),
                    (_, "/fabric/1.20.1/0.15.0") => j(json!({"id": "fabric-loader-0.15.0-1.20.1", "inheritsFrom": "1.20.1", "type": "release", "mainClass": "K", "arguments": {"game": [], "jvm": []}, "libraries": []})),
                    (_, "/fabric-list/1.20.1") => j(json!([{"loader": {"version": "0.16.0-beta", "stable": false}}, {"loader": {"version": "0.15.0", "stable": true}}])),
                    (_, "/cdn/sodiumx.jar") => Some(SODIUM.to_vec()),
                    (_, "/cdn/libx.jar") => Some(LIB.to_vec()),
                    (_, "/cdn/packmod.jar") => Some(PACKMOD.to_vec()),
                    (_, "/cdn/pack.mrpack") => Some(mrpack),
                    (_, "/cdn/pack2.mrpack") => Some(mrpack2),
                    (_, "/cdn/sodiumx2.jar" | "/cdn/sodiumx0.jar") => Some(SODIUM2.to_vec()),
                    (_, "/cdn/extra.jar") => Some(EXTRA.to_vec()),
                    ("POST", "/mr/version_files/update") => j(json!({sha1(SODIUM): {"id": "V3", "project_id": "AAA", "name": "Sodium X 2.0", "version_number": "2.0", "date_published": "2024-06-01T00:00:00Z", "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
                        "files": [{"url": format!("{b}/cdn/sodiumx2.jar"), "filename": "sodiumx2.jar", "primary": true, "size": SODIUM2.len(), "hashes": {"sha1": sha1(SODIUM2)}}], "dependencies": []}})),
                    ("GET", "/mr/search") => {
                        let ok = query.contains("project_type:mod");
                        j(json!({"hits": if ok { vec![projects[0].clone()] } else { vec![] }, "total_hits": if ok { 1 } else { 0 }, "q": query}))
                    }
                    ("GET", p) if p.starts_with("/mr/project/") && p.ends_with("/version") => {
                        let id = p.trim_start_matches("/mr/project/").trim_end_matches("/version");
                        match id {
                            "AAA" => j(json!([sodium_v, sodium_old, sodium_bad])),
                            "BBB" => j(json!([lib_v])),
                            "PPP" => j(json!([{"id": "PV2", "project_id": "PPP", "name": "MR Pack 2.0", "version_number": "2.0", "date_published": "2024-05-01T00:00:00Z", "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
                                "files": [{"url": format!("{b}/cdn/pack2.mrpack"), "filename": "pack2.mrpack", "primary": true, "size": 0, "hashes": {"sha1": "x"}}], "dependencies": []}, {"id": "PV1", "project_id": "PPP", "name": "MR Pack 1.0", "version_number": "1.0", "date_published": "2024-01-01T00:00:00Z", "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
                                "files": [{"url": format!("{b}/cdn/pack.mrpack"), "filename": "pack.mrpack", "primary": true, "size": mrpack_len(), "hashes": {"sha1": "x"}}], "dependencies": []}])),
                            _ => j(json!([])),
                        }
                    }
                    ("GET", "/mr/version/PV2") => j(json!({"id": "PV2", "project_id": "PPP", "name": "MR Pack 2.0", "version_number": "2.0", "date_published": "2024-05-01T00:00:00Z", "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
                        "files": [{"url": format!("{b}/cdn/pack2.mrpack"), "filename": "pack2.mrpack", "primary": true, "size": 0, "hashes": {"sha1": "x"}}], "dependencies": []})),
                    ("GET", p) if p.starts_with("/mr/version/") => j(json!({"id": "PV1", "project_id": "PPP", "name": "MR Pack 1.0", "version_number": "1.0", "date_published": "2024-01-01T00:00:00Z", "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"],
                        "files": [{"url": format!("{b}/cdn/pack.mrpack"), "filename": "pack.mrpack", "primary": true, "size": 0, "hashes": {"sha1": "x"}}], "dependencies": []})),
                    ("GET", "/mr/projects") => j(Value::Array(projects.iter().filter(|p| query.contains(p["id"].as_str().unwrap())).cloned().collect())),
                    ("GET", p) if p.starts_with("/mr/project/") => {
                        let id = p.trim_start_matches("/mr/project/");
                        projects.iter().find(|p| p["id"] == id || p["slug"] == id).cloned().and_then(|p| j(p))
                    }
                    ("POST", "/mr/version_files") => j(json!({sha1(PACKMOD): {"id": "PM1", "project_id": "MMM", "version_number": "2.0"}})),
                    _ => None,
                };
                let _ = match out {
                    Some(o) => req.respond(tiny_http::Response::from_data(o)),
                    None => req.respond(tiny_http::Response::from_data(b"{}".to_vec()).with_status_code(404)),
                };
            });
        }
    });
    base
}

fn mrpack_len() -> usize {
    0
}

fn percent_decode(s: &str) -> String {
    url::form_urlencoded::parse(s.as_bytes()).map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&")
}

struct Env {
    ctx: Ctx,
    store: Store,
    _root: tempfile::TempDir,
}

fn setup() -> Env {
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    std::env::set_var("no_proxy", "127.0.0.1,localhost");
    let root = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(root.path()));
    paths.ensure().unwrap();
    let b = start_server();
    let ep = Endpoints {
        mojang_manifest: format!("{b}/manifest.json"),
        resources: format!("{b}/res/"),
        libraries: format!("{b}/lib/"),
        fabric_profile: format!("{b}/fabric/{{mc}}/{{loader}}"),
        fabric_loaders: format!("{b}/fabric-list/{{mc}}"),
        modrinth_api: format!("{b}/mr"),
        ..Endpoints::default()
    };
    let jdir = paths.runtime.join("java-17").join("bin");
    std::fs::create_dir_all(&jdir).unwrap();
    // any small program that ignores `-version` and succeeds will do on Windows
    #[cfg(windows)]
    std::fs::copy("C:\\Windows\\System32\\attrib.exe", jdir.join("java.exe")).unwrap();
    #[cfg(unix)]
    {
        let jexe = jdir.join("java");
        std::fs::write(&jexe, "#!/bin/sh\nexit 0\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&jexe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let store = Store::new(paths.clone());
    let ctx = Ctx::new(paths, Arc::new(Http::new(None).unwrap()), Arc::new(ep), Progress::noop(), CancellationToken::new());
    Env { ctx, store, _root: root }
}

#[tokio::test(flavor = "multi_thread")]
async fn custom_instance_mods_toggle_remove_and_verify() {
    let e = setup();
    // versions: Minecraft and loaders
    let mcv = meta::mc_versions(&e.ctx).await.unwrap();
    assert_eq!(mcv.len(), 2);
    assert_eq!(mcv[0].kind, "release");
    let lv = meta::loader_versions(&e.ctx, "fabric", "1.20.1").await.unwrap();
    assert_eq!(lv[0].version, "0.16.0-beta");
    assert!(lv.iter().find(|l| l.recommended).unwrap().version == "0.15.0", "recommended = the first stable one");
    assert_eq!(meta::default_loader_version(&e.ctx, "fabric", "1.20.1").await.unwrap(), "0.15.0");

    // custom instance (loader chosen automatically)
    let inst = modpack::create_instance(&e.ctx, &e.store, "My Instance", "1.20.1", Some(("fabric".into(), String::new())), None).await.expect("create");
    assert_eq!(inst.origin, "custom");
    assert_eq!(inst.loader.as_ref().unwrap().version, "0.15.0");
    assert!(mods::list(&e.ctx, &inst.id).is_empty());
    // vanilla rejects mods
    let van = modpack::create_instance(&e.ctx, &e.store, "Czysta", "1.20.1", None, None).await.unwrap();
    let err = mods::add(&e.ctx, &e.store, &van.id, &mods::AddReq { source: "modrinth".into(), kind: "mod".into(), project_id: "AAA".into(), version_id: None }).await.err().expect("vanilla bez loadera");
    assert!(err.detail().contains("no loader"), "{}", err.detail());

    // search + link
    let (cards, total) = providers::search(&e.ctx, "", &providers::Search { source: "modrinth", kind: "mod", query: "sod", offset: 0, limit: 10, mc: Some("1.20.1"), loader: Some("fabric"), sort: "popular", repos: &[] }).await.unwrap();
    assert_eq!((cards.len(), total), (1, 1));
    assert_eq!(cards[0].name, "Sodium X");
    let l = providers::parse_link("https://modrinth.com/mod/sodium-x/version/abc").unwrap();
    assert_eq!((l.source, l.kind.as_str(), l.slug.as_str(), l.version.as_deref()), ("modrinth", "mod", "sodium-x", Some("abc")));
    let l = providers::parse_link("https://www.curseforge.com/minecraft/mc-mods/jei/files/123").unwrap();
    assert_eq!((l.source, l.kind.as_str(), l.version.as_deref()), ("curseforge", "mod", Some("123")));

    // adding a mod + required dependency (optional one skipped)
    let r = mods::add(&e.ctx, &e.store, &inst.id, &mods::AddReq { source: "modrinth".into(), kind: "mod".into(), project_id: "AAA".into(), version_id: None }).await.expect("add");
    assert_eq!(r.added, vec!["Sodium X"]);
    assert_eq!(r.deps, vec!["Lib X"]);
    assert!(r.failures.is_empty());
    let game = e.ctx.paths.game_dir(&inst.id);
    assert_eq!(std::fs::read(game.join("mods/sodiumx.jar")).unwrap(), SODIUM);
    assert_eq!(std::fs::read(game.join("mods/libx.jar")).unwrap(), LIB);
    let rows = mods::list(&e.ctx, &inst.id);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|r| r.name == "Lib X" && r.dep) && rows.iter().any(|r| r.name == "Sodium X" && !r.dep && r.enabled));

    // the version that is already there cannot be added again: also when it is turned off
    let v1 = || mods::AddReq { source: "modrinth".into(), kind: "mod".into(), project_id: "AAA".into(), version_id: Some("V1".into()) };
    assert_eq!(rows.iter().find(|r| r.name == "Sodium X").unwrap().version_id, "V1");
    let err = mods::add(&e.ctx, &e.store, &inst.id, &v1()).await.err().expect("already there");
    assert!(err.detail().contains("already installed"), "{}", err.detail());
    mods::toggle(&e.ctx, &inst.id, "mods", "sodiumx.jar", false).unwrap();
    assert!(mods::add(&e.ctx, &e.store, &inst.id, &v1()).await.is_err());
    // a fix that adds a missing mod brings the turned-off one back, without a second copy
    mods::add(&e.ctx, &e.store, &inst.id, &add_req("AAA")).await.unwrap();
    assert!(game.join("mods/sodiumx.jar").exists() && !game.join("mods/sodiumx.jar.disabled").exists());
    assert_eq!(mods::list(&e.ctx, &inst.id).len(), 2);
    // when the file is gone, the same version can be added
    std::fs::remove_file(game.join("mods/sodiumx.jar")).unwrap();
    mods::add(&e.ctx, &e.store, &inst.id, &v1()).await.unwrap();
    // another version takes the place of the file, whether the launcher added it or the player copied it in by hand
    let v0 = || mods::AddReq { version_id: Some("V0".into()), ..v1() };
    std::fs::write(game.join("outside.jar"), b"mine").unwrap();
    mods::add(&e.ctx, &e.store, &inst.id, &v0()).await.unwrap();
    assert!(game.join("mods/sodiumx0.jar").exists() && !game.join("mods/sodiumx.jar").exists());
    std::fs::write(game.join("mods/sodiumx.jar.disabled"), SODIUM).unwrap();
    std::fs::remove_file(game.join("mods/sodiumx0.jar")).unwrap();
    mods::add(&e.ctx, &e.store, &inst.id, &v0()).await.unwrap();
    assert!(game.join("mods/sodiumx0.jar").exists() && !game.join("mods/sodiumx.jar.disabled").exists());
    assert_eq!(std::fs::read(game.join("outside.jar")).unwrap(), b"mine", "a file name from the internet must not reach outside the folder");
    mods::add(&e.ctx, &e.store, &inst.id, &v1()).await.unwrap();
    assert!(game.join("mods/sodiumx.jar").exists() && !game.join("mods/sodiumx0.jar").exists());
    assert_eq!(std::fs::read(game.join("mods/sodiumx.jar")).unwrap(), SODIUM);
    assert_eq!(mods::list(&e.ctx, &inst.id).len(), 2);

    // disabling: the file gets .disabled and verification does not “repair” it
    mods::toggle(&e.ctx, &inst.id, "mods", "sodiumx.jar", false).unwrap();
    assert!(game.join("mods/sodiumx.jar.disabled").exists() && !game.join("mods/sodiumx.jar").exists());
    let out = verify::verify_instance(&e.ctx, &e.store, &inst.id).await.expect("verify");
    assert!(out.failures.is_empty());
    assert!(!game.join("mods/sodiumx.jar").exists(), "a disabled mod must not come back after verification");
    let rows = mods::list(&e.ctx, &inst.id);
    assert!(!rows.iter().find(|r| r.name == "Sodium X").unwrap().enabled);
    mods::toggle(&e.ctx, &inst.id, "mods", "sodiumx.jar", true).unwrap();
    assert!(game.join("mods/sodiumx.jar").exists());

    // removal: it does not come back after verification
    mods::remove(&e.ctx, &inst.id, "mods", "libx.jar").unwrap();
    verify::verify_instance(&e.ctx, &e.store, &inst.id).await.unwrap();
    assert!(!game.join("mods/libx.jar").exists());
    assert_eq!(mods::list(&e.ctx, &inst.id).len(), 1);
    // protection against path escape
    assert!(mods::remove(&e.ctx, &inst.id, "mods", "../x").is_err());
    assert!(mods::toggle(&e.ctx, &inst.id, "config", "a.jar", false).is_err());

    // a broken file is repaired from the stored URLs
    std::fs::write(game.join("mods/sodiumx.jar"), b"broken").unwrap();
    let out = verify::verify_instance(&e.ctx, &e.store, &inst.id).await.unwrap();
    assert!(out.repaired >= 1);
    assert_eq!(std::fs::read(game.join("mods/sodiumx.jar")).unwrap(), SODIUM);
}

#[tokio::test(flavor = "multi_thread")]
async fn modrinth_mrpack_install() {
    let e = setup();
    let res = modpack::install_pack(&e.ctx, &e.store, modpack::PackReq { source: "modrinth".into(), project_id: "PPP".into(), version_id: "PV1".into(), name: Some("My pack".into()) }).await.expect("install mrpack");
    assert!(res.failures.is_empty(), "{:?}", res.failures.iter().map(|f| &f.reason).collect::<Vec<_>>());
    let inst = res.instance;
    assert_eq!(inst.origin, "modrinth");
    assert_eq!(inst.name, "My pack");
    assert_eq!(inst.mr.as_ref().unwrap().project_id, "PPP");
    let game = e.ctx.paths.game_dir(&inst.id);
    assert_eq!(std::fs::read(game.join("mods/packmod.jar")).unwrap(), PACKMOD);
    assert!(!game.join("mods/serveronly.jar").exists(), "server-only mods are skipped");
    assert_eq!(std::fs::read(game.join("config/pack.txt")).unwrap(), b"hello");
    assert_eq!(std::fs::read(game.join("options.txt")).unwrap(), b"fov:90");
    // name identified by SHA1
    let rows = mods::list(&e.ctx, &inst.id);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Pack Mod");
    assert_eq!(rows[0].project_id, "MMM");
    // cached verification breaks nothing
    let out = verify::verify_instance(&e.ctx, &e.store, &inst.id).await.unwrap();
    assert!(out.failures.is_empty());
}

fn add_req(pid: &str) -> mods::AddReq {
    mods::AddReq { source: "modrinth".into(), kind: "mod".into(), project_id: pid.into(), version_id: None }
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_create_restore_and_update_mods() {
    let e = setup();
    let inst = modpack::create_instance(&e.ctx, &e.store, "Snap", "1.20.1", Some(("fabric".into(), String::new())), None).await.unwrap();
    mods::add(&e.ctx, &e.store, &inst.id, &add_req("AAA")).await.unwrap();
    let game = e.ctx.paths.game_dir(&inst.id);
    std::fs::create_dir_all(game.join("config")).unwrap();
    std::fs::write(game.join("config/a.toml"), "x=1").unwrap();
    std::fs::create_dir_all(game.join("saves/World")).unwrap();
    std::fs::write(game.join("saves/World/level.dat"), "WORLD").unwrap();

    let s1 = snapshot::create_blocking(&e.ctx, &inst.id, "test", true).unwrap();
    assert_eq!(s1.meta.mods, 2);
    // changes after the snapshot
    mods::remove(&e.ctx, &inst.id, "mods", "libx.jar").unwrap();
    std::fs::write(game.join("config/a.toml"), "x=2").unwrap();
    std::fs::write(game.join("config/b.toml"), "extra").unwrap();
    std::fs::write(game.join("saves/World/level.dat"), "WORLD-NEWER").unwrap();
    snapshot::restore_blocking(&e.ctx, &inst.id, &s1.id).unwrap();
    assert_eq!(std::fs::read(game.join("mods/libx.jar")).unwrap(), LIB);
    assert_eq!(std::fs::read_to_string(game.join("config/a.toml")).unwrap(), "x=1");
    assert!(!game.join("config/b.toml").exists(), "a file added after the snapshot disappears");
    assert_eq!(std::fs::read(game.join("saves/World/level.dat")).unwrap(), b"WORLD-NEWER", "worlds are not touched on restore");
    assert_eq!(mods::list(&e.ctx, &inst.id).len(), 2, "the mod lock came back together with the files");
    let list = snapshot::list(&e.ctx, &inst.id);
    assert_eq!(list.len(), 2, "manual + automatic 'before restore'");
    assert!(list.iter().any(|s| s.meta.reason.to_lowercase().contains("before restor")));
    // bad identifier
    assert!(snapshot::restore_blocking(&e.ctx, &inst.id, "../x").is_err());
    assert!(snapshot::delete(&e.ctx, &inst.id, "..").is_err());

    // mod update (Modrinth by hash)
    let ups = updates::check_mods(&e.ctx, &e.store, &inst.id).await.unwrap();
    assert_eq!(ups.len(), 1);
    assert_eq!((ups[0].name.as_str(), ups[0].new_file_name.as_str()), ("Sodium X", "sodiumx2.jar"));
    let r = updates::apply_mods(&e.ctx, &e.store, &inst.id, &[]).await.unwrap();
    assert_eq!(r.updated, vec!["Sodium X"]);
    assert!(r.snapshot.is_some());
    assert!(!game.join("mods/sodiumx.jar").exists());
    assert_eq!(std::fs::read(game.join("mods/sodiumx2.jar")).unwrap(), SODIUM2);
    let out = verify::verify_instance(&e.ctx, &e.store, &inst.id).await.unwrap();
    assert!(out.failures.is_empty());
    assert!(game.join("mods/sodiumx2.jar").exists() && !game.join("mods/sodiumx.jar").exists());
    // undoing the update with a snapshot
    snapshot::restore_blocking(&e.ctx, &inst.id, r.snapshot.as_ref().unwrap()).unwrap();
    assert_eq!(std::fs::read(game.join("mods/sodiumx.jar")).unwrap(), SODIUM);
    assert!(!game.join("mods/sodiumx2.jar").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn pack_update_keeps_user_mods_and_shows_diff() {
    let e = setup();
    let res = modpack::install_pack(&e.ctx, &e.store, modpack::PackReq { source: "modrinth".into(), project_id: "PPP".into(), version_id: "PV1".into(), name: Some("Paczka".into()) }).await.unwrap();
    let id = res.instance.id;
    mods::add(&e.ctx, &e.store, &id, &add_req("AAA")).await.unwrap(); // player's mod
    let game = e.ctx.paths.game_dir(&id);
    std::fs::write(game.join("config/pack.txt"), "my settings").unwrap();

    let info = updates::check_pack(&e.ctx, &e.store, &id).await.unwrap();
    assert!(info.supported && info.available, "{info:?}");
    assert_eq!(info.latest.as_ref().unwrap().id, "PV2");

    let d = updates::update_pack(&e.ctx, &e.store, &id, "PV2", false, false).await.unwrap();
    assert!(!d.applied);
    assert_eq!(d.added.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["extra"]);
    assert!(d.removed.is_empty());
    assert_eq!(d.kept_user, 2, "Sodium X + the Lib X dependency");
    assert!(!game.join("mods/extra.jar").exists(), "a preview changes nothing");

    let d = updates::update_pack(&e.ctx, &e.store, &id, "PV2", true, false).await.unwrap();
    assert!(d.applied && d.snapshot.is_some());
    assert_eq!(std::fs::read(game.join("mods/extra.jar")).unwrap(), EXTRA);
    assert_eq!(std::fs::read(game.join("mods/sodiumx.jar")).unwrap(), SODIUM, "the player mod stays");
    assert_eq!(std::fs::read_to_string(game.join("config/pack.txt")).unwrap(), "my settings", "custom settings are not overwritten");
    assert_eq!(std::fs::read_to_string(game.join("config/new.txt")).unwrap(), "new", "new config files are added");
    let inst = e.store.get_instance(&id).unwrap();
    assert_eq!(inst.pack_version, "MR Pack 2.0");
    assert_eq!(inst.mr.as_ref().unwrap().version_id, "PV2");
    assert!(!updates::check_pack(&e.ctx, &e.store, &id).await.unwrap().available);
    // undoing the pack update with a snapshot
    snapshot::restore_blocking(&e.ctx, &id, d.snapshot.as_ref().unwrap()).unwrap();
    assert_eq!(e.store.get_instance(&id).unwrap().pack_version, "MR Pack 1.0");
}

#[tokio::test(flavor = "multi_thread")]
async fn export_and_import_roundtrip() {
    let e = setup();
    let inst = modpack::create_instance(&e.ctx, &e.store, "Eksport Test", "1.20.1", Some(("fabric".into(), String::new())), None).await.unwrap();
    mods::add(&e.ctx, &e.store, &inst.id, &add_req("AAA")).await.unwrap();
    let game = e.ctx.paths.game_dir(&inst.id);
    std::fs::create_dir_all(game.join("config")).unwrap();
    std::fs::write(game.join("config/a.toml"), "x=1").unwrap();
    std::fs::write(game.join("mods/own.jar"), b"OWN").unwrap();
    std::fs::create_dir_all(game.join("saves/W")).unwrap();
    std::fs::write(game.join("saves/W/level.dat"), "W").unwrap();

    let ex = transfer::export_blocking(&e.ctx, &e.store, &inst.id, "glass", true, false).unwrap();
    let names: Vec<String> = {
        let z = zip::ZipArchive::new(std::fs::File::open(&ex.path).unwrap()).unwrap();
        z.file_names().filter_map(|n| n.ok().map(|c| c.to_string())).collect()
    };
    assert!(names.contains(&"glass-instance.json".to_string()) && names.contains(&"pack-lock.json".to_string()));
    assert!(names.contains(&"game/config/a.toml".to_string()) && names.contains(&"game/mods/own.jar".to_string()));
    assert!(!names.iter().any(|n| n.ends_with("sodiumx.jar")), "the light export contains no downloadable mods");
    assert!(!names.iter().any(|n| n.contains("saves/")), "no worlds unless requested");

    // only the launcher's own folder: other launchers may really be installed on this computer
    let scan = || transfer::scan_in(&[transfer::import_dir(&e.ctx)], &[]);
    let cands = scan();
    assert!(cands.is_empty(), "an export does not land in the import folder");
    let imported = transfer::import(&e.ctx, &e.store, &ex.path).await.expect("import");
    assert_ne!(imported.id, inst.id);
    let g2 = e.ctx.paths.game_dir(&imported.id);
    assert_eq!(std::fs::read(g2.join("mods/sodiumx.jar")).unwrap(), SODIUM, "mod downloaded again from the lock");
    assert_eq!(std::fs::read(g2.join("mods/own.jar")).unwrap(), b"OWN");
    assert_eq!(std::fs::read_to_string(g2.join("config/a.toml")).unwrap(), "x=1");
    assert_eq!(imported.loader.as_ref().unwrap().kind, "fabric");

    // .mrpack – mods from non-allowed hosts end up in overrides
    let mr = transfer::export_blocking(&e.ctx, &e.store, &inst.id, "mrpack", true, false).unwrap();
    assert!(mr.path.ends_with(".mrpack"));
    let idx = zipx_read(&mr.path, "modrinth.index.json");
    let v: Value = serde_json::from_slice(&idx).unwrap();
    assert_eq!(v["dependencies"]["minecraft"], "1.20.1");
    assert!(v["dependencies"]["fabric-loader"].is_string());
    assert!(zipx_read(&mr.path, "overrides/config/a.toml") == b"x=1");

    // importing an mrpack returns a working instance
    let imp2 = transfer::import(&e.ctx, &e.store, &mr.path).await.expect("import mrpack");
    assert_eq!(std::fs::read(e.ctx.paths.game_dir(&imp2.id).join("mods/sodiumx.jar")).unwrap(), SODIUM);

    // Prism / MultiMC
    let pr = e.ctx.paths.data.join("import").join("MojPrism");
    std::fs::create_dir_all(pr.join("minecraft/mods")).unwrap();
    std::fs::create_dir_all(pr.join("minecraft/saves/World2")).unwrap();
    std::fs::write(pr.join("minecraft/saves/World2/level.dat"), "S").unwrap();
    std::fs::write(pr.join("minecraft/mods/packmod.jar"), PACKMOD).unwrap();
    std::fs::write(pr.join("instance.cfg"), "name=My Prism\n").unwrap();
    std::fs::write(pr.join("mmc-pack.json"), json!({"components": [{"uid": "net.minecraft", "version": "1.20.1"}, {"uid": "net.fabricmc.fabric-loader", "version": "0.15.0"}], "formatVersion": 1}).to_string()).unwrap();
    let cands = scan();
    assert_eq!(cands.len(), 1);
    assert_eq!((cands[0].kind.as_str(), cands[0].name.as_str()), ("prism", "My Prism"));
    let p = transfer::import(&e.ctx, &e.store, &cands[0].path).await.expect("import prism");
    let g3 = e.ctx.paths.game_dir(&p.id);
    assert_eq!(std::fs::read(g3.join("saves/World2/level.dat")).unwrap(), b"S", "worlds are copied");
    let rows = mods::list(&e.ctx, &p.id);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Pack Mod", "identified by SHA1");
    assert!(transfer::import(&e.ctx, &e.store, "/nie/ma/takiego").await.is_err());
}

fn zipx_read(path: &str, name: &str) -> Vec<u8> {
    glass_launcher::zipx::read_entry(std::path::Path::new(path), name).unwrap().unwrap_or_else(|| panic!("brak {name}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn legacy_instance_does_not_lose_user_mods_on_pack_update() {
    let e = setup();
    let res = modpack::install_pack(&e.ctx, &e.store, modpack::PackReq { source: "modrinth".into(), project_id: "PPP".into(), version_id: "PV1".into(), name: Some("Stara".into()) }).await.unwrap();
    let id = res.instance.id;
    mods::add(&e.ctx, &e.store, &id, &add_req("AAA")).await.unwrap();
    // simulating a pre-2.4 instance: no “user” flag and no pack-owned.json
    let mut lock = modpack::load_lock(&e.ctx, &id).unwrap();
    for l in lock.iter_mut() {
        l.user = false;
    }
    modpack::save_lock(&e.ctx, &id, &lock).unwrap();
    let _ = std::fs::remove_file(e.ctx.paths.instance_dir(&id).join("pack-owned.json"));

    let game = e.ctx.paths.game_dir(&id);
    let d = updates::update_pack(&e.ctx, &e.store, &id, "PV2", true, false).await.unwrap();
    assert!(d.applied);
    assert!(d.removed.is_empty(), "nothing should be removed: {:?}", d.removed);
    assert_eq!(std::fs::read(game.join("mods/sodiumx.jar")).unwrap(), SODIUM, "the player mod survived");
    assert!(e.ctx.paths.instance_dir(&id).join("pack-owned.json").exists(), "the list of pack files was saved");
}

#[tokio::test(flavor = "multi_thread")]
async fn duplicate_instance_copies_files_but_not_saves() {
    use glass_launcher::app::copy_instance;
    let e = setup();
    let inst = modpack::create_instance(&e.ctx, &e.store, "Orig", "1.20.1", Some(("fabric".into(), String::new())), None).await.unwrap();
    let game = e.ctx.paths.game_dir(&inst.id);
    std::fs::create_dir_all(game.join("saves/W")).unwrap();
    std::fs::write(game.join("saves/W/level.dat"), "W").unwrap();
    std::fs::create_dir_all(game.join("logs")).unwrap();
    std::fs::write(game.join("logs/latest.log"), "x").unwrap();
    std::fs::write(game.join("options.txt"), "fov:90").unwrap();
    let (from, to) = (e.ctx.paths.instance_dir(&inst.id), e.ctx.paths.instance_dir("kopia"));
    copy_instance(&from, &to, false, &CancellationToken::new()).unwrap();
    assert_eq!(std::fs::read_to_string(to.join("game/options.txt")).unwrap(), "fov:90");
    assert!(!to.join("game/saves/W").exists(), "no worlds");
    assert!(!to.join("game/logs/latest.log").exists(), "no logs");
    let to2 = e.ctx.paths.instance_dir("kopia2");
    copy_instance(&from, &to2, true, &CancellationToken::new()).unwrap();
    assert!(to2.join("game/saves/W/level.dat").exists(), "with worlds on request");
    // cancellation leaves no half-done work without an error
    let c = CancellationToken::new();
    c.cancel();
    assert!(copy_instance(&from, &e.ctx.paths.instance_dir("kopia3"), true, &c).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn mods_bulk_actions_and_screenshot_thumbnails() {
    let e = setup();
    let inst = modpack::create_instance(&e.ctx, &e.store, "Bulk", "1.20.1", Some(("fabric".into(), String::new())), None).await.unwrap();
    let game = e.ctx.paths.game_dir(&inst.id);
    std::fs::create_dir_all(game.join("mods")).unwrap();
    for n in ["a.jar", "b.jar", "c.jar"] {
        std::fs::write(game.join("mods").join(n), n).unwrap();
    }
    let items: Vec<(String, String)> = ["a.jar", "b.jar", "../evil.jar"].iter().map(|n| ("mods".to_string(), n.to_string())).collect();
    let r = mods::bulk(&e.ctx, &inst.id, "disable", &items).unwrap();
    assert_eq!(r.done, 2);
    assert_eq!(r.failed.len(), 1, "unsafe path rejected, the rest done");
    assert!(game.join("mods/a.jar.disabled").exists() && game.join("mods/c.jar").exists());
    mods::bulk(&e.ctx, &inst.id, "enable", &items[..2]).unwrap();
    assert!(game.join("mods/a.jar").exists());
    mods::bulk(&e.ctx, &inst.id, "remove", &items[..2]).unwrap();
    assert!(!game.join("mods/a.jar").exists() && !game.join("mods/b.jar").exists() && game.join("mods/c.jar").exists());
    assert!(mods::bulk(&e.ctx, &inst.id, "format-c", &items).is_err());

    // screenshot thumbnails
    let sd = game.join("screenshots");
    std::fs::create_dir_all(&sd).unwrap();
    let (w, h) = (1000u32, 500u32);
    let mut buf = vec![];
    {
        let mut enc = png::Encoder::new(&mut buf, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        wr.write_image_data(&vec![200u8; (w * h * 3) as usize]).unwrap();
    }
    std::fs::write(sd.join("2026-01-01_12.00.00.png"), &buf).unwrap();
    std::fs::write(sd.join("notes.txt"), "x").unwrap();
    let list = glass_launcher::screens::list(&e.ctx, &inst.id);
    assert_eq!(list.len(), 1);
    let t = glass_launcher::screens::thumb(&e.ctx, &inst.id, &list[0].name).unwrap();
    assert!(t.starts_with("data:image/png;base64,"));
    assert!(glass_launcher::screens::thumb(&e.ctx, &inst.id, "../x.png").is_err());
    assert!(glass_launcher::screens::path_of(&e.ctx, &inst.id, "notes.txt").is_err());
}
