//! Nothing gets lost: trash, world copies, dropped files, files downloaded by hand.
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use glass_launcher::app::{account_unreachable, App, Hooks};
use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::error::Error;
use glass_launcher::localfiles::{self, Missing};
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::{Instance, LoaderRef, Store};
use glass_launcher::{trash, worlds};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

fn endpoints() -> Endpoints {
    let off = "http://127.0.0.1:9".to_string();
    Endpoints { modrinth_api: off.clone(), ms_token: off, ..Endpoints::default() }
}

fn setup() -> (tempfile::TempDir, Ctx, Store) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(dir.path()));
    paths.ensure().unwrap();
    let ctx = Ctx::new(paths.clone(), Arc::new(Http::new(None).unwrap()), Arc::new(endpoints()), Progress::noop(), CancellationToken::new());
    let store = Store::new(paths);
    for (id, loader) in [("one", Some(LoaderRef { kind: "fabric".into(), version: "0.16".into() })), ("two", None)] {
        std::fs::create_dir_all(ctx.paths.game_dir(id).join("mods")).unwrap();
        store.save_instance(&Instance { id: id.into(), name: format!("Pack {id}"), mc_version: "1.21".into(), loader, ..Default::default() }).unwrap();
    }
    (dir, ctx, store)
}

/// A minimal `level.dat` (gzip NBT) with the tags the launcher reads and a few it has to skip.
fn level(name: &str, mode: i32, played: i64) -> Vec<u8> {
    fn st(b: &mut Vec<u8>, s: &str) {
        b.extend((s.len() as u16).to_be_bytes());
        b.extend(s.as_bytes());
    }
    let mut b = vec![10];
    st(&mut b, "");
    b.push(10);
    st(&mut b, "Data");
    b.push(8);
    st(&mut b, "LevelName");
    st(&mut b, name);
    b.push(3);
    st(&mut b, "GameType");
    b.extend(mode.to_be_bytes());
    b.push(4);
    st(&mut b, "LastPlayed");
    b.extend(played.to_be_bytes());
    b.push(9);
    st(&mut b, "ServerBrands");
    b.push(8);
    b.extend(2i32.to_be_bytes());
    st(&mut b, "fabric");
    st(&mut b, "vanilla");
    b.push(11);
    st(&mut b, "UUID");
    b.extend(4i32.to_be_bytes());
    b.extend([255; 16]);
    b.push(10);
    st(&mut b, "Version");
    b.push(8);
    st(&mut b, "Name");
    st(&mut b, "1.21");
    b.extend([0, 0, 0]);
    let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
    z.write_all(&b).unwrap();
    z.finish().unwrap()
}

fn world(ctx: &Ctx, inst: &str, folder: &str, name: &str) -> std::path::PathBuf {
    let d = ctx.paths.game_dir(inst).join("saves").join(folder);
    std::fs::create_dir_all(d.join("region")).unwrap();
    std::fs::write(d.join("level.dat"), level(name, 1, 1_700_000_000_000)).unwrap();
    std::fs::write(d.join("region/r.0.0.mca"), b"first").unwrap();
    std::fs::write(d.join("session.lock"), b"x").unwrap();
    d
}

fn zip_file(p: &Path, names: &[&str]) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(p).unwrap());
    for n in names {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"{}").unwrap();
    }
    z.finish().unwrap();
}

#[test]
fn deleted_instance_can_be_restored_with_its_worlds() {
    let (_d, ctx, store) = setup();
    world(&ctx, "one", "Home", "Home");
    let it = trash::put(&ctx.paths, "one", "Pack one").unwrap();
    assert!(store.get_instance("one").is_err());
    let l = trash::list(&ctx.paths);
    assert_eq!((l.len(), l[0].worlds, l[0].name.as_str()), (1, 1, "Pack one"));
    assert_eq!(trash::restore(&ctx.paths, &store, &it.key).unwrap(), "one");
    assert!(ctx.paths.game_dir("one").join("saves/Home/region/r.0.0.mca").is_file());
    assert!(trash::list(&ctx.paths).is_empty());

    // the id was taken in the meantime: both stay
    let it = trash::put(&ctx.paths, "one", "Pack one").unwrap();
    store.save_instance(&Instance { id: "one".into(), name: "New one".into(), ..Default::default() }).unwrap();
    let id = trash::restore(&ctx.paths, &store, &it.key).unwrap();
    assert_ne!(id, "one");
    assert_eq!(store.get_instance(&id).unwrap().name, "Pack one");
    assert_eq!(store.get_instance("one").unwrap().name, "New one");
}

#[test]
fn trash_forgets_only_what_is_older_than_30_days() {
    let (_d, ctx, _s) = setup();
    let old = trash::put(&ctx.paths, "one", "Pack one").unwrap();
    trash::put(&ctx.paths, "two", "Pack two").unwrap();
    let f = ctx.paths.data.join("trash").join(&old.key).join("trash.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    v["deleted"] = json!(chrono::Utc::now().timestamp_millis() - 31 * 86_400_000);
    std::fs::write(&f, v.to_string()).unwrap();
    trash::purge(&ctx.paths);
    let left = trash::list(&ctx.paths);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, "two");
    assert!(trash::remove(&ctx.paths, "../instances").is_err());
    trash::remove(&ctx.paths, &left[0].key).unwrap();
    assert!(trash::list(&ctx.paths).is_empty());
}

#[test]
fn world_list_copy_and_restore() {
    let (_d, ctx, _s) = setup();
    let w = world(&ctx, "one", "home_1", "My Home");
    let l = worlds::list(&ctx, "one");
    assert_eq!((l[0].name.as_str(), l[0].mode.as_str(), l[0].version.as_str(), l[0].last_played), ("My Home", "creative", "1.21", 1_700_000_000_000));

    // a change in the same millisecond as the copy counts as newer, so the world has to be older than the copy
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert_eq!(worlds::backup_all(&ctx, "one", "Before pack update").unwrap(), 1);
    // nothing changed since: no second copy
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert_eq!(worlds::backup_all(&ctx, "one", "Before pack update").unwrap(), 0);
    let c = worlds::copies(&ctx, "one", "home_1");
    assert_eq!((c.len(), c[0].reason.as_str()), (1, "Before pack update"));

    std::thread::sleep(std::time::Duration::from_millis(30));
    std::fs::write(w.join("region/r.0.0.mca"), b"second").unwrap();
    std::fs::write(w.join("region/r.9.9.mca"), b"new").unwrap();
    worlds::restore(&ctx, "one", "home_1", &c[0].id).unwrap();
    assert_eq!(std::fs::read(w.join("region/r.0.0.mca")).unwrap(), b"first");
    assert!(!w.join("region/r.9.9.mca").exists() && !w.join("__glass").exists() && !w.join("session.lock").exists());
    // the state from before restoring is kept as well
    let c2 = worlds::copies(&ctx, "one", "home_1");
    assert_eq!(c2.len(), 2);
    worlds::restore(&ctx, "one", "home_1", &c2[0].id).unwrap();
    assert_eq!(std::fs::read(w.join("region/r.0.0.mca")).unwrap(), b"second");
}

#[test]
fn worlds_move_between_instances_and_deleted_ones_stay_as_copies() {
    let (_d, ctx, _s) = setup();
    world(&ctx, "one", "Home", "Home");
    world(&ctx, "two", "Home", "Other");
    assert_eq!(worlds::transfer(&ctx, "one", "Home", "two", false).unwrap(), "Home (2)");
    assert_eq!(worlds::transfer(&ctx, "one", "Home", "two", true).unwrap(), "Home (3)");
    assert!(worlds::names(&ctx, "one").is_empty());
    assert_eq!(worlds::names(&ctx, "two").len(), 3);
    worlds::delete(&ctx, "two", "Home").unwrap();
    let d = worlds::deleted(&ctx, "two");
    assert_eq!(d[0]["folder"], "Home");
    let c = worlds::copies(&ctx, "two", "Home");
    worlds::restore(&ctx, "two", "Home", &c[0].id).unwrap();
    assert_eq!(worlds::list(&ctx, "two").iter().filter(|w| w.name == "Other").count(), 1);
    assert!(worlds::delete(&ctx, "two", "../../x").is_err());
}

#[tokio::test]
async fn dropped_files_land_in_the_right_folders() {
    let (d, ctx, _s) = setup();
    let src = d.path().join("in");
    std::fs::create_dir_all(&src).unwrap();
    for (n, c) in [("mod.jar", vec!["fabric.mod.json"]), ("rp.zip", vec!["pack.mcmeta", "assets/x.png"]), ("sh.zip", vec!["Pack/shaders/final.fsh"]), ("dp.zip", vec!["pack.mcmeta", "data/a/b.json"]), ("junk.zip", vec!["a.txt"])] {
        zip_file(&src.join(n), &c);
    }
    let all: Vec<_> = ["mod.jar", "rp.zip", "sh.zip", "dp.zip", "junk.zip"].iter().map(|n| src.join(n)).collect();
    let r = localfiles::add_files(&ctx, "one", true, &all).await.unwrap();
    assert_eq!((r.added.len(), r.skipped.clone()), (4, vec!["junk.zip".to_string()]));
    let g = ctx.paths.game_dir("one");
    for p in ["mods/mod.jar", "resourcepacks/rp.zip", "shaderpacks/sh.zip", "datapacks/dp.zip"] {
        assert!(g.join(p).is_file(), "{p}");
    }
    assert!(localfiles::add_files(&ctx, "two", false, &all[..1]).await.is_err(), "mods make no sense without a loader");
}

#[test]
fn files_downloaded_by_hand_are_found() {
    let (d, ctx, _s) = setup();
    let dl = d.path().join("Downloads");
    std::fs::create_dir_all(&dl).unwrap();
    std::env::set_var("GLASS_DOWNLOADS", &dl);
    std::fs::write(dl.join("Cool+Mod-1.0 (2).jar"), b"abc").unwrap();
    std::fs::write(dl.join("other-1.0.jar"), b"wrong content").unwrap();
    let m = |f: &str, size, sha: Option<&str>| Missing { name: f.into(), file_name: f.into(), folder: "mods".into(), size, sha1: sha.map(String::from), ..Default::default() };
    let list = vec![
        m("Cool Mod-1.0.jar", 3, Some("a9993e364706816aba3e25717850c26c9cd0d89d")),
        m("other-1.0.jar", 13, Some("a9993e364706816aba3e25717850c26c9cd0d89d")),
        Missing { folder: "../..".into(), ..m("evil.jar", 0, None) },
    ];
    let (l, placed) = localfiles::collect(&ctx, "one", &list).unwrap();
    assert_eq!(l.iter().map(|x| x.done).collect::<Vec<_>>(), [true, false, false]);
    assert_eq!(placed, vec![("mods".to_string(), "Cool Mod-1.0.jar".to_string())]);
    assert_eq!(std::fs::read(ctx.paths.game_dir("one").join("mods/Cool Mod-1.0.jar")).unwrap(), b"abc");
}

#[test]
fn only_an_unreachable_service_allows_offline_play() {
    assert!(account_unreachable(&Error::Net { msg: "x".into(), detail: "x".into() }));
    assert!(account_unreachable(&Error::Http { status: 503, url: String::new(), body: String::new() }));
    assert!(!account_unreachable(&Error::Http { status: 400, url: String::new(), body: "invalid_grant".into() }));
    assert!(!account_unreachable(&Error::msg("no Minecraft on this account")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn world_channels() {
    let (d, ctx, _s) = setup();
    let w = world(&ctx, "one", "Home", "My Home");
    let hooks = Hooks { emit: Arc::new(|_, _| {}), window: Arc::new(|_| {}), login: Arc::new(|_| tokio::sync::oneshot::channel().1) };
    let app = App::new(ctx.paths.clone(), endpoints(), hooks).unwrap();
    let call = |ch: &'static str, a: Value| { let app = app.clone(); async move { app.handle(ch, a).await } };
    let l = call("worlds:list", json!({"id": "one"})).await;
    assert_eq!(l["data"]["worlds"][0]["name"], "My Home", "{l}");
    assert_eq!(call("worlds:backup", json!({"id": "one", "world": "Home"})).await["ok"], true);
    let c = call("worlds:copies", json!({"id": "one", "world": "Home"})).await;
    assert_eq!(c["data"][0]["manual"], true, "{c}");
    // data packs: only real ones
    let (dp, rp) = (d.path().join("dp.zip"), d.path().join("rp.zip"));
    zip_file(&dp, &["pack.mcmeta", "data/a/b.json"]);
    zip_file(&rp, &["pack.mcmeta", "assets/x.png"]);
    assert_eq!(call("worlds:datapack", json!({"id": "one", "world": "Home", "path": dp})).await["ok"], true);
    assert_eq!(call("worlds:datapack", json!({"id": "one", "world": "Home", "path": rp})).await["ok"], false);
    assert!(w.join("datapacks/dp.zip").is_file() && !w.join("datapacks/rp.zip").exists());
    assert_eq!(call("worlds:transfer", json!({"id": "one", "world": "Home", "to": "two", "move": true})).await["data"]["folder"], "Home");
    assert_eq!(call("worlds:delete", json!({"id": "two", "world": "Home"})).await["ok"], true);
    let l = call("worlds:list", json!({"id": "two"})).await;
    assert_eq!((l["data"]["worlds"].as_array().unwrap().len(), l["data"]["deleted"][0]["folder"].as_str()), (0, Some("Home")), "{l}");
    assert_eq!(call("worlds:delete", json!({"id": "two", "world": "../mods"})).await["ok"], false);
    let r = call("config:set", json!({"autoCloud": true})).await;
    assert!(r["data"]["autoCloud"] == true || r["data"]["extra"]["autoCloud"] == true, "{r}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn channels_delete_undo_and_shortcut() {
    let (d, ctx, _s) = setup();
    let events: Arc<Mutex<Vec<String>>> = Arc::default();
    let ev = events.clone();
    let hooks = Hooks { emit: Arc::new(move |n, _| ev.lock().unwrap().push(n.into())), window: Arc::new(|_| {}), login: Arc::new(|_| tokio::sync::oneshot::channel().1) };
    let app = App::new(ctx.paths.clone(), endpoints(), hooks).unwrap();
    let r = app.handle("instance:delete", json!({"id": "one"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = app.handle("trash:restore", json!({"key": r["data"]["key"]})).await;
    assert_eq!(r["data"]["id"], "one", "{r}");
    assert!(events.lock().unwrap().iter().filter(|e| *e == "instances").count() >= 2);

    let desk = d.path().join("desk");
    std::fs::create_dir_all(&desk).unwrap();
    std::env::set_var("GLASS_DESKTOP", &desk);
    let r = app.handle("shortcut:create", json!({"id": "one", "join": "play.example.com", "name": "a/b"})).await;
    if cfg!(windows) {
        assert_eq!(r["ok"], true, "{r}");
        let f = desk.join("Pack one – a_b.lnk");
        let raw = std::fs::read(&f).unwrap();
        let args: Vec<u8> = "\"--play\" \"one\" \"--join\" \"play.example.com\"".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert!(raw.windows(args.len()).any(|w| w == args), "arguments missing in the shortcut");
    } else {
        assert_eq!(r["ok"], false);
    }
    assert_eq!(app.handle("nope", json!({})).await["ok"], false);
}
