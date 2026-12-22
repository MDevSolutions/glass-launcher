//! Save synchronisation tests against a GitHub mock (in-memory Git Data API). Two root directories = two computers.
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use std::sync::{Arc, Mutex};

use base64::Engine;
use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::github::blob_sha;
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::{Instance, Store};
use glass_launcher::sync::{self, PullReq};
use glass_launcher::{autocloud, worlds};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Mock {
    blobs: HashMap<String, Vec<u8>>,
    trees: HashMap<String, BTreeMap<String, String>>, // id -> path -> sha
    commits: HashMap<String, (String, Option<String>, String)>, // id -> (tree, parent, msg)
    head: String,
    n: usize,
    private: bool,
    bump_once: bool,
    fail_blob: bool,
    tokens_seen: Vec<String>,
}
type M = Arc<Mutex<Mock>>;

fn mk_commit(m: &mut Mock, tree: BTreeMap<String, String>, parent: Option<String>, msg: &str) -> String {
    m.n += 1;
    let tid = format!("T{}", m.n);
    m.trees.insert(tid.clone(), tree);
    m.n += 1;
    let cid = format!("{:040x}", m.n);
    m.commits.insert(cid.clone(), (tid, parent, msg.into()));
    cid
}

fn start(m: M) -> String {
    {
        let mut g = m.lock().unwrap();
        g.private = true;
        let c = mk_commit(&mut g, BTreeMap::from([("README.md".to_string(), "x".repeat(40))]), None, "init");
        g.head = c;
    }
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", srv.server_addr().to_ip().unwrap().port());
    std::thread::spawn(move || {
        for mut req in srv.incoming_requests() {
            let url = req.url().to_string();
            let method = req.method().to_string();
            let mut body = String::new();
            let _ = std::io::Read::read_to_string(req.as_reader(), &mut body);
            if let Some(h) = req.headers().iter().find(|h| h.field.equiv("Authorization")) {
                m.lock().unwrap().tokens_seen.push(h.value.to_string());
            }
            let b: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let (code, out) = handle(&m, &method, &url, &b);
            let r = tiny_http::Response::from_string(out.to_string()).with_status_code(code).with_header(tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap());
            let _ = req.respond(r);
        }
    });
    base
}

fn handle(m: &M, method: &str, url: &str, b: &Value) -> (u16, Value) {
    let mut g = m.lock().unwrap();
    let path = url.split('?').next().unwrap();
    let nf = (404, json!({"message": "Not Found"}));
    if path == "/user" {
        return (200, json!({"login": "michal"}));
    }
    let Some(rest) = path.strip_prefix("/repos/michal/saves") else { return nf };
    match (method, rest) {
        ("GET", "") => (200, json!({"private": g.private, "default_branch": "main", "permissions": {"admin": true}})),
        ("PATCH", "") => {
            g.private = b["private"].as_bool().unwrap_or(false);
            (200, json!({}))
        }
        ("GET", "/git/ref/heads/main") => (200, json!({"object": {"sha": g.head}})),
        ("GET", "/commits") => {
            let file = url.split(['?', '&']).find_map(|p| p.strip_prefix("path=")).unwrap_or("").to_string();
            let at = |c: &str| g.trees[&g.commits[c].0].get(&file).cloned();
            let (mut out, mut cur) = (vec![], Some(g.head.clone()));
            while let Some(c) = cur {
                let parent = g.commits[&c].1.clone();
                if at(&c) != parent.as_deref().and_then(at) {
                    out.push(json!({"sha": c, "commit": {"message": g.commits[&c].2, "committer": {"date": "2026-01-01T12:00:00Z"}}}));
                }
                cur = parent;
            }
            (200, json!(out))
        }
        ("GET", r) if r.starts_with("/git/commits/") => match g.commits.get(&r[13..]) {
            Some(c) => (200, json!({"tree": {"sha": c.0}})),
            None => nf,
        },
        ("GET", r) if r.starts_with("/git/trees/") => {
            let id = &r[11..];
            let recursive = url.contains("recursive=1");
            let (tid, prefix) = match id.split_once('|') {
                Some((t, p)) => (t, p.to_string()),
                None => (id, String::new()),
            };
            let Some(t) = g.trees.get(tid) else { return nf };
            let mut out = vec![];
            let mut seen = std::collections::BTreeSet::new();
            for (p, s) in t {
                let Some(rel) = (if prefix.is_empty() { Some(p.as_str()) } else { p.strip_prefix(&format!("{prefix}/")) }) else { continue };
                if recursive {
                    out.push(json!({"path": rel, "type": "blob", "sha": s, "size": g.blobs.get(s).map(|b| b.len()).unwrap_or(0)}));
                } else if let Some((d, _)) = rel.split_once('/') {
                    if seen.insert(d.to_string()) {
                        let np = if prefix.is_empty() { d.to_string() } else { format!("{prefix}/{d}") };
                        out.push(json!({"path": d, "type": "tree", "sha": format!("{tid}|{np}")}));
                    }
                } else {
                    out.push(json!({"path": rel, "type": "blob", "sha": s}));
                }
            }
            (200, json!({"tree": out, "truncated": false}))
        }
        ("GET", r) if r.starts_with("/git/blobs/") => match g.blobs.get(&r[11..]) {
            Some(d) => (200, json!({"encoding": "base64", "content": base64::engine::general_purpose::STANDARD.encode(d)})),
            None => nf,
        },
        ("POST", "/git/blobs") => {
            if g.fail_blob {
                return (500, json!({"message": "boom"}));
            }
            let d = base64::engine::general_purpose::STANDARD.decode(b["content"].as_str().unwrap()).unwrap();
            let sha = blob_sha(&d);
            g.blobs.insert(sha.clone(), d);
            (201, json!({"sha": sha}))
        }
        ("POST", "/git/trees") => {
            let base = b["base_tree"].as_str().unwrap();
            let mut t = g.trees.get(base).cloned().unwrap();
            for e in b["tree"].as_array().unwrap() {
                let p = e["path"].as_str().unwrap().to_string();
                if e["sha"].is_null() && e.get("sha").is_some() {
                    t.remove(&p);
                } else if let Some(s) = e["sha"].as_str() {
                    if !g.blobs.contains_key(s) {
                        return (422, json!({"message": "GitRPC::BadObjectState"}));
                    }
                    t.insert(p, s.to_string());
                } else if let Some(c) = e["content"].as_str() {
                    let sha = blob_sha(c.as_bytes());
                    g.blobs.insert(sha.clone(), c.as_bytes().to_vec());
                    t.insert(p, sha);
                }
            }
            g.n += 1;
            let id = format!("T{}", g.n);
            g.trees.insert(id.clone(), t);
            (201, json!({"sha": id}))
        }
        ("POST", "/git/commits") => {
            let parent = b["parents"][0].as_str().unwrap().to_string();
            g.n += 1;
            let id = format!("{:040x}", g.n);
            g.commits.insert(id.clone(), (b["tree"].as_str().unwrap().into(), Some(parent), b["message"].as_str().unwrap().into()));
            (201, json!({"sha": id}))
        }
        ("PATCH", "/git/refs/heads/main") => {
            if g.bump_once {
                g.bump_once = false;
                let (tree, head) = (g.trees[&g.commits[&g.head].0].clone(), g.head.clone());
                let c = mk_commit(&mut g, tree, Some(head), "another computer");
                g.head = c;
            }
            let new = b["sha"].as_str().unwrap().to_string();
            if g.commits[&new].1.as_deref() != Some(&g.head) {
                return (422, json!({"message": "Update is not a fast forward"}));
            }
            g.head = new;
            (200, json!({}))
        }
        _ => nf,
    }
}

struct Pc {
    _dir: tempfile::TempDir,
    ctx: Ctx,
    store: Store,
    paths: Arc<Paths>,
}

fn pc(base: &str, name: &str, cancel: Option<CancellationToken>) -> Pc {
    let dir = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(dir.path()));
    let ep = Endpoints { github_api: base.to_string(), ..Endpoints::default() };
    let store = Store::new(paths.clone());
    let ctx = Ctx::new(paths.clone(), Arc::new(Http::new(None).unwrap()), Arc::new(ep), Progress::noop(), cancel.unwrap_or_default());
    let mut inst = Instance::default();
    inst.id = "inst1".into();
    inst.name = "My Pack".into();
    inst.mc_version = "1.20.1".into();
    store.save_instance(&inst).unwrap();
    let _ = name;
    Pc { _dir: dir, ctx, store, paths }
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
}

fn saves(p: &Pc) -> std::path::PathBuf {
    p.paths.game_dir("inst1").join("saves")
}

fn dump(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut st = vec![root.to_path_buf()];
    while let Some(d) = st.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            if e.path().is_dir() {
                st.push(e.path());
            } else {
                out.insert(e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(e.path()).unwrap());
            }
        }
    }
    out
}

async fn connect(p: &Pc) {
    sync::connect(&p.ctx, &p.store, "michal", "saves", "ghp_SECRET_TOKEN", "PC", false).await.unwrap();
}

fn big() -> Vec<u8> {
    (0..4500u32).map(|i| (i * 7 % 251) as u8).collect()
}

fn req(key: &str) -> PullReq {
    PullReq { key: key.into(), inst_id: None, copy: false, confirm_overwrite: false, allow_version_mismatch: false, at: None }
}

fn state_of(v: &Value, key: &str) -> String {
    v["worlds"].as_array().unwrap().iter().find(|w| w["key"] == key).map(|w| w["state"].as_str().unwrap().to_string()).unwrap_or("none".into())
}

const K: &str = "my-pack/World1";

#[tokio::test(flavor = "multi_thread")]
async fn round_trip_two_pcs() {
    std::env::set_var("GLASS_SYNC_PART", "1000");
    std::env::set_var("GLASS_SYNC_PART", "1000");
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    let m: M = Default::default();
    let base = start(m.clone());
    let (a, b) = (pc(&base, "A", None), pc(&base, "B", None));
    connect(&a).await;
    connect(&b).await;
    // the token is sealed in the configuration
    assert!(!std::fs::read_to_string(a.paths.data.join("config.json")).unwrap().contains("ghp_SECRET_TOKEN"));

    let w = saves(&a).join("World1");
    put(&w, "level.dat", b"LEVEL-1");
    put(&w, "region/r.0.0.mca", &big());
    put(&w, "playerdata/abc.dat", b"PLAYER");
    put(&w, "session.lock", b"lock");
    put(&w, "empty/.keep", b"");
    let st = sync::status(&a.ctx, &a.store, false).await.unwrap();
    assert_eq!(state_of(&st, K), "local_only");

    let r = sync::push(&a.ctx, &a.store, &[K.into()], &[]).await.unwrap();
    assert_eq!(r.pushed, vec![K.to_string()]);
    {
        let g = m.lock().unwrap();
        let t = &g.trees[&g.commits[&g.head].0];
        assert!(t.keys().any(|k| k.ends_with("region/r.0.0.mca.glpart.0004")), "large file split into parts: {:?}", t.keys().collect::<Vec<_>>());
        assert!(!t.keys().any(|k| k.contains("session.lock")));
        assert!(t.contains_key(&format!("saves/{K}/.glass-world.json")));
        assert!(g.tokens_seen.iter().all(|t| t == "Bearer ghp_SECRET_TOKEN"));
    }
    // second upload without changes – uploads nothing
    let st = sync::status(&a.ctx, &a.store, true).await.unwrap();
    assert_eq!(state_of(&st, K), "synced");

    // PC B: the world exists only in the cloud
    let st = sync::status(&b.ctx, &b.store, false).await.unwrap();
    assert_eq!(state_of(&st, K), "remote_only");
    let res = sync::pull(&b.ctx, &b.store, &req(K)).await.unwrap();
    assert_eq!(res.name, "World1");
    let (da, db) = (dump(&w), dump(&saves(&b).join("World1")));
    let mut da = da;
    da.remove("session.lock");
    assert_eq!(da, db, "downloaded world is byte-for-byte identical");
    assert_eq!(state_of(&sync::status(&b.ctx, &b.store, true).await.unwrap(), K), "synced");

    // B keeps playing and uploads, deletes a file
    let wb = saves(&b).join("World1");
    put(&wb, "level.dat", b"LEVEL-2");
    std::fs::remove_file(wb.join("playerdata/abc.dat")).unwrap();
    assert_eq!(state_of(&sync::status(&b.ctx, &b.store, true).await.unwrap(), K), "push");
    sync::push(&b.ctx, &b.store, &[K.into()], &[]).await.unwrap();

    // A: sees the newer version; upload refused, download with a backup
    assert_eq!(state_of(&sync::status(&a.ctx, &a.store, true).await.unwrap(), K), "pull");
    let r = sync::push(&a.ctx, &a.store, &[K.into()], &[]).await.unwrap();
    assert!(r.pushed.is_empty() && r.skipped.len() == 1);
    let res = sync::pull(&a.ctx, &a.store, &req(K)).await.unwrap();
    assert_eq!(std::fs::read(w.join("level.dat")).unwrap(), b"LEVEL-2");
    assert!(!w.join("playerdata/abc.dat").exists());
    let bk = std::path::PathBuf::from(res.backup.expect("backup"));
    assert_eq!(std::fs::read(bk.join("level.dat")).unwrap(), b"LEVEL-1");
    assert_eq!(std::fs::read(bk.join("playerdata/abc.dat")).unwrap(), b"PLAYER");
}

#[tokio::test(flavor = "multi_thread")]
async fn conflict_flows() {
    std::env::set_var("GLASS_SYNC_PART", "1000");
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    let m: M = Default::default();
    let base = start(m.clone());
    let (a, b) = (pc(&base, "A", None), pc(&base, "B", None));
    connect(&a).await;
    connect(&b).await;
    let w = saves(&a).join("World1");
    put(&w, "level.dat", b"V1");
    sync::push(&a.ctx, &a.store, &[K.into()], &[]).await.unwrap();
    sync::pull(&b.ctx, &b.store, &req(K)).await.unwrap();
    let wb = saves(&b).join("World1");
    put(&w, "level.dat", b"A-CHANGED");
    put(&wb, "level.dat", b"B-CHANGED");
    sync::push(&b.ctx, &b.store, &[K.into()], &[]).await.unwrap();
    let old_head = m.lock().unwrap().head.clone();
    // A changed it too -> conflict
    assert_eq!(state_of(&sync::status(&a.ctx, &a.store, true).await.unwrap(), K), "conflict");
    let r = sync::push(&a.ctx, &a.store, &[K.into()], &[]).await.unwrap();
    assert!(r.pushed.is_empty());
    let e = sync::pull(&a.ctx, &a.store, &req(K)).await.unwrap_err().to_string();
    assert!(e.contains("LOCAL_CHANGES"), "{e}");
    assert_eq!(std::fs::read(w.join("level.dat")).unwrap(), b"A-CHANGED", "nothing changed");
    // keep both
    let mut r2 = req(K);
    r2.copy = true;
    let res = sync::pull(&a.ctx, &a.store, &r2).await.unwrap();
    assert!(res.name.starts_with("World1 (GitHub "));
    assert_eq!(std::fs::read(saves(&a).join(&res.name).join("level.dat")).unwrap(), b"B-CHANGED");
    assert_eq!(std::fs::read(w.join("level.dat")).unwrap(), b"A-CHANGED");
    // keep local: forced upload, the old version stays in the history
    let r = sync::push(&a.ctx, &a.store, &[K.into()], &[K.into()]).await.unwrap();
    assert_eq!(r.pushed.len(), 1);
    let g = m.lock().unwrap();
    assert!(g.commits.contains_key(&old_head));
    assert_eq!(g.commits[&g.head].1.as_deref(), Some(old_head.as_str()));
}

#[tokio::test(flavor = "multi_thread")]
async fn automatic_cloud_and_going_back_in_time() {
    std::env::set_var("GLASS_SYNC_PART", "1000");
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    let m: M = Default::default();
    let base = start(m.clone());
    let (a, b) = (pc(&base, "A", None), pc(&base, "B", None));
    connect(&a).await;
    connect(&b).await;
    let (wa, wb) = (saves(&a).join("World1"), saves(&b).join("World1"));
    let read = |p: &Path| std::fs::read(p.join("level.dat")).unwrap();

    // off until the player turns it on
    assert!(!autocloud::enabled(&a.store.load_config()));
    a.store.update_config(|c| { c.extra.insert("autoCloud".into(), json!(true)); }).unwrap();
    assert!(autocloud::enabled(&a.store.load_config()));

    // a new world made on A appears on B by itself
    put(&wa, "level.dat", b"V1");
    let r = autocloud::after(&a.ctx, &a.store, "inst1").await.unwrap();
    assert_eq!((r.pushed, r.left.len()), (vec!["World1".to_string()], 0));
    let r = autocloud::before(&b.ctx, &b.store, "inst1").await.unwrap();
    assert_eq!((r.pulled.len(), r.conflicts.len(), r.skipped.len()), (1, 0, 0));
    assert_eq!(read(&wb), b"V1");

    // B plays, A gets the newer version before its next game; nothing to do = no commit
    put(&wb, "level.dat", b"V2-FROM-B");
    autocloud::after(&b.ctx, &b.store, "inst1").await.unwrap();
    assert_eq!(autocloud::before(&a.ctx, &a.store, "inst1").await.unwrap().pulled, vec!["World1"]);
    assert_eq!(read(&wa), b"V2-FROM-B");
    let head = m.lock().unwrap().head.clone();
    assert!(autocloud::after(&a.ctx, &a.store, "inst1").await.unwrap().pushed.is_empty());
    assert_eq!(m.lock().unwrap().head, head);

    // both changed: neither side is touched, before or after
    put(&wa, "level.dat", b"A-SIDE");
    put(&wb, "level.dat", b"B-SIDE!");
    autocloud::after(&b.ctx, &b.store, "inst1").await.unwrap();
    let head = m.lock().unwrap().head.clone();
    let r = autocloud::before(&a.ctx, &a.store, "inst1").await.unwrap();
    assert_eq!((r.pulled.len(), r.conflicts.len()), (0, 1));
    assert!(r.conflicts[0].remote > 0 && r.conflicts[0].local > 0 && r.conflicts[0].device == "PC", "{:?}", r.conflicts);
    let r = autocloud::after(&a.ctx, &a.store, "inst1").await.unwrap();
    assert_eq!((r.pushed.len(), r.left), (0, vec!["World1".to_string()]));
    assert_eq!((read(&wa), m.lock().unwrap().head.clone()), (b"A-SIDE".to_vec(), head));

    // the player takes the cloud version: the local one stays among the copies
    let mut q = req(K);
    q.confirm_overwrite = true;
    sync::pull(&a.ctx, &a.store, &q).await.unwrap();
    assert_eq!(read(&wa), b"B-SIDE!");
    let c = worlds::copies(&a.ctx, "inst1", "World1");
    assert_eq!(c.len(), 1);

    // history: three uploads; going back to the first makes it a local change, the next upload keeps everything
    let h = sync::history(&a.ctx, &a.store, K).await.unwrap();
    assert_eq!((h.len(), h[0]["device"].as_str()), (3, Some("PC")), "{h:?}");
    q.at = h[2]["commit"].as_str().map(String::from);
    sync::pull(&a.ctx, &a.store, &q).await.unwrap();
    assert_eq!(read(&wa), b"V1");
    assert_eq!(state_of(&sync::status(&a.ctx, &a.store, true).await.unwrap(), K), "push");
    autocloud::after(&a.ctx, &a.store, "inst1").await.unwrap();
    assert_eq!(sync::history(&a.ctx, &a.store, K).await.unwrap().len(), 4);
    q.at = Some("../../x".into());
    assert!(sync::pull(&a.ctx, &a.store, &q).await.is_err());

    // a world deleted here on purpose does not come back by itself
    std::fs::remove_dir_all(&wa).unwrap();
    assert!(autocloud::before(&a.ctx, &a.store, "inst1").await.unwrap().pulled.is_empty());
    assert!(!wa.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn safety_checks() {
    std::env::set_var("GLASS_SYNC_PART", "1000");
    std::env::set_var("NO_PROXY", "127.0.0.1,localhost");
    let m: M = Default::default();
    let base = start(m.clone());
    let a = pc(&base, "A", None);
    connect(&a).await;
    let w = saves(&a).join("World1");
    put(&w, "level.dat", b"V1");
    // race: someone else moved the branch during the upload -> retry
    m.lock().unwrap().bump_once = true;
    let r = sync::push(&a.ctx, &a.store, &[K.into()], &[]).await.unwrap();
    assert_eq!(r.pushed.len(), 1);
    // public repo -> refusal
    m.lock().unwrap().private = false;
    put(&w, "level.dat", b"V2");
    let e = sync::push(&a.ctx, &a.store, &[K.into()], &[]).await.unwrap_err().to_string();
    assert!(e.contains("PUBLIC"), "{e}");
    assert!(sync::status(&a.ctx, &a.store, false).await.is_err());
    m.lock().unwrap().private = true;
    // server error during the upload -> state untouched, local world OK
    m.lock().unwrap().fail_blob = true;
    assert!(sync::push(&a.ctx, &a.store, &[K.into()], &[]).await.is_err());
    m.lock().unwrap().fail_blob = false;
    assert_eq!(std::fs::read(w.join("level.dat")).unwrap(), b"V2");
    sync::push(&a.ctx, &a.store, &[K.into()], &[]).await.unwrap();

    // malicious path in the repository
    {
        let mut g = m.lock().unwrap();
        let (tree, head) = (g.trees[&g.commits[&g.head].0].clone(), g.head.clone());
        let mut t = tree;
        let sha = blob_sha(b"evil");
        g.blobs.insert(sha.clone(), b"evil".to_vec());
        t.insert("saves/my-pack/Bad/../../../evil.txt".into(), sha.clone());
        t.insert("saves/my-pack/Bad/level.dat".into(), sha);
        let c = mk_commit(&mut g, t, Some(head), "evil");
        g.head = c;
    }
    let b = pc(&base, "B", None);
    connect(&b).await;
    let e = sync::pull(&b.ctx, &b.store, &req("my-pack/Bad")).await.unwrap_err().to_string();
    assert!(e.contains("unsafe names"), "{e}");
    assert!(!saves(&b).join("Bad").exists());

    // incompatible MC version
    let mut inst = b.store.get_instance("inst1").unwrap();
    inst.mc_version = "1.19.4".into();
    b.store.save_instance(&inst).unwrap();
    let e = sync::pull(&b.ctx, &b.store, &req(K)).await.unwrap_err().to_string();
    assert!(e.contains("1.20.1"), "{e}");
    let mut r = req(K);
    r.allow_version_mismatch = true;
    sync::pull(&b.ctx, &b.store, &r).await.unwrap();

    // pull with a bad checksum (swapped blob) -> local world untouched
    let c = pc(&base, "C", None);
    connect(&c).await;
    put(&saves(&c).join("World1"), "level.dat", b"LOCAL-ORIGINAL");
    {
        let mut g = m.lock().unwrap();
        let t = g.trees[&g.commits[&g.head].0].clone();
        let sha = t[&format!("saves/{K}/level.dat")].clone();
        g.blobs.insert(sha, b"CORRUPTED".to_vec());
    }
    let mut r = req(K);
    r.confirm_overwrite = true;
    let e = sync::pull(&c.ctx, &c.store, &r).await.unwrap_err().to_string();
    assert!(e.contains("checksum"), "{e}");
    assert_eq!(std::fs::read(saves(&c).join("World1/level.dat")).unwrap(), b"LOCAL-ORIGINAL");

    // deleting from the cloud preserves the history
    let head_before = m.lock().unwrap().head.clone();
    sync::delete_remote(&a.ctx, &a.store, K).await.unwrap();
    let g = m.lock().unwrap();
    assert!(g.commits.contains_key(&head_before));
    assert!(!g.trees[&g.commits[&g.head].0].keys().any(|k| k.starts_with(&format!("saves/{K}/"))));
    assert!(w.join("level.dat").exists());
}
