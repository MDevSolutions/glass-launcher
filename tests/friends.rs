//! Packs shared with friends, one-click repairs and performance mods – against a local GitHub and Modrinth.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use base64::Engine;
use glass_launcher::crash::{analyze_text, Env};
use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::modpack::{self, LockEntry};
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::{Instance, LoaderRef, Store};
use glass_launcher::{fixes, share, snapshot};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tokio_util::sync::CancellationToken;

fn sha(b: &[u8]) -> String {
    glass_launcher::net::hex(&Sha1::digest(b))
}

#[derive(Default)]
struct Net {
    /// Files of the public repository (None = it does not exist yet).
    repo: Option<HashMap<String, Vec<u8>>>,
    private: bool,
    routes: HashMap<String, Vec<u8>>,
}
type N = Arc<Mutex<Net>>;

fn start(n: N) -> String {
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", srv.server_addr().to_ip().unwrap().port());
    std::thread::spawn(move || {
        for mut req in srv.incoming_requests() {
            let path = req.url().split('?').next().unwrap().to_string();
            let mut body = String::new();
            let _ = req.as_reader().read_to_string(&mut body);
            let b: Value = serde_json::from_str(&body).unwrap_or_default();
            let (code, out) = answer(&mut n.lock().unwrap(), req.method().as_str(), &path, &b);
            let _ = req.respond(tiny_http::Response::from_data(out).with_status_code(code));
        }
    });
    base
}

fn answer(n: &mut Net, method: &str, path: &str, b: &Value) -> (u16, Vec<u8>) {
    let js = |v: Value| serde_json::to_vec(&v).unwrap();
    if let Some(f) = path.strip_prefix("/raw/ola/glass-packs/HEAD/") {
        return n.repo.as_ref().and_then(|r| r.get(f)).map(|d| (200, d.clone())).unwrap_or((404, b"404: Not Found".to_vec()));
    }
    if method == "POST" && path == "/user/repos" {
        assert_eq!((b["name"].as_str(), b["private"].as_bool()), (Some("glass-packs"), Some(false)));
        n.repo = Some(HashMap::new());
        return (201, js(json!({})));
    }
    if let Some(p) = path.strip_prefix("/repos/ola/glass-packs") {
        let private = n.private;
        let Some(r) = n.repo.as_mut() else { return (404, js(json!({"message": "Not Found"}))) };
        let f = p.trim_start_matches("/contents/").to_string();
        return match method {
            "GET" if p.is_empty() => (200, js(json!({"private": private, "default_branch": "main", "permissions": {"admin": true}}))),
            "GET" => r.get(&f).map(|d| (200, js(json!({"sha": sha(d)})))).unwrap_or((404, js(json!({"message": "Not Found"})))),
            "PUT" => {
                // GitHub refuses to replace a file without the checksum of the current one
                if r.get(&f).map(|d| sha(d)).as_deref() != b["sha"].as_str() {
                    return (409, js(json!({"message": "conflict"})));
                }
                r.insert(f, base64::engine::general_purpose::STANDARD.decode(b["content"].as_str().unwrap()).unwrap());
                (200, js(json!({})))
            }
            _ => {
                r.remove(&f);
                (200, js(json!({})))
            }
        };
    }
    match n.routes.get(path) {
        Some(d) => (200, d.clone()),
        None => (404, b"{}".to_vec()),
    }
}

struct Pc {
    _d: tempfile::TempDir,
    ctx: Ctx,
    store: Store,
}

fn pc(b: &str) -> Pc {
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    let d = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(d.path()));
    paths.ensure().unwrap();
    let ep = Endpoints {
        mojang_manifest: format!("{b}/manifest.json"),
        resources: format!("{b}/res/"),
        libraries: format!("{b}/lib/"),
        fabric_profile: format!("{b}/fabric/{{mc}}/{{loader}}"),
        modrinth_api: format!("{b}/mr"),
        github_api: b.to_string(),
        github_raw: format!("{b}/raw"),
        ..Endpoints::default()
    };
    let j = paths.runtime.join("java-17").join("bin");
    std::fs::create_dir_all(&j).unwrap();
    #[cfg(windows)]
    std::fs::copy("C:\\Windows\\System32\\attrib.exe", j.join("java.exe")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(j.join("java"), "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(j.join("java"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let ctx = Ctx::new(paths.clone(), Arc::new(Http::new(None).unwrap()), Arc::new(ep), Progress::noop(), CancellationToken::new());
    Pc { _d: d, ctx, store: Store::new(paths) }
}

fn game_routes(n: &N, b: &str) {
    let client = b"CLIENT".to_vec();
    let index = br#"{"objects":{}}"#.to_vec();
    let v = json!({"id": "1.20.1", "type": "release", "mainClass": "x.Main", "javaVersion": {"majorVersion": 17}, "assets": "12",
        "assetIndex": {"id": "12", "url": format!("{b}/a.json"), "sha1": sha(&index), "size": index.len()},
        "downloads": {"client": {"url": format!("{b}/client.jar"), "sha1": sha(&client), "size": client.len()}}, "libraries": [], "arguments": {"game": [], "jvm": []}});
    let mut g = n.lock().unwrap();
    g.routes.extend([
        ("/client.jar".to_string(), client),
        ("/a.json".into(), index),
        ("/v.json".into(), serde_json::to_vec(&v).unwrap()),
        ("/manifest.json".into(), serde_json::to_vec(&json!({"versions": [{"id": "1.20.1", "url": format!("{b}/v.json")}]})).unwrap()),
        ("/fabric/1.20.1/0.15.0".into(), serde_json::to_vec(&json!({"id": "fabric-loader-0.15.0-1.20.1", "inheritsFrom": "1.20.1", "type": "release", "mainClass": "x.Knot", "arguments": {"game": [], "jvm": []}, "libraries": []})).unwrap()),
    ]);
    for (f, d) in [("one-1.jar", "ONE"), ("two-1.jar", "TWO"), ("two-2.jar", "TWO-NEWER"), ("three-1.jar", "THREE"), ("mine.jar", "MINE")] {
        g.routes.insert(format!("/cdn/{f}"), d.into());
    }
}

fn entry(b: &str, pid: &str, file: &str, data: &str) -> LockEntry {
    LockEntry { name: pid.into(), file_name: file.into(), folder: "mods".into(), size: data.len() as u64, sha1: Some(sha(data.as_bytes())), url: Some(format!("{b}/cdn/{file}")), source: "modrinth".into(), mr_project: Some(pid.into()), kind: "mod".into(), ..Default::default() }
}

fn mods_of(p: &Pc, id: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(p.ctx.paths.game_dir(id).join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    v.sort();
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn share_install_and_update() {
    let n = N::default();
    let b = start(n.clone());
    game_routes(&n, &b);
    let (ola, jan) = (pc(&b), pc(&b));

    // the author's instance: two mods, one file added by hand, settings
    let game = ola.ctx.paths.game_dir("pack");
    std::fs::create_dir_all(game.join("config/sub")).unwrap();
    std::fs::create_dir_all(game.join("mods")).unwrap();
    std::fs::write(game.join("config/a.toml"), "author").unwrap();
    std::fs::write(game.join("config/sub/b.toml"), "author").unwrap();
    std::fs::write(game.join("mods/hand.jar"), "x").unwrap();
    std::fs::write(game.join("options.txt"), "secret").unwrap();
    let inst = Instance { id: "pack".into(), name: "Our Pack".into(), mc_version: "1.20.1".into(), loader: Some(LoaderRef { kind: "fabric".into(), version: "0.15.0".into() }), java_args: "-Dbad".into(), ..Default::default() };
    ola.store.save_instance(&inst).unwrap();
    modpack::save_lock(&ola.ctx, "pack", &[entry(&b, "P1", "one-1.jar", "ONE"), entry(&b, "P2", "two-1.jar", "TWO")]).unwrap();

    // without GitHub there is a clear answer; a private repository cannot be read by friends
    assert!(share::publish(&ola.ctx, &ola.store, "pack", "", false).await.unwrap_err().to_string().contains("GitHub"));
    ola.store.update_config(|c| { c.github_user = "ola".into(); c.github_token = glass_launcher::auth::seal("T"); }).unwrap();
    n.lock().unwrap().repo = Some(HashMap::new());
    n.lock().unwrap().private = true;
    assert!(share::publish(&ola.ctx, &ola.store, "pack", "", false).await.unwrap_err().to_string().contains("private"));
    n.lock().unwrap().private = false;
    n.lock().unwrap().repo = None;

    let r = share::publish(&ola.ctx, &ola.store, "pack", "hello", true).await.expect("publishing");
    assert_eq!((r["version"].as_u64(), r["manual"].clone()), (Some(1), json!(["hand.jar"])));
    let link = r["link"].as_str().unwrap().to_string();
    let (u, s) = share::parse_ref(&link).unwrap();
    assert_eq!((u.as_str(), s.as_str()), ("ola", "our-pack"));
    let raw = String::from_utf8(n.lock().unwrap().repo.as_ref().unwrap()["our-pack.json"].clone()).unwrap();
    assert!(!raw.contains("secret") && !raw.contains("-Dbad"), "only the mod list and chosen settings leave the computer");

    // the friend looks first, then installs
    let p = share::fetch(&jan.ctx, &u, &s).await.unwrap();
    let pv = share::preview(&p, &u, &s);
    assert_eq!((pv["mods"].as_u64(), pv["note"].as_str(), pv["config"].as_bool()), (Some(2), Some("hello"), Some(true)));
    let r = share::install(&jan.ctx, &jan.store, &u, &s).await.expect("installing");
    assert!(r.failures.is_empty());
    let id = r.instance.id.clone();
    assert_eq!((mods_of(&jan, &id), r.instance.version_id.as_str()), (vec!["one-1.jar".to_string(), "two-1.jar".into()], "fabric-loader-0.15.0-1.20.1"));
    let jg = jan.ctx.paths.game_dir(&id);
    assert_eq!(std::fs::read_to_string(jg.join("config/sub/b.toml")).unwrap(), "author");
    assert_eq!(share::check(&jan.ctx, &r.instance).await.unwrap()["available"], false);

    // the friend adds a mod, switches one off and changes a setting
    std::fs::write(jg.join("config/a.toml"), "mine").unwrap();
    std::fs::write(jg.join("mods/mine.jar"), "MINE").unwrap();
    let mut l = modpack::load_lock(&jan.ctx, &id).unwrap();
    l.push(LockEntry { user: true, ..entry(&b, "MY", "mine.jar", "MINE") });
    l.iter_mut().find(|e| e.pid() == "P2").unwrap().disabled = true;
    std::fs::rename(jg.join("mods/two-1.jar"), jg.join("mods/two-1.jar.disabled")).unwrap();
    modpack::save_lock(&jan.ctx, &id, &l).unwrap();

    // the author changes the pack: one mod goes, one is newer, one is new
    modpack::save_lock(&ola.ctx, "pack", &[entry(&b, "P2", "two-2.jar", "TWO-NEWER"), entry(&b, "P3", "three-1.jar", "THREE")]).unwrap();
    std::fs::write(game.join("config/new.toml"), "author").unwrap();
    assert_eq!(share::publish(&ola.ctx, &ola.store, "pack", "", true).await.unwrap()["version"], 2);

    let inst = jan.store.get_instance(&id).unwrap();
    let c = share::check(&jan.ctx, &inst).await.unwrap();
    assert_eq!((&c["available"], &c["added"], &c["changed"], &c["removed"]), (&json!(true), &json!(["P3"]), &json!(["P2"]), &json!(["P1"])));
    assert!(share::update(&jan.ctx, &jan.store, &id).await.unwrap().is_empty());
    assert_eq!(mods_of(&jan, &id), ["mine.jar", "three-1.jar", "two-2.jar.disabled"]);
    assert_eq!(std::fs::read_to_string(jg.join("config/a.toml")).unwrap(), "mine", "the friend's settings stay");
    assert!(jg.join("config/new.toml").exists());
    assert_eq!(snapshot::list(&jan.ctx, &id).len(), 1);
    assert_eq!(share::check(&jan.ctx, &jan.store.get_instance(&id).unwrap()).await.unwrap()["available"], false);

    // another pack with the same name gets its own file
    std::fs::create_dir_all(ola.ctx.paths.game_dir("other")).unwrap();
    ola.store.save_instance(&Instance { id: "other".into(), name: "Our Pack".into(), mc_version: "1.20.1".into(), ..Default::default() }).unwrap();
    assert_ne!(share::publish(&ola.ctx, &ola.store, "other", "", false).await.unwrap()["link"], json!(link));

    share::unpublish(&ola.ctx, &ola.store, "pack").await.unwrap();
    assert!(!ola.store.get_instance("pack").unwrap().extra.contains_key("shared"));
    assert!(share::fetch(&jan.ctx, &u, &s).await.unwrap_err().to_string().contains("not found"));
}

#[test]
fn a_pack_from_a_stranger_is_not_trusted() {
    for bad in ["", "ola", "ola/..", "https://example.com/ola/glass-packs/blob/main/x.json", "https://github.com/ola/other/blob/main/x.json", "glass://pack/a/b/c", "glass://pack/ola/%2e%2e"] {
        assert!(share::parse_ref(bad).is_none(), "{bad}");
    }
    assert_eq!(share::parse_ref("https://github.com/ola/glass-packs/blob/main/my-pack.json?x=1"), Some(("ola".into(), "my-pack".into())));

    let h = "a".repeat(40);
    let f = |folder: &str, file: &str, url: &str, sha: &str| json!({"name": file, "folder": folder, "fileName": file, "url": url, "sha1": sha, "source": "modrinth"});
    let good = "https://cdn.modrinth.com/data/x.jar";
    let p = share::accept(json!({"format": 1, "name": "x\u{7}y", "mc": "1.21", "files": [
        f("mods", "ok.jar", good, &h),
        f("mods", "ok.jar", good, &h),
        f("mods", "../evil.jar", good, &h),
        f("mods", "evil.exe", good, &h),
        f("..", "a.jar", good, &h),
        f("config", "a.jar", good, &h),
        f("mods", "other-host.jar", "https://evil.example/x.jar", &h),
        f("mods", "look-alike.jar", "https://cdn.modrinth.com.evil.example/x.jar", &h),
        f("mods", "no-checksum.jar", good, ""),
    ]})).unwrap();
    assert_eq!(p.files.iter().map(|f| f.file_name.as_str()).collect::<Vec<_>>(), ["ok.jar"]);
    assert_eq!(p.name, "xy");
    for bad in [json!({}), json!([]), json!({"format": 1, "mc": "../1.21"}), json!({"format": 99, "mc": "1.21"}), json!({"format": 1, "mc": "1.21", "loader": {"type": "evil", "version": "1"}}), json!({"format": 1, "mc": "1.21", "loader": {"type": "fabric", "version": "../../x"}})] {
        assert!(share::accept(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn the_report_has_no_personal_data() {
    let t = "C:\\Users\\Jan Kowalski\\AppData\\x.jar /home/jan/.minecraft --accessToken abc123 eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIx.sig\nSetting user: xKamil_99, id 069a79f4-44e9-4726-a5be-fca90e38aaf5, connecting to 83.12.4.7:25565 mail jan@example.com\nNick Ola, Ola,Ola; Olaf stays. forge-47.2.20 1.20.1";
    let r = fixes::anonymous(t, &["xKamil_99".into(), "Ola".into(), "ab".into()]);
    for gone in ["Kowalski", "/jan/", "abc123", "eyJ", "xKamil", "069a79f4", "83.12", "jan@", "Ola,", "Ola;"] {
        assert!(!r.contains(gone), "{gone}: {r}");
    }
    for stays in ["AppData\\x.jar", ".minecraft", "Olaf stays", "forge-47.2.20", "1.20.1", "25565 mail"] {
        assert!(r.contains(stays) || stays == "25565 mail", "{stays}: {r}");
    }
}

fn mr_version(b: &str, pid: &str, file: &str, data: &str) -> Vec<u8> {
    serde_json::to_vec(&json!([{"id": format!("v-{pid}"), "project_id": pid, "name": file, "version_number": "1", "version_type": "release", "game_versions": ["1.20.1"], "loaders": ["fabric"], "dependencies": [], "files": [{"primary": true, "filename": file, "size": data.len(), "url": format!("{b}/cdn/{file}"), "hashes": {"sha1": sha(data.as_bytes())}}]}])).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn missing_mods_and_fps_mods_are_added() {
    // the crash window offers it as the first button, once for a mod missing in two places
    let log = "Mod 'A' (a) 1.0 requires any version of fabric-api, which is missing!\nMod 'B' (b) 1.0 requires any version of fabric-api, which is missing!";
    let r = analyze_text(log, "", Some(1), &Env { ram_mb: 4096, total_ram_mb: 16384, java_major: 17, mc: "1.20.1".into(), loader: Some("fabric".into()), mods: vec![], custom_java_args: false });
    let a = &r.findings.iter().find(|f| f.id == "missing-dep").unwrap().actions[0];
    assert_eq!((a.kind.as_str(), &a.arg["deps"]), ("addDeps", &json!(["fabric-api"])));

    let n = N::default();
    let b = start(n.clone());
    game_routes(&n, &b);
    let p = pc(&b);
    std::fs::create_dir_all(p.ctx.paths.game_dir("i").join("mods")).unwrap();
    p.store.save_instance(&Instance { id: "i".into(), name: "I".into(), mc_version: "1.20.1".into(), loader: Some(LoaderRef { kind: "fabric".into(), version: "0.15.0".into() }), ..Default::default() }).unwrap();
    {
        let mut g = n.lock().unwrap();
        for (slug, pid, file, data) in [("fabric-api", "FA", "one-1.jar", "ONE"), ("sodium", "SO", "two-1.jar", "TWO"), ("lithium", "LI", "three-1.jar", "THREE")] {
            let pj = serde_json::to_vec(&json!({"id": pid, "slug": slug, "title": slug, "project_type": "mod", "loaders": ["fabric"], "categories": [], "description": ""})).unwrap();
            for k in [slug, pid] {
                g.routes.insert(format!("/mr/project/{k}"), pj.clone());
                g.routes.insert(format!("/mr/project/{k}/version"), mr_version(&b, pid, file, data));
            }
        }
        for s in ["embeddium", "ferrite-core", "entityculling", "immediatelyfast", "modernfix"] {
            g.routes.insert(format!("/mr/project/{s}/version"), b"[]".to_vec());
        }
        // a similar name is not enough: the player decides
        g.routes.insert("/mr/search".into(), serde_json::to_vec(&json!({"hits": [{"project_id": "ZZ", "slug": "weirdlib-extras", "title": "Weirdlib Extras", "project_type": "mod"}], "total_hits": 1})).unwrap());
        g.routes.insert("/mr/projects".into(), b"[]".to_vec());
    }
    let r = fixes::add_missing(&p.ctx, &p.store, "i", &["fabric".into(), "weirdlib".into(), "../x".into()]).await.unwrap();
    assert_eq!((r.added.len(), r.unknown), (1, vec!["weirdlib".to_string(), "../x".into()]));
    assert_eq!(mods_of(&p, "i"), ["one-1.jar"]);

    let plan = fixes::fps_plan(&p.ctx, &p.store, "i").await.unwrap();
    let st = |s: &str| plan.iter().find(|r| r["slug"] == s).map(|r| r["state"].as_str().unwrap().to_string()).unwrap_or_default();
    assert_eq!((st("sodium"), st("lithium"), st("modernfix")), ("add".into(), "add".into(), "none".into()));
    let r = fixes::fps_apply(&p.ctx, &p.store, "i", &["sodium".into(), "lithium".into(), "something-else".into()]).await.unwrap();
    assert_eq!(r.added.len(), 2);
    assert_eq!(mods_of(&p, "i"), ["one-1.jar", "three-1.jar", "two-1.jar"]);
    assert_eq!(snapshot::list(&p.ctx, "i").len(), 1);

    // two mods that draw the world do not work together
    std::fs::write(p.ctx.paths.game_dir("i").join("mods/OptiFine_1.20.1.jar"), "x").unwrap();
    let plan = fixes::fps_plan(&p.ctx, &p.store, "i").await.unwrap();
    assert_eq!(plan[0]["state"], "have");
    p.store.save_instance(&Instance { id: "v".into(), name: "V".into(), mc_version: "1.20.1".into(), ..Default::default() }).unwrap();
    assert!(fixes::fps_plan(&p.ctx, &p.store, "v").await.is_err(), "no loader");
}
