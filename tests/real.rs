//! Test na prawdziwej sieci (uruchamiany ręcznie): `GLASS_REAL=1 cargo test --test real -- --ignored --nocapture`.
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
    println!("wersji MC: {}, pierwsza: {}", mcv.len(), mcv[0].id);
    for t in ["fabric", "quilt", "forge", "neoforge"] {
        let l = meta::loader_versions(&ctx, t, "1.20.1").await.unwrap();
        println!("{t} 1.20.1: {} wersji, pierwsza {:?}", l.len(), l.first().map(|x| (&x.version, x.recommended)));
    }
    for mc in ["1.21.1", "1.21.4"] {
        let l = meta::loader_versions(&ctx, "neoforge", mc).await.unwrap();
        println!("neoforge {mc}: {} wersji, pierwsza {:?}", l.len(), l.first().map(|x| &x.version));
    }
    let inst = modpack::create_instance(&ctx, &store, "Real Test", "1.20.1", Some(("fabric".into(), String::new())), None).await.expect("create");
    println!("instancja: {} loader {:?}", inst.id, inst.loader);

    let (cards, total) = providers::search(&ctx, "", &providers::Search { source: "modrinth", kind: "mod", query: "sodium", offset: 0, limit: 5, mc: Some("1.20.1"), loader: Some("fabric"), sort: "popular" }).await.unwrap();
    println!("szukaj sodium: {total} wyników, pierwszy {}", cards[0].name);
    let r = mods::add(&ctx, &store, &inst.id, &mods::AddReq { source: "modrinth".into(), kind: "mod".into(), project_id: cards[0].id.clone(), version_id: None }).await.expect("add");
    println!("dodano {:?}, zależności {:?}, błędy {}", r.added, r.deps, r.failures.len());
    let (cards, _) = providers::search(&ctx, "", &providers::Search { source: "modrinth", kind: "shader", query: "complementary", offset: 0, limit: 3, mc: Some("1.20.1"), loader: None, sort: "popular" }).await.unwrap();
    let r = mods::add(&ctx, &store, &inst.id, &mods::AddReq { source: "modrinth".into(), kind: "shader".into(), project_id: cards[0].id.clone(), version_id: None }).await.expect("add shader");
    println!("shader {:?}", r.added);
    for row in mods::list(&ctx, &inst.id) {
        println!("  [{}] {} {} ({}) enabled={} dep={}", row.kind, row.name, row.version, row.file_name, row.enabled, row.dep);
    }
    let out = verify::verify_instance(&ctx, &store, &inst.id).await.expect("verify");
    println!("weryfikacja: sprawdzono {}, naprawiono {}, błędy {}", out.checked, out.repaired, out.failures.len());
    assert!(out.failures.is_empty());

    // paczka Modrinth
    let (packs, _) = providers::search(&ctx, "", &providers::Search { source: "modrinth", kind: "modpack", query: "fabulously optimized", offset: 0, limit: 3, mc: None, loader: None, sort: "popular" }).await.unwrap();
    println!("paczka: {}", packs[0].name);
    let res = modpack::install_pack(&ctx, &store, modpack::PackReq { source: "modrinth".into(), project_id: packs[0].id.clone(), version_id: String::new(), name: None }).await.expect("mrpack");
    println!("zainstalowano {} (mc {}, loader {:?}), błędy {}", res.instance.name, res.instance.mc_version, res.instance.loader, res.failures.len());
    let rows = mods::list(&ctx, &res.instance.id);
    println!("pliki: {}; przykład: {:?}", rows.len(), rows.iter().take(3).map(|r| &r.name).collect::<Vec<_>>());
}
