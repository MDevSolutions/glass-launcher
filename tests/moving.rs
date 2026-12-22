//! Moving in: several accounts, skins, shared game settings, instances of other launchers.
use std::path::Path;
use std::sync::{Arc, Mutex};

use glass_launcher::app::{App, Hooks};
use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::{Account, Config, Instance, Store};
use glass_launcher::{accounts, foreign, gameopts, skin, transfer};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

fn setup(ep: Endpoints) -> (tempfile::TempDir, Ctx, Store) {
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    let dir = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(dir.path()));
    paths.ensure().unwrap();
    let ctx = Ctx::new(paths.clone(), Arc::new(Http::new(None).unwrap()), Arc::new(ep), Progress::noop(), CancellationToken::new());
    let store = Store::new(paths);
    for id in ["a", "b"] {
        std::fs::create_dir_all(ctx.paths.game_dir(id)).unwrap();
        store.save_instance(&Instance { id: id.into(), name: id.into(), mc_version: "1.21".into(), ..Default::default() }).unwrap();
    }
    (dir, ctx, store)
}

fn put(p: &Path, t: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, t).unwrap();
}

#[test]
fn accounts_switch_and_keep_their_own_sessions() {
    // a configuration from before 3.7: one account, no list
    let mut c = Config { ms_session: "raw:one".into(), account: Account { kind: "microsoft".into(), name: "One".into(), uuid: Some("u1".into()) }, nicks: vec!["Nick".into()], ..Default::default() };
    assert_eq!(accounts::list(&c).len(), 1);
    accounts::signed_in(&mut c, "Two", "u2", "raw:two".into());
    assert_eq!((c.account.name.as_str(), c.ms_session.as_str(), accounts::list(&c).len()), ("Two", "raw:two", 2));
    assert!(accounts::switch(&mut c, Some("u1")));
    assert_eq!((c.account.name.as_str(), c.ms_session.as_str()), ("One", "raw:one"));
    assert!(!accounts::switch(&mut c, Some("nope")));

    // a refresh that ends after the player switched must not swap sessions
    accounts::refreshed(&mut c, "Two", "u2", "raw:two-new".into());
    assert_eq!((c.account.name.as_str(), c.ms_session.as_str()), ("One", "raw:one"));
    // … nor pull the player out of an offline nick
    c.account = Account { kind: "offline".into(), name: "Nick".into(), uuid: None };
    accounts::refreshed(&mut c, "OneRenamed", "u1", "raw:one-new".into());
    assert_eq!((c.account.name.as_str(), c.ms_profile.name.as_str(), c.ms_session.as_str()), ("Nick", "OneRenamed", "raw:one-new"));
    assert!(accounts::switch(&mut c, Some("u2")));
    assert_eq!(c.ms_session, "raw:two-new");

    // signing out of the active one leaves the other; sessions never reach the interface
    accounts::sign_out(&mut c, None);
    assert_eq!((c.account.kind.as_str(), c.account.name.as_str(), c.ms_profile.name.as_str()), ("offline", "Nick", "OneRenamed"));
    assert_eq!(accounts::public(&c), json!([{"name": "OneRenamed", "uuid": "u1"}]));
    accounts::sign_out(&mut c, Some("u1"));
    assert!(accounts::list(&c).is_empty() && c.ms_session.is_empty());
}

#[tokio::test]
async fn sessions_do_not_leave_the_backend() {
    let (_d, ctx, store) = setup(Endpoints::default());
    store.update_config(|c| {
        accounts::signed_in(c, "One", "u1", "raw:SECRET1".into());
        accounts::signed_in(c, "Two", "u2", "raw:SECRET2".into());
    }).unwrap();
    let hooks = Hooks { emit: Arc::new(|_, _| {}), window: Arc::new(|_| {}), login: Arc::new(|_| tokio::sync::oneshot::channel().1) };
    let app = App::new(ctx.paths.clone(), Endpoints::default(), hooks).unwrap();
    for (ch, a) in [("state:get", json!({})), ("config:set", json!({"welcomeDone": true})), ("auth:useMicrosoft", json!({"uuid": "u1"})), ("auth:logout", json!({"uuid": "u2"}))] {
        let r = app.handle(ch, a).await;
        assert_eq!(r["ok"], true, "{r}");
        assert!(!r.to_string().contains("SECRET"), "{ch}: {r}");
    }
    assert_eq!(store.load_config().account.name, "One");
}

#[test]
fn shared_settings_for_new_instances() {
    let (_d, ctx, _s) = setup(Endpoints::default());
    let opt = |i: &str| ctx.paths.game_dir(i).join("options.txt");
    assert!(gameopts::take(&ctx, "a").is_err());
    assert!(!gameopts::give(&ctx, "b").unwrap());
    put(&opt("a"), "version:4189\nfov:0.5\nrenderDistance:24\nkey_key.jump:key.keyboard.x\nsoundCategory_music:0.0\nlastServer:secret.example.com\nresourcePacks:[\"file/x\"]\n");
    assert_eq!(gameopts::take(&ctx, "a").unwrap(), 4);

    // no settings yet: everything, but never the last server or resource packs
    assert!(gameopts::give(&ctx, "b").unwrap());
    let t = std::fs::read_to_string(opt("b")).unwrap();
    assert!(t.contains("version:4189") && t.contains("renderDistance:24") && t.contains("key_key.jump:key.keyboard.x"));
    assert!(!t.contains("lastServer") && !t.contains("resourcePacks"));

    // a pack with its own settings: habits win, the rest stays
    put(&opt("b"), "version:4189\nfov:0.0\nrenderDistance:8\nkey_key.jump:key.keyboard.space\nkey_key.mod.zoom:key.keyboard.c\n");
    gameopts::give(&ctx, "b").unwrap();
    let t = std::fs::read_to_string(opt("b")).unwrap();
    assert!(t.contains("fov:0.5") && t.contains("renderDistance:8") && t.contains("key_key.jump:key.keyboard.x") && t.contains("key_key.mod.zoom:key.keyboard.c") && t.contains("soundCategory_music:0.0"), "{t}");

    // 1.12 stores keys as numbers – they are left alone
    put(&opt("b"), "version:1343\nfov:0.0\nkey_key.jump:57\n");
    gameopts::give(&ctx, "b").unwrap();
    let t = std::fs::read_to_string(opt("b")).unwrap();
    assert!(t.contains("key_key.jump:57") && t.contains("fov:0.5"), "{t}");
}

#[test]
fn version_names_of_other_launchers() {
    let l = |k: &str, v: &str| Some((k.to_string(), v.to_string()));
    for (id, mc, loader) in [
        ("1.21.4", "1.21.4", None),
        ("fabric-loader-0.16.9-1.21.4", "1.21.4", l("fabric", "0.16.9")),
        ("quilt-loader-0.20.0-beta.1-1.20.1", "1.20.1", l("quilt", "0.20.0-beta.1")),
        ("1.20.1-forge-47.2.0", "1.20.1", l("forge", "47.2.0")),
        ("neoforge-21.1.77", "1.21.1", l("neoforge", "21.1.77")),
        ("neoforge-21.0.10-beta", "1.21", l("neoforge", "21.0.10-beta")),
    ] {
        assert_eq!(foreign::parse_version_id(id), Some((mc.to_string(), loader)), "{id}");
    }
    assert_eq!(foreign::parse_version_id("OptiFine stuff"), None);
}

#[tokio::test]
async fn instances_of_other_launchers_are_found_and_read() {
    let (d, ctx, _s) = setup(Endpoints { modrinth_api: "http://127.0.0.1:9".into(), ..Default::default() });
    let (ad, home) = (d.path().join("Roaming"), d.path().join("home"));
    let cf = home.join("curseforge/minecraft/Instances/My CF");
    put(&cf.join("minecraftinstance.json"), &json!({"name": "My CF", "gameVersion": "1.20.1", "baseModLoader": {"name": "fabric-0.15.0-1.20.1", "minecraftVersion": "1.20.1"}, "installedAddons": [{"addonID": 7, "name": "Seven", "installedFile": {"id": 77, "fileName": "seven.jar"}}]}).to_string());
    put(&cf.join("saves/Home/level.dat"), "x");
    let gd = ad.join("gdlauncher_carbon/data/instances/Carbon");
    put(&gd.join("instance.json"), &json!({"name": "Carbon", "game_configuration": {"version": {"release": "1.20.1", "modloaders": [{"type": "Forge", "version": "1.20.1-47.2.0"}]}}}).to_string());
    std::fs::create_dir_all(gd.join("instance/mods")).unwrap();
    let mr = ad.join("ModrinthApp/profiles/Modrinth One");
    put(&mr.join("logs/latest.log"), "[main/INFO]: Loading Minecraft 1.21.4 with Fabric Loader 0.16.9\n");
    let nf = ad.join("ModrinthApp/profiles/Neo");
    put(&nf.join("logs/latest.log"), "ModLauncher running: args [--username, X, --fml.neoForgeVersion, 21.1.77, --fml.fmlVersion, 4.0, --fml.mcVersion, 1.21.1, --fml.neoFormVersion, 2]\n");
    let mc = ad.join(".minecraft");
    put(&mc.join("launcher_profiles.json"), &json!({"profiles": {"a": {"lastUsed": "2026-01-01T00:00:00Z", "lastVersionId": "1.19.4"}, "b": {"lastUsed": "2026-05-01T00:00:00Z", "lastVersionId": "1.20.1-forge-47.2.0"}}}).to_string());
    std::fs::create_dir_all(ad.join("PrismLauncher/instances/not-an-instance")).unwrap();

    let (many, one) = foreign::places(&ad, &home);
    let l = transfer::scan_in(&many, &one);
    let mut got: Vec<(&str, &str, usize)> = l.iter().map(|c| (c.kind.as_str(), c.name.as_str(), c.worlds)).collect();
    got.sort();
    assert_eq!(got, [("curseforge-app", "My CF", 1), ("gdlauncher", "Carbon", 0), ("minecraft", "Minecraft", 0), ("modrinth-app", "Modrinth One", 0), ("modrinth-app", "Neo", 0)]);

    let read = |p: &Path, k: &'static str| { let (ctx, p) = (ctx.clone(), p.to_path_buf()); async move { foreign::read(&ctx, &p, k, "x").await.unwrap() } };
    let ld = |k: &str, v: &str| Some((k.to_string(), v.to_string()));
    let f = read(&cf, "curseforge-app").await;
    assert_eq!((f.mc.as_str(), f.loader, f.cf["seven.jar"].0), ("1.20.1", ld("fabric", "0.15.0"), 7));
    let f = read(&gd, "gdlauncher").await;
    assert_eq!((f.mc.as_str(), f.loader, f.game), ("1.20.1", ld("forge", "47.2.0"), gd.join("instance")));
    let f = read(&mr, "modrinth-app").await;
    assert_eq!((f.mc.as_str(), f.loader), ("1.21.4", ld("fabric", "0.16.9")));
    let f = read(&nf, "modrinth-app").await;
    assert_eq!((f.mc.as_str(), f.loader), ("1.21.1", ld("neoforge", "21.1.77")));
    let f = read(&mc, "minecraft").await;
    assert_eq!((f.mc.as_str(), f.loader), ("1.20.1", ld("forge", "47.2.0")));
    std::fs::remove_file(mr.join("logs/latest.log")).unwrap();
    assert!(foreign::read(&ctx, &mr, "modrinth-app", "x").await.is_err());
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = std::io::Cursor::new(vec![]);
    image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([x as u8 * 3, y as u8 * 3, 90, 255])).write_to(&mut b, image::ImageFormat::Png).unwrap();
    b.into_inner()
}

#[tokio::test(flavor = "multi_thread")]
async fn skin_is_checked_and_uploaded() {
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", srv.server_addr().to_ip().unwrap().port());
    let seen: Arc<Mutex<Vec<(String, String, Vec<u8>)>>> = Arc::default();
    let (s2, b2) = (seen.clone(), base.clone());
    std::thread::spawn(move || {
        for mut r in srv.incoming_requests() {
            let mut body = vec![];
            let _ = std::io::Read::read_to_end(r.as_reader(), &mut body);
            let ct = r.headers().iter().find(|h| h.field.equiv("Content-Type")).map(|h| h.value.to_string()).unwrap_or_default();
            assert!(r.url().ends_with(".png") || r.headers().iter().any(|h| h.field.equiv("Authorization") && h.value == "Bearer TOK"));
            s2.lock().unwrap().push((format!("{} {}", r.method(), r.url()), ct, body));
            if r.url().ends_with(".png") {
                let _ = r.respond(tiny_http::Response::from_data(png(64, 64)));
            } else {
                let p = json!({"name": "One", "skins": [{"state": "ACTIVE", "variant": "SLIM", "url": format!("{b2}/tex.png")}], "capes": [{"id": "c1", "alias": "Migrator", "state": "INACTIVE"}]});
                let _ = r.respond(tiny_http::Response::from_string(p.to_string()));
            }
        }
    });
    let (d, ctx, _s) = setup(Endpoints { mc_profile: format!("{base}/profile"), ..Default::default() });
    let f = d.path().join("s.png");
    std::fs::write(&f, png(32, 32)).unwrap();
    assert!(skin::upload(&ctx, "TOK", &f, true).await.is_err());
    std::fs::write(&f, b"not a picture").unwrap();
    assert!(skin::upload(&ctx, "TOK", &f, true).await.is_err());
    assert!(seen.lock().unwrap().is_empty(), "a bad file is not sent anywhere");
    std::fs::write(&f, png(64, 64)).unwrap();
    let r: Value = skin::upload(&ctx, "TOK", &f, true).await.unwrap();
    assert_eq!((r["slim"].as_bool(), r["capes"][0]["name"].as_str()), (Some(true), Some("Migrator")));
    assert!(r["preview"].as_str().unwrap().starts_with("data:image/png;base64,"));
    let (what, ct, body) = seen.lock().unwrap()[0].clone();
    assert_eq!(what, "POST /profile/skins");
    assert!(ct.starts_with("multipart/form-data; boundary="));
    let text = String::from_utf8_lossy(&body).to_string();
    assert!(text.contains("name=\"variant\"\r\n\r\nslim\r\n") && body.windows(png(64, 64).len()).any(|w| w == png(64, 64)));
    skin::cape(&ctx, "TOK", "c1").await.unwrap();
    skin::cape(&ctx, "TOK", "").await.unwrap();
    let l: Vec<String> = seen.lock().unwrap().iter().map(|x| x.0.clone()).collect();
    assert!(l.contains(&"PUT /profile/capes/active".to_string()) && l.contains(&"DELETE /profile/capes/active".to_string()));

    for (h, slim) in [(64, true), (64, false), (32, false)] {
        let p = skin::preview(&skin::check(&png(64, h)).unwrap(), slim);
        let i = image::load_from_memory(&p).unwrap();
        assert_eq!((i.width(), i.height()), (128, 256));
    }
}
