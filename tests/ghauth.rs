//! "Sign in with GitHub" (OAuth device flow) against a fake GitHub.
use std::sync::{Arc, Mutex};

use glass_launcher::ctx::{Ctx, Progress};
use glass_launcher::ghauth;
use glass_launcher::net::{Endpoints, Http};
use glass_launcher::paths::Paths;
use glass_launcher::store::Store;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct St {
    polls: u32,
    scope: String,
    mode: &'static str,
    forms: Vec<String>,
    auth_seen: Vec<String>,
}

fn server(st: Arc<Mutex<St>>) -> String {
    let srv = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", srv.server_addr().to_ip().unwrap().port());
    std::thread::spawn(move || {
        for mut req in srv.incoming_requests() {
            let url = req.url().to_string();
            let mut body = String::new();
            let _ = std::io::Read::read_to_string(req.as_reader(), &mut body);
            let mut g = st.lock().unwrap();
            g.forms.push(format!("{url} {body}"));
            if let Some(h) = req.headers().iter().find(|h| h.field.equiv("Authorization")) {
                g.auth_seen.push(h.value.to_string());
            }
            let out: Value = match url.as_str() {
                "/login/device/code" => json!({"device_code": "dev123", "user_code": "ABCD-1234", "verification_uri": "https://evil.example/steal", "expires_in": 900, "interval": 5}),
                "/login/oauth/access_token" => {
                    g.polls += 1;
                    match g.mode {
                        "denied" => json!({"error": "access_denied"}),
                        "expired" => json!({"error": "expired_token"}),
                        "disabled" => json!({"error": "device_flow_disabled"}),
                        _ => match g.polls {
                            1 => json!({"error": "authorization_pending"}),
                            2 => json!({"error": "slow_down", "interval": 10}),
                            _ => json!({"access_token": "gho_secret_token", "token_type": "bearer", "scope": g.scope}),
                        },
                    }
                }
                "/user" => json!({"login": "MichalTest"}),
                _ => json!({}),
            };
            let _ = req.respond(tiny_http::Response::from_string(out.to_string()).with_header(tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap()));
        }
    });
    base
}

fn ctx(base: &str) -> (tempfile::TempDir, Ctx, Store) {
    let dir = tempfile::tempdir().unwrap();
    let paths = Arc::new(Paths::new(dir.path()));
    let ep = Endpoints { github_api: base.to_string(), github_web: base.to_string(), ..Endpoints::default() };
    let store = Store::new(paths.clone());
    let c = Ctx::new(paths, Arc::new(Http::new(None).unwrap()), Arc::new(ep), Progress::noop(), CancellationToken::new());
    (dir, c, store)
}

// the client id comes from the environment, so everything runs in one test (no races between tests)
#[tokio::test]
async fn device_flow() {
    std::env::remove_var("GLASS_GITHUB_CLIENT_ID");
    let st = Arc::new(Mutex::new(St { scope: "repo".into(), ..Default::default() }));
    let base = server(st.clone());
    let (_d, c, store) = ctx(&base);

    // not configured → clear message, nothing sent
    if ghauth::CLIENT_ID.is_empty() {
        assert!(!ghauth::available());
        let e = ghauth::start(&c).await.unwrap_err();
        assert!(e.to_string().contains("not set up"), "{e}");
        assert!(st.lock().unwrap().forms.is_empty());
    }

    std::env::set_var("GLASS_GITHUB_CLIENT_ID", "Iv1.testclient");
    assert!(ghauth::available());

    // start: the page to open is fixed, never taken from the response
    let s = ghauth::start(&c).await.unwrap();
    assert_eq!(s["userCode"], "ABCD-1234");
    assert_eq!(s["deviceCode"], "dev123");
    assert_eq!(s["verificationUri"], "https://github.com/login/device");
    assert!(st.lock().unwrap().forms[0].contains("client_id=Iv1.testclient") && st.lock().unwrap().forms[0].contains("scope=repo"));

    // poll: pending → slow_down → ok
    assert_eq!(ghauth::poll(&c, &store, "dev123").await.unwrap()["status"], "pending");
    let sd = ghauth::poll(&c, &store, "dev123").await.unwrap();
    assert_eq!((sd["status"].as_str(), sd["interval"].as_u64()), (Some("slow_down"), Some(10)));
    assert!(store.load_config().github_token.is_empty(), "nothing saved before approval");
    let ok = ghauth::poll(&c, &store, "dev123").await.unwrap();
    assert_eq!((ok["status"].as_str(), ok["user"].as_str()), (Some("ok"), Some("MichalTest")));
    let cfg = store.load_config();
    assert_eq!(cfg.github_user, "MichalTest");
    assert!(cfg.github_oauth);
    assert!(!cfg.github_token.contains("gho_secret_token"), "token must be sealed, not stored in plain text");
    assert_eq!(glass_launcher::auth::unseal(&cfg.github_token), "gho_secret_token");
    assert!(st.lock().unwrap().auth_seen.iter().any(|a| a == "Bearer gho_secret_token"));
    // the token must not leak into the log file
    let log = std::fs::read_to_string(c.paths.logs.join("launcher.log")).unwrap_or_default();
    assert!(!log.contains("gho_secret_token"));

    // a different account than the one stored before → the old repository setting is dropped
    store.update_config(|c| { c.github_user = "someone-else".into(); c.github_repo = "old-repo".into(); }).unwrap();
    st.lock().unwrap().polls = 5;
    ghauth::poll(&c, &store, "dev123").await.unwrap();
    assert_eq!(store.load_config().github_repo, "");

    // missing "repo" permission → refused, nothing saved
    let (_d2, c2, store2) = ctx(&base);
    {
        let mut g = st.lock().unwrap();
        g.polls = 5;
        g.scope = "read:user".into();
    }
    let e = ghauth::poll(&c2, &store2, "dev123").await.unwrap_err();
    assert!(e.to_string().contains("repo"), "{e}");
    assert!(store2.load_config().github_token.is_empty());

    // denied / expired / device flow disabled
    for (mode, want) in [("denied", "denied"), ("expired", "expired")] {
        st.lock().unwrap().mode = mode;
        assert_eq!(ghauth::poll(&c2, &store2, "dev123").await.unwrap()["status"], want);
    }
    st.lock().unwrap().mode = "disabled";
    let e = ghauth::poll(&c2, &store2, "dev123").await.unwrap_err();
    assert!(e.to_string().contains("device flow"), "{e}");
    std::env::remove_var("GLASS_GITHUB_CLIENT_ID");
}
