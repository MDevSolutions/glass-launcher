//! Chromium bridge: Http routes requests through the Bridge (simulated here by a stand-in for the network window).
#![cfg(feature = "pocket")]
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine;
use glass_launcher::browser::Bridge;
use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::net::{DlOpts, Endpoints, Http};
use glass_launcher::paths::Paths;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn http_goes_through_browser_bridge() {
    let root = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(root.path()));
    paths.ensure().unwrap();
    let http = Arc::new(Http::new(None).unwrap());
    let seen: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(vec![]));
    let cell: Arc<OnceLock<Arc<Bridge>>> = Arc::new(OnceLock::new());
    let payload: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let (s2, c2, p2) = (seen.clone(), cell.clone(), payload.clone());
    // "network window": receives window.__netStart(id,{...}) and answers like net.html
    let bridge = Bridge::new(Arc::new(move |js: String| {
        let Some(rest) = js.strip_prefix("window.__netStart(") else { return };
        let (id, req) = rest.trim_end_matches(')').split_once(',').unwrap();
        let (id, req): (u64, Value) = (id.parse().unwrap(), serde_json::from_str(req).unwrap());
        s2.lock().unwrap().push(req.clone());
        let (b, p) = (c2.get().unwrap().clone(), p2.clone());
        std::thread::spawn(move || {
            let url = req["url"].as_str().unwrap();
            let enc = |d: &[u8]| base64::engine::general_purpose::STANDARD.encode(d);
            if url.ends_with("/json") {
                b.on_message(&json!({"t":"h","id":id,"status":200,"length":null}).to_string());
                b.on_message(&json!({"t":"c","id":id,"b":enc(br#"{"ok":tr"#)}).to_string());
                b.on_message(&json!({"t":"c","id":id,"b":enc(br#"ue,"echo":"x"}"#)}).to_string());
            } else if url.ends_with("/file") {
                b.on_message(&json!({"t":"h","id":id,"status":200,"length":p.len()}).to_string());
                for c in p.chunks(65536) {
                    b.on_message(&json!({"t":"c","id":id,"b":enc(c)}).to_string());
                }
            } else {
                b.on_message(&json!({"t":"h","id":id,"status":404,"length":null}).to_string());
            }
            b.on_message(&json!({"t":"e","id":id}).to_string());
        });
    }));
    cell.set(bridge.clone()).ok();
    http.set_bridge(Some(bridge));
    let ctx = Ctx::new(paths.clone(), http.clone(), Arc::new(Endpoints::default()), Progress::noop(), CancellationToken::new());

    let v = http.post_json(&ctx, "http://example.invalid/json", &[("x-api-key", "K")], &json!({"a": 1})).await.unwrap();
    assert_eq!(v["ok"], true);
    let req = seen.lock().unwrap()[0].clone();
    assert_eq!(req["method"], "POST");
    assert_eq!(req["headers"]["x-api-key"], "K");
    assert_eq!(req["body"], "{\"a\":1}");

    let dest = root.path().join("f.bin");
    let sha = glass_launcher::net::hex(&sha1::Digest::finalize(sha1::Digest::chain_update(sha1::Sha1::default(), &payload)));
    let d = http.download(&ctx, "http://example.invalid/file", &dest, &DlOpts { sha1: Some(sha), size: Some(payload.len() as u64), ..Default::default() }).await.unwrap();
    assert_eq!(d.size, payload.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), payload);

    let e = http.download(&ctx, "http://example.invalid/missing", &root.path().join("m"), &DlOpts::default()).await.unwrap_err();
    assert!(matches!(e, glass_launcher::error::Error::Http { status: 404, .. }), "{e}");
}
