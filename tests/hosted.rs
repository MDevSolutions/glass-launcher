//! The player's own server. This program is a test and, started with `nogui` as Java would be, also a pretend server –
//! that is why it has its own `main` instead of the usual test harness.
use std::collections::HashMap;
use std::io::{BufRead, Cursor, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::hosting::{self, Hub, Req};
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::{Instance, LoaderRef, Store};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tokio_util::sync::CancellationToken;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "nogui") {
        return pretend(&args);
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(creating());
    rt.block_on(running());
    println!("test result: ok. 2 passed (own servers)");
}

fn pretend(args: &[String]) {
    println!("args {}", args[1..].join(" "));
    std::io::stdout().write_all(b"odd \xff\xfe bytes\n").unwrap();
    println!("[12:00:00] [Server thread/INFO]: Done (1.0s)! For help, type \"help\"");
    for l in std::io::stdin().lock().lines().map_while(Result::ok) {
        println!("> {l}");
        if l == "stop" {
            std::fs::write("saved.txt", "world").unwrap();
            return;
        }
        if l == "crash" {
            std::process::exit(3);
        }
    }
}

fn sha(b: &[u8]) -> String {
    glass_launcher::net::hex(&Sha1::digest(b))
}

fn jar(name: &str, text: &str) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
    w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
    w.write_all(text.as_bytes()).unwrap();
    w.finish().unwrap().into_inner()
}

fn serve(routes: HashMap<String, Vec<u8>>, srv: tiny_http::Server) {
    std::thread::spawn(move || {
        for r in srv.incoming_requests() {
            let d = routes.get(r.url().split('?').next().unwrap()).cloned();
            let c = if d.is_some() { 200 } else { 404 };
            let _ = r.respond(tiny_http::Response::from_data(d.unwrap_or_default()).with_status_code(c));
        }
    });
}

async fn creating() {
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let b = format!("http://127.0.0.1:{}", srv.server_addr().to_ip().unwrap().port());
    let server = b"SERVER-JAR".to_vec();
    let client_mod = jar("fabric.mod.json", r#"{"id":"hud","environment":"client"}"#);
    let known_client = jar("fabric.mod.json", r#"{"id":"shaders"}"#);
    let both = jar("fabric.mod.json", r#"{"id":"lib","environment":"*"}"#);
    let v = |id: &str| json!({"id": id, "type": "release", "javaVersion": {"majorVersion": 17}, "downloads": {"server": {"url": format!("{b}/server.jar"), "sha1": sha(&server), "size": server.len()}}, "libraries": []});
    let js = |v: Value| serde_json::to_vec(&v).unwrap();
    serve(
        HashMap::from([
            ("/manifest.json".to_string(), js(json!({"versions": [{"id": "1.20.1", "url": format!("{b}/v.json")}]}))),
            ("/v.json".into(), js(v("1.20.1"))),
            ("/server.jar".into(), server.clone()),
            ("/installers".into(), js(json!([{"version": "1.0.1", "stable": true}]))),
            ("/loader/1.20.1/0.15.0/1.0.1/server/jar".into(), b"FABRIC-SERVER".to_vec()),
            ("/mr/version_files".into(), js(json!({sha(&known_client): {"project_id": "SH"}, sha(&both): {"project_id": "LIB"}}))),
            ("/mr/projects".into(), js(json!([{"id": "SH", "server_side": "unsupported"}, {"id": "LIB", "server_side": "required"}]))),
        ]),
        srv,
    );
    let d = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(d.path()));
    paths.ensure().unwrap();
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
    let ep = Endpoints { mojang_manifest: format!("{b}/manifest.json"), fabric_installers: format!("{b}/installers"), fabric_loaders: format!("{b}/loader/{{mc}}"), modrinth_api: format!("{b}/mr"), ..Endpoints::default() };
    let ctx = Ctx::new(paths.clone(), Arc::new(Http::new(None).unwrap()), Arc::new(ep), Progress::noop(), CancellationToken::new());
    let store = Store::new(paths.clone());
    let game = paths.game_dir("i");
    for (f, c) in [("mods/hud.jar", client_mod), ("mods/shaders.jar", known_client), ("mods/lib.jar", both.clone()), ("mods/off.jar.disabled", both), ("config/a.toml", b"x".to_vec()), ("saves/My World/level.dat", b"LEVEL".to_vec()), ("saves/My World/session.lock", b"1".to_vec())] {
        std::fs::create_dir_all(game.join(f).parent().unwrap()).unwrap();
        std::fs::write(game.join(f), c).unwrap();
    }
    let mut inst = Instance { id: "i".into(), name: "Świat Oli".into(), mc_version: "1.20.1".into(), ..Default::default() };
    store.save_instance(&inst).unwrap();

    let mut q = Req { instance: "i".into(), ram: 3072, port: 25570, online_mode: true, difficulty: "hard".into(), gamemode: "nonsense".into(), ..Default::default() };
    assert!(hosting::create(&ctx, &store, &q).await.is_err(), "no server without the player accepting the EULA");
    assert!(hosting::list(&paths).is_empty());
    q.eula = true;

    // without mods
    let c = hosting::create(&ctx, &store, &q).await.unwrap();
    let dir = hosting::dir(&paths, &c.server.id).unwrap();
    assert_eq!(std::fs::read(dir.join("server.jar")).unwrap(), server);
    assert!(!dir.join("mods").exists());
    let props = std::fs::read_to_string(dir.join("server.properties")).unwrap();
    for l in ["server-port=25570", "online-mode=true", "difficulty=hard", "gamemode=survival", "motd=\\u015Awiat Oli"] {
        assert!(props.lines().any(|x| x == l), "{l}: {props}");
    }

    // Fabric, with a world: mods only for the game stay out
    inst.loader = Some(LoaderRef { kind: "fabric".into(), version: "0.15.0".into() });
    store.save_instance(&inst).unwrap();
    q.world = "My World".into();
    q.online_mode = false;
    let c = hosting::create(&ctx, &store, &q).await.unwrap();
    let dir = hosting::dir(&paths, &c.server.id).unwrap();
    let mut sk = c.skipped.clone();
    sk.sort();
    assert_eq!((sk, c.server.run.as_str()), (vec!["hud.jar".to_string(), "shaders.jar".into()], "fabric-server-launch.jar"));
    assert_eq!(std::fs::read_dir(dir.join("mods")).unwrap().count(), 1);
    assert!(dir.join("mods/lib.jar").exists() && dir.join("config/a.toml").exists() && dir.join("world/level.dat").exists() && !dir.join("world/session.lock").exists());
    assert_eq!(hosting::list(&paths).len(), 2, "same name, separate folders");

    // settings change only what they should; what the player wrote by hand stays
    std::fs::OpenOptions::new().append(true).open(dir.join("server.properties")).unwrap().write_all(b"view-distance=7\n").unwrap();
    hosting::update(&paths, &c.server.id, &json!({"port": 25571, "ram": 2048})).unwrap();
    let props = std::fs::read_to_string(dir.join("server.properties")).unwrap();
    assert!(props.contains("server-port=25571\n") && props.contains("view-distance=7") && props.contains("online-mode=false") && !props.contains("25570"));
    assert!(hosting::update(&paths, &c.server.id, &json!({"port": 80})).is_err());
    assert!(hosting::get(&paths, "../i").is_err());

    // the world goes back to the instance under a new name
    let w = hosting::world_out(&ctx, &c.server.id, "i").unwrap();
    assert!(game.join("saves").join(&w).join("level.dat").exists() && game.join("saves/My World/level.dat").exists());

    // a world that is not there: nothing is left behind
    q.world = "Nope".into();
    let _ = hosting::create(&ctx, &store, &q).await.map(|_| panic!("a missing world must be an error"));
    assert_eq!(std::fs::read_dir(hosting::root(&paths)).unwrap().count(), 2);
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(20), "waiting for: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn running() {
    let d = tempfile::tempdir().unwrap();
    let paths = Paths::new(d.path());
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let h = hosting::Hosted { id: "s".into(), name: "S".into(), ram: 1024, port, run: "server.jar".into(), jvm: vec!["-Dx=1".into()], ..Default::default() };
    let dir = hosting::dir(&paths, "s").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let ev: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let e2 = ev.clone();
    let emit: hosting::Emit = Arc::new(move |n: &str, v: Value| e2.lock().unwrap().push((n.into(), v)));
    let exe = std::env::current_exe().unwrap();
    let hub = Hub::default();

    // a taken port is said right away
    let taken = std::net::TcpListener::bind(("0.0.0.0", port)).unwrap();
    assert!(hub.start(&paths, &h, &exe, emit.clone()).await.unwrap_err().to_string().contains("taken"));
    drop(taken);

    hub.start(&paths, &h, &exe, emit.clone()).await.unwrap();
    assert!(hub.start(&paths, &h, &exe, emit.clone()).await.is_err(), "twice");
    until("ready", || hub.state("s")["ready"] == true).await;
    let l = hub.lines("s").join("\n");
    assert!(l.contains("args -Xmx1024M -Xms512M -Dfile.encoding=UTF-8 -Dx=1 -jar server.jar nogui") && l.contains("odd "), "{l}");
    hub.command("s", "/say hi\nstop").unwrap();
    until("command", || hub.lines("s").iter().any(|l| l == "> say histop")).await;
    hub.stop("s").unwrap();
    until("stop", || !hub.any()).await;
    assert_eq!(std::fs::read_to_string(dir.join("saved.txt")).unwrap(), "world");
    until("event", || ev.lock().unwrap().iter().any(|e| e.0 == "hosted" && e.1["running"] == false && e.1["failed"] == false)).await;
    assert!(hub.command("s", "say x").is_err());

    // a crash is told to the player
    hub.start(&paths, &h, &exe, emit.clone()).await.unwrap();
    until("ready", || hub.state("s")["ready"] == true).await;
    hub.command("s", "crash").unwrap();
    until("crash", || ev.lock().unwrap().iter().any(|e| e.0 == "toast" && e.1["kind"] == "error")).await;

    // closing the launcher ends servers properly
    std::fs::remove_file(dir.join("saved.txt")).unwrap();
    until("gone", || !hub.any()).await;
    hub.start(&paths, &h, &exe, emit).await.unwrap();
    until("ready", || hub.state("s")["ready"] == true).await;
    let h2 = hub.clone();
    tokio::task::spawn_blocking(move || h2.stop_all(Duration::from_secs(10))).await.unwrap();
    assert!(!hub.any() && dir.join("saved.txt").exists());
}
