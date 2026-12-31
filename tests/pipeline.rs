//! Tests of the whole pipeline against a local server that mimics Mojang, CurseForge and the CDN.
use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::error::Error;
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::Store;
use glass_launcher::{modpack, verify};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tokio_util::sync::CancellationToken;

fn sha1(b: &[u8]) -> String {
    glass_launcher::net::hex(&Sha1::digest(b))
}

struct Server {
    base: String,
    stall: Arc<AtomicBool>,
    hits: Arc<Mutex<Vec<String>>>,
    /// Answers that change during a test (they win over the fixed ones).
    live: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (n, d) in files {
        w.start_file(*n, opt).unwrap();
        w.write_all(d).unwrap();
    }
    w.finish().unwrap().into_inner()
}

const MODS: [(&str, &[u8]); 3] = [("alpha-1.0.jar", b"ALPHA-MOD-CONTENT"), ("beta-2.0.jar", b"BETA-MOD-CONTENT-LONGER"), ("gamma-3.0.jar", b"GAMMA")];
const ASSETS: [(&str, &[u8]); 3] = [("icons/a.png", b"asset-one"), ("sounds/b.ogg", b"asset-two-two"), ("lang/c.json", b"{}")];

fn start_server() -> Server {
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = srv.server_addr().to_ip().unwrap().port();
    let base = format!("http://127.0.0.1:{port}");
    let stall = Arc::new(AtomicBool::new(false));
    let hits = Arc::new(Mutex::new(Vec::new()));

    let mut routes: HashMap<String, Vec<u8>> = HashMap::new();
    let client = b"CLIENT-JAR-BYTES".to_vec();
    let lib = b"LIBRARY-JAR-BYTES".to_vec();
    routes.insert("/client.jar".into(), client.clone());
    routes.insert("/lib/com/example/lib/1.0/lib-1.0.jar".into(), lib.clone());
    let mut objects = serde_json::Map::new();
    for (name, data) in ASSETS {
        let h = sha1(data);
        objects.insert(name.into(), json!({"hash": h, "size": data.len()}));
        routes.insert(format!("/res/{}/{}", &h[..2], h), data.to_vec());
    }
    let index = serde_json::to_vec(&json!({"objects": objects})).unwrap();
    routes.insert("/assets/12.json".into(), index.clone());
    let vjson = json!({
        "id": "1.20.1", "type": "release", "mainClass": "net.minecraft.client.main.Main",
        "javaVersion": {"majorVersion": 17},
        "assetIndex": {"id": "12", "url": format!("{base}/assets/12.json"), "sha1": sha1(&index), "size": index.len()},
        "assets": "12",
        "downloads": {"client": {"url": format!("{base}/client.jar"), "sha1": sha1(&client), "size": client.len()}},
        "libraries": [{"name": "com.example:lib:1.0", "downloads": {"artifact": {"path": "com/example/lib/1.0/lib-1.0.jar", "url": format!("{base}/lib/com/example/lib/1.0/lib-1.0.jar"), "sha1": sha1(&lib), "size": lib.len()}}}],
        "arguments": {"game": ["--username", "${auth_player_name}", "--version", "${version_name}", "--assetsDir", "${assets_root}"], "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]}
    });
    routes.insert("/v/1.20.1.json".into(), serde_json::to_vec(&vjson).unwrap());
    // a second version (changing the version of an instance)
    let mut v2 = vjson.clone();
    v2["id"] = json!("1.21");
    routes.insert("/v/1.21.json".into(), serde_json::to_vec(&v2).unwrap());
    routes.insert("/fabric/1.21/0.16.0".into(), serde_json::to_vec(&json!({"id": "fabric-loader-0.16.0-1.21", "inheritsFrom": "1.21", "type": "release", "mainClass": "x.Main", "arguments": {"game": [], "jvm": []}, "libraries": []})).unwrap());
    routes.insert("/cdn/new-2.0.jar".into(), b"NEW-VERSION".to_vec());
    let mv = |id: &str, file: &str, data: &[u8]| json!({"id": id, "project_id": "P", "name": id, "version_number": id, "files": [{"primary": true, "filename": file, "size": data.len(), "url": format!("{base}/cdn/{file}"), "hashes": {"sha1": sha1(data)}}]});
    routes.insert("/mr/version_files/update".into(), serde_json::to_vec(&json!({sha1(b"OLD"): mv("v2", "new-2.0.jar", b"NEW-VERSION"), sha1(b"SAME"): mv("s1", "same.jar", b"SAME")})).unwrap());
    routes.insert("/manifest.json".into(), serde_json::to_vec(&json!({"versions": [{"id": "1.21", "url": format!("{base}/v/1.21.json")}, {"id": "1.20.1", "url": format!("{base}/v/1.20.1.json")}]})).unwrap());
    let loader_jar = b"FABRIC-LOADER".to_vec();
    routes.insert("/maven/net/fabricmc/fabric-loader/0.15.0/fabric-loader-0.15.0.jar".into(), loader_jar);
    routes.insert(
        "/fabric/1.20.1/0.15.0".into(),
        serde_json::to_vec(&json!({"id": "fabric-loader-0.15.0-1.20.1", "inheritsFrom": "1.20.1", "type": "release", "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "arguments": {"game": [], "jvm": []}, "libraries": [{"name": "net.fabricmc:fabric-loader:0.15.0", "url": format!("{base}/maven/")}]}))
        .unwrap(),
    );
    // pack
    let manifest = json!({"minecraft": {"version": "1.20.1", "modLoaders": [{"id": "fabric-0.15.0", "primary": true}]}, "files": [{"projectID": 1, "fileID": 11}, {"projectID": 2, "fileID": 12}, {"projectID": 3, "fileID": 13}], "overrides": "overrides"});
    let pack = zip_bytes(&[("manifest.json", &serde_json::to_vec(&manifest).unwrap()), ("overrides/config/pack.txt", b"hello-config")]);
    routes.insert("/cdn/pack.zip".into(), pack.clone());
    for (i, (n, d)) in MODS.iter().enumerate() {
        routes.insert(format!("/cdn/{n}"), d.to_vec());
        // mod 3 has no downloadUrl – we must hit the CDN using the edge.forgecdn.net scheme
        let fid = 11 + i as u64;
        routes.insert(format!("/files/{}/{}/{}", fid / 1000, fid % 1000, n), d.to_vec());
    }
    let mod_files: Vec<Value> = MODS
        .iter()
        .enumerate()
        .map(|(i, (n, d))| json!({"id": 11 + i, "modId": 1 + i, "displayName": n, "fileName": n, "fileLength": d.len(), "downloadUrl": if i == 2 { Value::Null } else { json!(format!("{base}/cdn/{n}")) }, "hashes": [{"algo": 1, "value": sha1(d)}], "gameVersions": ["1.20.1", "Fabric"]}))
        .collect();
    let pack_file = json!({"id": 500, "modId": 100, "displayName": "Test Pack 1.0", "fileName": "pack.zip", "fileLength": pack.len(), "downloadUrl": format!("{base}/cdn/pack.zip"), "gameVersions": ["1.20.1", "Fabric"]});
    let projects: Vec<Value> = (1..=3).map(|i| json!({"id": i, "name": format!("Mod {i}"), "classId": 6, "links": {"websiteUrl": format!("https://example.invalid/mod{i}")}})).collect();
    let pack_proj = json!({"id": 100, "name": "Test Pack", "slug": "test-pack", "summary": "s", "links": {"websiteUrl": "https://example.invalid/pack"}, "authors": [{"name": "me"}], "downloadCount": 5});

    // a GitHub repository with packs: version 2 drops beta-2.0.jar, so an update has something to remove
    let manifest2 = json!({"minecraft": {"version": "1.20.1", "recommendedRam": 6144, "modLoaders": [{"id": "fabric-0.15.0", "primary": true}]}, "files": [{"projectID": 1, "fileID": 11}, {"projectID": 3, "fileID": 13}], "overrides": "overrides"});
    let pack2 = zip_bytes(&[("manifest.json", &serde_json::to_vec(&manifest2).unwrap()), ("overrides/config/pack.txt", b"hello-config-2")]);
    let ix = json!({"formatVersion": 1, "name": "My packs", "packs": [
        {"id": "one", "name": "Pack One", "summary": "Tech skyblock", "logo": "one/logo.png", "versions": [
            {"version": "1.0", "date": "2026-01-01", "minecraft": "1.20.1", "loader": "fabric", "file": "one/pack 1.zip", "sha1": sha1(&pack), "size": pack.len()},
            {"version": "2.0", "date": "2026-02-01", "minecraft": "1.20.1", "loader": "fabric", "file": "one/pack2.zip", "sha1": sha1(&pack2), "size": pack2.len()},
            {"version": "bad", "date": "2026-03-01", "file": "../../etc/passwd"},
            {"version": "bad2", "date": "2026-03-01", "file": "http://insecure.example/x.zip"}]},
        {"id": "broken", "name": "Damaged", "versions": [{"version": "1", "minecraft": "1.21", "loader": "forge", "file": "one/pack2.zip", "sha1": sha1(b"something else")}]},
        {"name": "no id"}, {"id": "one", "name": "Repeated"}]});
    routes.insert("/raw/me/packs/HEAD/modpacks.json".into(), serde_json::to_vec(&ix).unwrap());
    routes.insert("/raw/me/packs/HEAD/one/pack%201.zip".into(), pack.clone());
    routes.insert("/raw/me/packs/HEAD/one/pack2.zip".into(), pack2);
    routes.insert("/raw/me/newer/HEAD/modpacks.json".into(), br#"{"formatVersion": 9, "packs": []}"#.to_vec());
    routes.insert("/gh/repos/me/rel".into(), br#"{"name": "rel", "description": "From releases"}"#.to_vec());
    routes.insert("/gh/repos/me/rel/releases".into(), serde_json::to_vec(&json!([{"tag_name": "v2", "published_at": "2026-02-01T00:00:00Z", "assets": [{"name": "p.mrpack", "size": 5, "browser_download_url": "https://github.com/me/rel/releases/download/v2/p.mrpack"}, {"name": "server.zip", "browser_download_url": "https://github.com/x"}]}, {"tag_name": "v1", "published_at": "2026-01-01T00:00:00Z", "assets": []}])).unwrap());
    routes.insert("/gh/repos/me/empty".into(), br#"{"name": "empty"}"#.to_vec());
    routes.insert("/gh/repos/me/empty/releases".into(), b"[]".to_vec());

    let (st2, hits2, b2) = (stall.clone(), hits.clone(), base.clone());
    let live: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::default();
    let live2 = live.clone();
    let routes = Arc::new(routes);
    std::thread::spawn(move || {
        for mut req in srv.incoming_requests() {
            let (routes, st, hits, mod_files, projects, pack_file, pack_proj) = (routes.clone(), st2.clone(), hits2.clone(), mod_files.clone(), projects.clone(), pack_file.clone(), pack_proj.clone());
            let _ = &b2;
            let live = live2.clone();
            std::thread::spawn(move || {
                let path = req.url().split('?').next().unwrap().to_string();
                hits.lock().unwrap().push(path.clone());
                let mut body = String::new();
                let _ = req.as_reader().read_to_string(&mut body);
                let reply = |req: tiny_http::Request, code: u16, data: Vec<u8>| {
                    let _ = req.respond(tiny_http::Response::from_data(data).with_status_code(code));
                };
                let now = live.lock().unwrap().get(&path).cloned();
                if let Some(d) = now {
                    return reply(req, 200, d);
                }
                if path.starts_with("/res/") && st.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(20));
                }
                if let Some(rest) = path.strip_prefix("/cf") {
                    let j = |v: Value| serde_json::to_vec(&json!({"data": v})).unwrap();
                    let b: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                    let out = match (req.method().as_str(), rest) {
                        ("GET", "/mods/100") => Some(j(pack_proj)),
                        ("GET", "/mods/100/files/500") => Some(j(pack_file)),
                        ("POST", "/mods/files") => Some(j(Value::Array(mod_files.iter().filter(|f| b["fileIds"].as_array().map(|a| a.contains(&f["id"])).unwrap_or(false)).cloned().collect()))),
                        ("POST", "/mods") => Some(j(Value::Array(projects))),
                        _ => None,
                    };
                    match out {
                        Some(o) => reply(req, 200, o),
                        None => reply(req, 404, b"{}".to_vec()),
                    }
                    return;
                }
                match routes.get(&path) {
                    Some(d) => reply(req, 200, d.clone()),
                    None => reply(req, 404, b"nope".to_vec()),
                }
            });
        }
    });
    Server { base, stall, hits, live }
}

struct Env {
    ctx: Ctx,
    store: Store,
    root: tempfile::TempDir,
    srv: Server,
}

fn setup(cancel: CancellationToken) -> Env {
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    std::env::set_var("no_proxy", "127.0.0.1,localhost");
    let root = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(root.path()));
    paths.ensure().unwrap();
    let srv = start_server();
    let b = &srv.base;
    let ep = Endpoints {
        mojang_manifest: format!("{b}/manifest.json"),
        resources: format!("{b}/res/"),
        libraries: format!("{b}/lib/"),
        fabric_profile: format!("{b}/fabric/{{mc}}/{{loader}}"),
        curseforge_api: format!("{b}/cf"),
        modrinth_api: format!("{b}/mr"),
        cf_cdn: vec![format!("{b}/files")],
        github_raw: format!("{b}/raw"),
        github_api: format!("{b}/gh"),
        ..Endpoints::default()
    };
    // fake Java (works as `java -version`)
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
    store.update_config(|c| c.curseforge_api_key = "test-key".into()).unwrap();
    let ctx = Ctx::new(paths, Arc::new(Http::new(None).unwrap()), Arc::new(ep), Progress::noop(), cancel);
    Env { ctx, store, root, srv }
}

fn lib_path(e: &Env) -> PathBuf {
    e.ctx.paths.libraries.join("com/example/lib/1.0/lib-1.0.jar")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn install_verify_and_repair() {
    let e = setup(CancellationToken::new());
    let res = modpack::install_modpack(&e.ctx, &e.store, 100, 500, None).await.expect("installation");
    let id = res.instance.id.clone();
    assert!(res.failures.is_empty(), "unexpected failures: {:?}", res.failures.iter().map(|f| &f.reason).collect::<Vec<_>>());
    assert_eq!(res.instance.version_id, "fabric-loader-0.15.0-1.20.1");
    assert_eq!(res.instance.java_major, 17);
    let game = e.ctx.paths.game_dir(&id);
    for (n, d) in MODS {
        assert_eq!(std::fs::read(game.join("mods").join(n)).unwrap(), d, "mod {n}");
    }
    assert_eq!(std::fs::read_to_string(game.join("config/pack.txt")).unwrap(), "hello-config");
    assert!(e.ctx.paths.instance_dir(&id).join("pack-lock.json").exists());
    assert!(lib_path(&e).exists());

    // 1. verifying a clean installation: nothing to repair
    let out = verify::verify_instance(&e.ctx, &e.store, &id).await.expect("verification");
    assert_eq!(out.repaired, 0, "notes: {:?}", out.notes);
    assert!(out.failures.is_empty());
    assert!(out.checked >= 3 + 3 + 1 + 1, "checked only {}", out.checked);
    assert_eq!(out.prepared.classpath.len(), 3, "lib + loader + client");

    // 2. we break things: a library (same size, different content), a missing asset, a truncated mod, a missing client jar
    let lib = lib_path(&e);
    let mut bytes = std::fs::read(&lib).unwrap();
    bytes[0] ^= 0xff;
    std::fs::write(&lib, &bytes).unwrap();
    let asset = e.ctx.paths.assets.join("objects").join(&sha1(ASSETS[1].1)[..2]).join(sha1(ASSETS[1].1));
    std::fs::remove_file(&asset).unwrap();
    let mod_file = game.join("mods").join(MODS[1].0);
    std::fs::write(&mod_file, b"BETA").unwrap();
    let client = e.ctx.paths.versions.join("1.20.1/1.20.1.jar");
    std::fs::remove_file(&client).unwrap();

    let out = verify::verify_instance(&e.ctx, &e.store, &id).await.expect("repair");
    assert!(out.repaired >= 4, "repaired {} ({:?})", out.repaired, out.notes);
    assert!(out.failures.is_empty());
    assert_eq!(std::fs::read(&lib).unwrap(), b"LIBRARY-JAR-BYTES");
    assert_eq!(std::fs::read(&asset).unwrap(), ASSETS[1].1);
    assert_eq!(std::fs::read(&mod_file).unwrap(), MODS[1].1);
    assert!(client.exists());

    // 3. clean again after the repair, and another check downloads nothing
    let before = e.srv.hits.lock().unwrap().len();
    let out = verify::verify_instance(&e.ctx, &e.store, &id).await.unwrap();
    assert_eq!(out.repaired, 0);
    assert_eq!(e.srv.hits.lock().unwrap().len(), before, "verifying a clean instance must not use the network");

    // 4. no lock (old instance) → rebuilt from pack-files.json
    std::fs::remove_file(e.ctx.paths.instance_dir(&id).join("pack-lock.json")).unwrap();
    std::fs::remove_file(game.join("mods").join(MODS[0].0)).unwrap();
    let out = verify::verify_instance(&e.ctx, &e.store, &id).await.unwrap();
    assert!(out.repaired >= 1);
    assert_eq!(std::fs::read(game.join("mods").join(MODS[0].0)).unwrap(), MODS[0].1);
    assert!(e.ctx.paths.instance_dir(&id).join("pack-lock.json").exists());

    // 5. corrupted loader version descriptor → restored
    std::fs::remove_file(e.ctx.paths.versions.join("fabric-loader-0.15.0-1.20.1/fabric-loader-0.15.0-1.20.1.json")).unwrap();
    let out = verify::verify_instance(&e.ctx, &e.store, &id).await.unwrap();
    assert!(out.repaired >= 1, "{:?}", out.notes);
    drop(e.root);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn changing_the_version_updates_mods_and_keeps_copies() {
    use glass_launcher::modpack::LockEntry;
    use glass_launcher::store::{Instance, LoaderRef};
    use glass_launcher::{retarget, snapshot, worlds};
    let e = setup(CancellationToken::new());
    let game = e.ctx.paths.game_dir("v");
    let mods = game.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    std::fs::create_dir_all(game.join("saves/Home")).unwrap();
    std::fs::write(game.join("saves/Home/level.dat"), b"x").unwrap();
    e.store.save_instance(&Instance { id: "v".into(), name: "V".into(), mc_version: "1.20.1".into(), loader: Some(LoaderRef { kind: "fabric".into(), version: "0.15.0".into() }), ..Default::default() }).unwrap();
    let le = |f: &str, d: &[u8]| LockEntry { name: f.into(), file_name: f.into(), folder: "mods".into(), size: d.len() as u64, sha1: Some(sha1(d)), source: "modrinth".into(), mr_project: Some(f.into()), mr_version: Some("v1".into()), kind: "mod".into(), ..Default::default() };
    let mut lock = vec![];
    for (f, d) in [("old-1.0.jar", b"OLD".as_slice()), ("same.jar", b"SAME"), ("dead.jar", b"DEAD")] {
        std::fs::write(mods.join(f), d).unwrap();
        lock.push(le(f, d));
    }
    std::fs::write(mods.join("mine.jar"), b"MINE").unwrap();
    modpack::save_lock(&e.ctx, "v", &lock).unwrap();
    let to = Some(("fabric".to_string(), "0.16.0".to_string()));

    let plan = retarget::plan(&e.ctx, &e.store, "v", "1.21", &to).await.unwrap();
    let st: Vec<(&str, &str)> = plan.iter().map(|i| (i.file_name.as_str(), i.state)).collect();
    assert_eq!(st, [("dead.jar", "none"), ("mine.jar", "unknown"), ("old-1.0.jar", "update"), ("same.jar", "ok")]);
    assert_eq!(e.store.get_instance("v").unwrap().mc_version, "1.20.1", "a plan changes nothing");

    // a version that cannot be installed leaves the instance as it was
    assert!(retarget::apply(&e.ctx, &e.store, "v", "9.9", to.clone(), true).await.is_err());
    assert_eq!(e.store.get_instance("v").unwrap().mc_version, "1.20.1");
    assert!(mods.join("old-1.0.jar").is_file() && mods.join("dead.jar").is_file());

    let r = retarget::apply(&e.ctx, &e.store, "v", "1.21", to, true).await.unwrap();
    assert_eq!((r.updated, r.failures.len(), r.disabled.clone()), (1, 0, vec!["dead.jar".to_string()]));
    assert_eq!(std::fs::read(mods.join("new-2.0.jar")).unwrap(), b"NEW-VERSION");
    assert!(!mods.join("old-1.0.jar").exists() && mods.join("same.jar").is_file() && mods.join("mine.jar").is_file());
    assert!(mods.join("dead.jar.disabled").is_file() && !mods.join("dead.jar").exists());
    let i = e.store.get_instance("v").unwrap();
    assert_eq!((i.mc_version.as_str(), i.version_id.as_str(), i.loader.unwrap().version.as_str()), ("1.21", "fabric-loader-0.16.0-1.21", "0.16.0"));
    assert_eq!(worlds::copies(&e.ctx, "v", "Home").len(), 1);
    assert!(!snapshot::list(&e.ctx, "v").is_empty());
    assert!(verify::verify_instance(&e.ctx, &e.store, "v").await.unwrap().failures.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn curseforge_app_instance_is_copied_with_worlds() {
    use glass_launcher::transfer;
    let e = setup(CancellationToken::new());
    let src = e.root.path().join("other/My CF");
    for (f, d) in [("mods/alpha-1.0.jar", b"ALPHA-MOD-CONTENT".as_slice()), ("mods/off.jar.disabled", b"OFF"), ("saves/Home/level.dat", b"W"), ("config/a.toml", b"c"), ("options.txt", b"fov:0.5"), ("servers.dat", b"s"), ("logs/latest.log", b"l")] {
        let p = src.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, d).unwrap();
    }
    let meta = json!({"name": "My CF", "gameVersion": "1.20.1", "baseModLoader": {"name": "fabric-0.15.0-1.20.1"}, "installedAddons": [{"addonID": 1, "name": "Alpha", "installedFile": {"id": 11, "fileName": "alpha-1.0.jar"}}]});
    std::fs::write(src.join("minecraftinstance.json"), meta.to_string()).unwrap();
    let i = transfer::import(&e.ctx, &e.store, &src.to_string_lossy()).await.unwrap();
    assert_eq!((i.name.as_str(), i.mc_version.as_str(), i.version_id.as_str()), ("My CF", "1.20.1", "fabric-loader-0.15.0-1.20.1"));
    let g = e.ctx.paths.game_dir(&i.id);
    for f in ["mods/alpha-1.0.jar", "mods/off.jar.disabled", "saves/Home/level.dat", "config/a.toml", "options.txt", "servers.dat"] {
        assert!(g.join(f).is_file(), "{f}");
        assert!(src.join(f).is_file(), "the original {f} stays");
    }
    assert!(!g.join("logs").exists());
    let lock = modpack::load_lock(&e.ctx, &i.id).unwrap();
    let a = lock.iter().find(|x| x.file_name == "alpha-1.0.jar").unwrap();
    assert_eq!((a.project_id, a.file_id, a.name.as_str(), a.source.as_str()), (1, 11, "Alpha", "curseforge"));
    assert!(lock.iter().any(|x| x.file_name == "off.jar" && x.disabled));
    assert!(verify::verify_instance(&e.ctx, &e.store, &i.id).await.unwrap().failures.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_stops_install_and_cleans_up() {
    let token = CancellationToken::new();
    let e = setup(token.clone());
    e.srv.stall.store(true, Ordering::Relaxed);
    let t = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        t.cancel();
    });
    let t0 = Instant::now();
    let r = modpack::install_modpack(&e.ctx, &e.store, 100, 500, None).await;
    assert!(matches!(r, Err(Error::Cancelled)), "expected cancellation, got: {:?}", r.as_ref().err().map(|e| e.to_string()));
    assert!(t0.elapsed() < Duration::from_secs(5), "cancellation took {:?}", t0.elapsed());
    assert!(e.store.list_instances().is_empty());
    assert!(std::fs::read_dir(&e.ctx.paths.instances).unwrap().next().is_none(), "the instance was not cleaned up");
}

fn find<'a>(repos: &'a [String], query: &'a str, mc: Option<&'a str>) -> glass_launcher::providers::Search<'a> {
    glass_launcher::providers::Search { source: "github", kind: "modpack", query, offset: 0, limit: 24, mc, loader: None, sort: "popular", repos }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn github_repositories() {
    use glass_launcher::{providers, repo, updates};
    let e = setup(CancellationToken::new());
    // adding: a wrong name, a missing, an empty and a too new repository are refused and not saved
    for (r, why) in [("nonsense", "owner/name"), ("me/missing", "not found"), ("me/empty", "no modpacks"), ("me/newer", "newer list format")] {
        let err = repo::add(&e.ctx, &e.store, r).await.unwrap_err().to_string();
        assert!(err.contains(why), "{r}: {err}");
    }
    assert!(e.store.load_config().pack_repos.is_empty());
    let r = repo::add(&e.ctx, &e.store, "https://github.com/me/packs").await.unwrap();
    assert_eq!((r["name"].as_str(), r["packs"].as_u64()), (Some("My packs"), Some(2)));
    assert!(repo::add(&e.ctx, &e.store, "ME/packs").await.is_err(), "the same repository twice");
    repo::add(&e.ctx, &e.store, "me/rel").await.unwrap();

    // searching; a repository that stopped working does not hide the others
    let mut repos = e.store.load_config().pack_repos;
    assert_eq!(repos, ["me/packs", "me/rel"]);
    repos.push("me/missing".into());
    let (c, total) = providers::search(&e.ctx, "", &find(&repos, "", None)).await.unwrap();
    assert_eq!((total, c.iter().map(|c| c.id.as_str()).collect::<Vec<_>>()), (3, vec!["me/packs#one", "me/packs#broken", "me/rel#releases"]));
    assert!(c[0].logo.ends_with("/raw/me/packs/HEAD/one/logo.png"));
    assert_eq!(providers::search(&e.ctx, "", &find(&repos, "sky TECH", None)).await.unwrap().1, 1);
    let (c, _) = providers::search(&e.ctx, "", &find(&repos, "damaged", Some("1.20.1"))).await.unwrap();
    assert!(c.is_empty());

    // versions: newest first, unsafe addresses left out, server files are not packs
    let v = providers::versions(&e.ctx, "", "github", "modpack", "me/packs#one", None, None).await.unwrap();
    assert_eq!(v.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["2.0", "1.0"]);
    let v = providers::versions(&e.ctx, "", "github", "modpack", "me/rel#releases", None, None).await.unwrap();
    assert_eq!(v.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["v2"]);

    // a file that does not match its checksum is not installed and leaves nothing behind
    let req = |p: &str, v: &str| modpack::PackReq { source: "github".into(), project_id: p.into(), version_id: v.into(), name: None };
    assert!(modpack::install_pack(&e.ctx, &e.store, req("me/packs#broken", "1")).await.is_err());
    // no key: a clear message, nothing left behind
    e.store.update_config(|c| c.curseforge_api_key.clear()).unwrap();
    let err = modpack::install_pack(&e.ctx, &e.store, req("me/packs#one", "1.0")).await.err().unwrap().to_string();
    assert!(err.contains("free API key"), "{err}");
    assert!(e.store.list_instances().is_empty());
    assert_eq!(std::fs::read_dir(&e.ctx.paths.instances).unwrap().count(), 0);
    e.store.update_config(|c| c.curseforge_api_key = "test-key".into()).unwrap();

    // installing
    let res = modpack::install_pack(&e.ctx, &e.store, req("me/packs#one", "1.0")).await.unwrap();
    assert!(res.failures.is_empty());
    let id = res.instance.id.clone();
    let game = e.ctx.paths.game_dir(&id);
    for (n, d) in MODS {
        assert_eq!(std::fs::read(game.join("mods").join(n)).unwrap(), d, "mod {n}");
    }
    assert_eq!((res.instance.origin.as_str(), res.instance.pack_version.as_str(), res.instance.ram), ("github", "Pack One 1.0", None));

    // updating: the new version is offered, the removed mod goes away, the player's own stays
    std::fs::write(game.join("mods/mine.jar"), b"MINE").unwrap();
    let info = updates::check_pack(&e.ctx, &e.store, &id).await.unwrap();
    assert!(info.supported && info.available);
    assert_eq!(info.latest.unwrap().id, "2.0");
    let d = updates::update_pack(&e.ctx, &e.store, &id, "2.0", true, true).await.unwrap();
    assert_eq!(d.removed.len(), 1);
    assert!(!game.join("mods").join(MODS[1].0).exists());
    assert!(game.join("mods/mine.jar").exists());
    assert_eq!(std::fs::read_to_string(game.join("config/pack.txt")).unwrap(), "hello-config-2");
    let info = updates::check_pack(&e.ctx, &e.store, &id).await.unwrap();
    assert!(!info.available);
    assert_eq!(info.current_id, "2.0");

    repo::remove(&e.store, "me/packs").unwrap();
    assert_eq!(e.store.load_config().pack_repos, ["me/rel"]);
}

/// New versions of packs are noticed while the launcher is open, and each of them is announced once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn new_pack_versions_show_up_without_a_restart() {
    use glass_launcher::app::{App, Hooks};
    use glass_launcher::repo;
    let e = setup(CancellationToken::new());
    let events: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let start = || {
        let ev = events.clone();
        let hooks = Hooks { emit: Arc::new(move |n, v| ev.lock().unwrap().push((n.into(), v))), window: Arc::new(|_| {}), login: Arc::new(|_| tokio::sync::oneshot::channel().1) };
        App::new(e.ctx.paths.clone(), (*e.ctx.ep).clone(), hooks).unwrap()
    };
    // what one look brought: the announced versions, and the ids marked in the library (None = the list did not change)
    let take = || {
        let l = std::mem::take(&mut *events.lock().unwrap());
        let new: Vec<String> = l.iter().filter(|x| x.0 == "pack:new").flat_map(|x| x.1.as_array().unwrap().clone()).map(|v| format!("{} {}", v["id"].as_str().unwrap(), v["version"].as_str().unwrap())).collect();
        let marked: Option<Vec<String>> = l.iter().rev().find(|x| x.0 == "instances").map(|x| x.1.as_array().unwrap().iter().filter(|i| i["packUpdate"] == true).map(|i| i["id"].as_str().unwrap().to_string()).collect());
        (new, marked)
    };
    let publish = |path: &str, v: Value| {
        e.srv.live.lock().unwrap().insert(path.into(), serde_json::to_vec(&v).unwrap());
    };
    let list = "/raw/me/packs/HEAD/modpacks.json";
    let index = |v: &[&str]| json!({"formatVersion": 1, "name": "My packs", "packs": [{"id": "one", "name": "Pack One", "versions": v.iter().map(|x| json!({"version": x, "date": format!("2026-0{}-01", &x[..1]), "minecraft": "1.20.1", "loader": "fabric", "file": if *x == "1.0" { "one/pack 1.zip" } else { "one/pack2.zip" }})).collect::<Vec<_>>()}]});
    let cf = |ids: &[u64]| json!({"data": ids.iter().map(|i| json!({"id": i, "modId": 100, "displayName": format!("Test Pack {i}"), "fileName": "pack.zip", "fileDate": format!("2026-01-{:02}T00:00:00Z", i - 490), "releaseType": 1, "isAvailable": true, "downloadUrl": format!("{}/cdn/pack.zip", e.srv.base), "gameVersions": ["1.20.1", "Fabric"]})).collect::<Vec<_>>(), "pagination": {"totalCount": ids.len()}});
    publish(list, index(&["1.0"]));
    publish("/cf/mods/100/files", cf(&[500]));
    let req = |s: &str, p: &str, v: &str, n: &str| modpack::PackReq { source: s.into(), project_id: p.into(), version_id: v.into(), name: Some(n.into()) };
    let gh = modpack::install_pack(&e.ctx, &e.store, req("github", "me/packs#one", "1.0", "Mine")).await.unwrap().instance.id;
    let curse = modpack::install_pack(&e.ctx, &e.store, req("curseforge", "100", "500", "Curse")).await.unwrap().instance.id;
    modpack::create_instance(&e.ctx, &e.store, "Own", "1.20.1", None, None).await.unwrap();

    let app = start();
    app.check_packs().await;
    assert_eq!(take(), (vec![], None), "nothing new yet");

    // the author publishes a version on GitHub: the next look finds it, the one after that does not repeat the message
    publish(list, index(&["2.0", "1.0"]));
    repo::forget("me/packs#one"); // = five minutes later
    app.check_packs().await;
    assert_eq!(take(), (vec![format!("{gh} 2.0")], Some(vec![gh.clone()])));
    app.check_packs().await;
    assert_eq!(take(), (vec![], None));

    // the same on CurseForge
    publish("/cf/mods/100/files", cf(&[500, 501]));
    app.check_packs().await;
    let (new, marked) = take();
    assert_eq!((new, marked.unwrap().len()), (vec![format!("{curse} 501")], 2));

    // no internet: what is known stays
    e.srv.live.lock().unwrap().insert(list.into(), b"<html>error</html>".to_vec());
    repo::forget("me/packs#one");
    app.check_packs().await;
    assert_eq!(take(), (vec![], None));
    publish(list, index(&["2.0", "1.0"]));

    // after a restart the marker is back, the message is not
    let app = start();
    app.check_packs().await;
    let (new, marked) = take();
    assert_eq!((new, marked.unwrap().len()), (vec![], 2));

    // updating clears the marker of this instance, and a still newer version is announced again
    let r = app.handle("update:pack", json!({"id": gh, "versionId": "2.0", "apply": true})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(take().1, Some(vec![curse.clone()]));
    app.check_packs().await;
    assert_eq!(take(), (vec![], None));
    publish(list, index(&["3.0", "2.0", "1.0"]));
    // the player opens the update window: fresh data, and no message about what is on the screen anyway
    let r = app.handle("update:checkPack", json!({"id": gh, "fresh": true})).await;
    assert_eq!((r["data"]["available"].as_bool(), r["data"]["latest"]["id"].as_str()), (Some(true), Some("3.0")), "{r}");
    app.check_packs().await;
    let (new, marked) = take();
    assert_eq!((new, marked.unwrap().len()), (vec![], 2));
}
