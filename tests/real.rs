//! Test against the real network (run manually): `GLASS_REAL=1 cargo test --test real -- --ignored --nocapture`.
use std::sync::Arc;

use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::Store;
use glass_launcher::{meta, modpack, mods, providers, verify};
use tokio_util::sync::CancellationToken;

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_create_add_verify() {
    let root = std::env::var("GLASS_REAL_ROOT").unwrap_or_else(|_| "/tmp/glreal".into());
    let paths = Arc::new(Paths::new(std::path::Path::new(&root)));
    paths.ensure().unwrap();
    let store = Store::new(paths.clone());
    let ctx = Ctx::new(paths, Arc::new(Http::new(None).unwrap()), Arc::new(Endpoints::default()), Progress::new(|f, l| if (f * 100.0) as u32 % 20 == 0 { println!("  {:>3}% {l}", (f * 100.0) as u32) }), CancellationToken::new());

    let mcv = meta::mc_versions(&ctx).await.unwrap();
    println!("MC versions: {}, first: {}", mcv.len(), mcv[0].id);
    for t in ["fabric", "quilt", "forge", "neoforge"] {
        let l = meta::loader_versions(&ctx, t, "1.20.1").await.unwrap();
        println!("{t} 1.20.1: {} versions, first {:?}", l.len(), l.first().map(|x| (&x.version, x.recommended)));
    }
    for mc in ["1.21.1", "1.21.4"] {
        let l = meta::loader_versions(&ctx, "neoforge", mc).await.unwrap();
        println!("neoforge {mc}: {} versions, first {:?}", l.len(), l.first().map(|x| &x.version));
    }
    let inst = modpack::create_instance(&ctx, &store, "Real Test", "1.20.1", Some(("fabric".into(), String::new())), None).await.expect("create");
    println!("instance: {} loader {:?}", inst.id, inst.loader);

    let (cards, total) = providers::search(&ctx, "", &providers::Search { source: "modrinth", kind: "mod", query: "sodium", offset: 0, limit: 5, mc: Some("1.20.1"), loader: Some("fabric"), sort: "popular", repos: &[] }).await.unwrap();
    println!("search sodium: {total} results, first {}", cards[0].name);
    let r = mods::add(&ctx, &store, &inst.id, &mods::AddReq { source: "modrinth".into(), kind: "mod".into(), project_id: cards[0].id.clone(), version_id: None }).await.expect("add");
    println!("added {:?}, dependencies {:?}, errors {}", r.added, r.deps, r.failures.len());
    let (cards, _) = providers::search(&ctx, "", &providers::Search { source: "modrinth", kind: "shader", query: "complementary", offset: 0, limit: 3, mc: Some("1.20.1"), loader: None, sort: "popular", repos: &[] }).await.unwrap();
    let r = mods::add(&ctx, &store, &inst.id, &mods::AddReq { source: "modrinth".into(), kind: "shader".into(), project_id: cards[0].id.clone(), version_id: None }).await.expect("add shader");
    println!("shader {:?}", r.added);
    for row in mods::list(&ctx, &inst.id) {
        println!("  [{}] {} {} ({}) enabled={} dep={}", row.kind, row.name, row.version, row.file_name, row.enabled, row.dep);
    }
    let out = verify::verify_instance(&ctx, &store, &inst.id).await.expect("verify");
    println!("verification: checked {}, repaired {}, errors {}", out.checked, out.repaired, out.failures.len());
    assert!(out.failures.is_empty());

    // Modrinth pack
    let (packs, _) = providers::search(&ctx, "", &providers::Search { source: "modrinth", kind: "modpack", query: "fabulously optimized", offset: 0, limit: 3, mc: None, loader: None, sort: "popular", repos: &[] }).await.unwrap();
    println!("pack: {}", packs[0].name);
    let res = modpack::install_pack(&ctx, &store, modpack::PackReq { source: "modrinth".into(), project_id: packs[0].id.clone(), version_id: String::new(), name: None }).await.expect("mrpack");
    println!("installed {} (mc {}, loader {:?}), errors {}", res.instance.name, res.instance.mc_version, res.instance.loader, res.failures.len());
    let rows = mods::list(&ctx, &res.instance.id);
    println!("files: {}; example: {:?}", rows.len(), rows.iter().take(3).map(|r| &r.name).collect::<Vec<_>>());
}

/// One real server of each kind is prepared and started. The EULA is for the player to accept, so its file is removed
/// before starting: the server has to get as far as asking for it. `GLASS_KIND` picks one kind.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn real_servers_start() {
    use glass_launcher::hosting::{self, Hub, Req};
    use glass_launcher::store::{Instance, LoaderRef};
    let root = std::env::var("GLASS_REAL_ROOT").unwrap_or_else(|_| "/tmp/glreal".into());
    let paths = Arc::new(Paths::new(std::path::Path::new(&root)));
    paths.ensure().unwrap();
    let store = Store::new(paths.clone());
    let ctx = Ctx::new(paths.clone(), Arc::new(Http::new(None).unwrap()), Arc::new(Endpoints::default()), Progress::noop(), CancellationToken::new());
    let kind = std::env::var("GLASS_KIND").unwrap_or_default();
    let all = [("vanilla", "1.21.4"), ("fabric", "1.21.4"), ("neoforge", "1.21.1"), ("forge", "1.20.1"), ("old", "1.12.2"), ("oldforge", "1.12.2")];
    for (i, (k, mc)) in all.into_iter().enumerate().filter(|(_, x)| kind.is_empty() || x.0 == kind) {
        let ty = k.trim_start_matches("old");
        let loader = if ty.is_empty() || ty == "vanilla" {
            None
        } else {
            let l = meta::loader_versions(&ctx, ty, mc).await.unwrap();
            let v = l.iter().find(|v| v.recommended).unwrap_or(&l[0]);
            Some(LoaderRef { kind: ty.into(), version: v.version.clone() })
        };
        std::fs::create_dir_all(paths.game_dir(k)).unwrap();
        store.save_instance(&Instance { id: k.into(), name: k.into(), mc_version: mc.into(), loader, ..Default::default() }).unwrap();
        let port = 25700 + i as u16;
        let c = hosting::create(&ctx, &store, &Req { instance: k.into(), ram: 1536, port, eula: true, ..Default::default() }).await.unwrap_or_else(|e| panic!("{k}: {}", e.detail()));
        std::fs::remove_file(hosting::dir(&paths, &c.server.id).unwrap().join("eula.txt")).unwrap();
        let (exe, _) = glass_launcher::java::verify_java(&ctx, c.server.java_major).await.unwrap();
        let (hub, seen) = (Hub::default(), Arc::new(std::sync::Mutex::new(vec![])));
        let s2 = seen.clone();
        hub.start(&paths, &c.server, &exe, Arc::new(move |n, v| if n == "hosted:line" { s2.lock().unwrap().push(v["line"].as_str().unwrap_or("").to_string()) })).await.unwrap();
        let t = std::time::Instant::now();
        while hub.any() && t.elapsed().as_secs() < 120 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        hub.stop_all(std::time::Duration::from_secs(1));
        let l = seen.lock().unwrap().join("\n");
        assert!(l.to_lowercase().contains("eula"), "{k}: {l}");
        println!("{k} {mc} {:?} run={} jvm={:?}: asks for the EULA", c.server.loader.map(|l| l.version), c.server.run, c.server.jvm);
    }
}