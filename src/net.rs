//! Network layer: reqwest (Schannel + system proxy on Windows), timeouts, cancellation,
//! and automatic fallback to another address family (IPv4/IPv6) when the "auto" connection fails.
use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::stream::StreamExt;
use serde_json::Value;
use sha1::{Digest, Sha1};
use tokio::io::{AsyncWriteExt, BufWriter};

use crate::ctx::Ctx;
use crate::error::{chain, host_of, Error, Result};
use crate::{ldebug, lwarn};

pub const UA: &str = "GlassLauncher/2.0 (portable)";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// Service endpoints. Replaced with a local server in tests.
#[derive(Clone, Debug)]
pub struct Endpoints {
    pub mojang_manifest: String,
    pub resources: String,
    pub libraries: String,
    pub adoptium: String,
    pub fabric_profile: String,
    pub quilt_profile: String,
    pub forge_maven: String,
    pub neoforge_maven: String,
    pub curseforge_api: String,
    pub github_api: String,
    /// Raw files of public repositories (packs shared by players).
    pub github_raw: String,
    /// github.com (OAuth device flow endpoints).
    pub github_web: String,
    /// Allowed prefix of launcher release file URLs (protects against a swapped URL in the API response).
    pub update_download_prefix: String,
    pub modrinth_api: String,
    pub fabric_loaders: String,
    pub fabric_installers: String,
    pub quilt_loaders: String,
    pub forge_promos: String,
    pub neoforge_versions: String,
    pub neoforge_legacy_versions: String,
    pub cf_cdn: Vec<String>,
    pub ms_authorize: String,
    pub ms_token: String,
    pub xbl_auth: String,
    pub xsts_auth: String,
    pub mc_login: String,
    pub mc_profile: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            mojang_manifest: "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json".into(),
            resources: "https://resources.download.minecraft.net/".into(),
            libraries: "https://libraries.minecraft.net/".into(),
            adoptium: "https://api.adoptium.net/v3/binary/latest/{major}/ga/{os}/{arch}/jre/hotspot/normal/eclipse".into(),
            fabric_profile: "https://meta.fabricmc.net/v2/versions/loader/{mc}/{loader}/profile/json".into(),
            quilt_profile: "https://meta.quiltmc.org/v3/versions/loader/{mc}/{loader}/profile/json".into(),
            forge_maven: "https://maven.minecraftforge.net/net/minecraftforge/forge/".into(),
            neoforge_maven: "https://maven.neoforged.net/releases/".into(),
            curseforge_api: "https://api.curseforge.com/v1".into(),
            github_api: "https://api.github.com".into(),
            github_raw: "https://raw.githubusercontent.com".into(),
            github_web: "https://github.com".into(),
            update_download_prefix: "https://github.com/MDevSolutions/glass-launcher/releases/download/".into(),
            modrinth_api: "https://api.modrinth.com/v2".into(),
            fabric_loaders: "https://meta.fabricmc.net/v2/versions/loader/{mc}".into(),
            fabric_installers: "https://meta.fabricmc.net/v2/versions/installer".into(),
            quilt_loaders: "https://meta.quiltmc.org/v3/versions/loader/{mc}".into(),
            forge_promos: "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json".into(),
            neoforge_versions: "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge".into(),
            neoforge_legacy_versions: "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/forge".into(),
            cf_cdn: vec!["https://edge.forgecdn.net/files".into(), "https://mediafilez.forgecdn.net/files".into()],
            ms_authorize: "https://login.live.com/oauth20_authorize.srf".into(),
            ms_token: "https://login.live.com/oauth20_token.srf".into(),
            xbl_auth: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts_auth: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            mc_login: "https://api.minecraftservices.com/authentication/login_with_xbox".into(),
            mc_profile: "https://api.minecraftservices.com/minecraft/profile".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Auto,
    V4,
    V6,
}
impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Family::Auto => "auto",
            Family::V4 => "IPv4",
            Family::V6 => "IPv6",
        }
    }
    fn idx(self) -> usize {
        match self {
            Family::Auto => 0,
            Family::V4 => 1,
            Family::V6 => 2,
        }
    }
}

pub enum Body<'a> {
    None,
    Json(&'a Value),
    /// Ready-made JSON text (large payloads, e.g. GitHub blobs – no re-serialization).
    Raw(&'a str),
    Form(&'a [(&'a str, &'a str)]),
    /// Anything else, with its content type (e.g. a file upload).
    Bytes { kind: &'a str, data: &'a [u8] },
}

#[derive(Default, Clone)]
pub struct DlOpts {
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub retries: u32,
    pub on_progress: Option<Arc<dyn Fn(u64, u64) + Send + Sync>>,
}

#[derive(Debug, Clone)]
pub struct Downloaded {
    pub sha1: String,
    pub size: u64,
}

/// Total number of downloaded bytes (all downloads) – the speed shown in the task bar is computed from it.
pub static DL_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn dl_bytes() -> u64 {
    DL_BYTES.load(std::sync::atomic::Ordering::Relaxed)
}
fn count_dl(n: usize) {
    DL_BYTES.fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
}

enum Src {
    #[cfg(feature = "pocket")]
    B(crate::browser::Transfer),
    N(std::pin::Pin<Box<dyn futures_util::Stream<Item = std::result::Result<bytes::Bytes, reqwest::Error>> + Send>>),
}
impl Src {
    async fn next(&mut self, url: &str) -> Option<Result<Vec<u8>>> {
        match self {
            #[cfg(feature = "pocket")]
            Src::B(t) => t.chunk().await,
            Src::N(s) => s.next().await.map(|r| r.map(|b| b.to_vec()).map_err(|e| classify(url, &e))),
        }
    }
}

pub struct Http {
    clients: [reqwest::Client; 3],
    prefer: Mutex<HashMap<String, Family>>,
    #[cfg(feature = "pocket")]
    bridge: Mutex<Option<Arc<crate::browser::Bridge>>>,
    #[cfg(feature = "pocket")]
    bridge_fails: std::sync::atomic::AtomicU32,
}

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn build_client(fam: Family, proxy: Option<&str>) -> Result<reqwest::Client> {
    let mut b = reqwest::Client::builder()
        .user_agent(UA)
        .connect_timeout(Duration::from_secs(10))
        .tcp_keepalive(Some(Duration::from_secs(30)))
        .pool_idle_timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(10));
    match fam {
        Family::V4 => b = b.local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
        Family::V6 => b = b.local_address(IpAddr::V6(Ipv6Addr::UNSPECIFIED)),
        Family::Auto => {}
    }
    if let Some(p) = proxy.map(str::trim).filter(|p| !p.is_empty()) {
        b = b.proxy(reqwest::Proxy::all(p).map_err(|e| Error::msg(format!("Invalid proxy address \"{p}\": {e}")))?);
    }
    b.build().map_err(|e| Error::msg(format!("Could not create the HTTP client: {}", chain(&e))))
}

/// Turns a raw network error into a readable message.
pub fn explain(url: &str, detail: &str, timed_out: bool) -> String {
    let d = detail.to_lowercase();
    let hint = if d.contains("dns") || d.contains("failed to lookup") || d.contains("no such host") || d.contains("os error 11001") || d.contains("name or service not known") {
        "Cannot find the server (DNS). Check your internet connection or DNS settings."
    } else if d.contains("certificate") || d.contains("cert") || d.contains("ssl") || d.contains("tls handshake") || d.contains("schannel") || d.contains("sec_e_") {
        "HTTPS certificate error. An antivirus or proxy may be replacing certificates."
    } else if timed_out || d.contains("timed out") || d.contains("timeout") || d.contains("os error 10060") {
        "The server is not responding in time. A firewall, antivirus or proxy may be blocking the connection."
    } else if d.contains("refused") || d.contains("os error 10061") {
        "The server refused the connection."
    } else if d.contains("reset") || d.contains("os error 10054") || d.contains("broken pipe") || d.contains("closed before") || d.contains("connection closed") {
        "The connection was dropped (firewall, antivirus or an unstable network)."
    } else if d.contains("unreachable") || d.contains("os error 10051") || d.contains("os error 10065") || d.contains("network is down") {
        "No internet connection, or the route to the server is blocked."
    } else if d.contains("proxy") || d.contains("tunnel") {
        "Proxy server problem."
    } else {
        "Unknown network error."
    };
    let last = detail.split("  ←  ").last().unwrap_or(detail);
    format!("Could not connect to {}. {} [{}]", host_of(url), hint, last)
}

fn classify(url: &str, e: &reqwest::Error) -> Error {
    let detail = chain(e);
    Error::Net { msg: explain(url, &detail, e.is_timeout()), detail }
}

/// Time allowed for a request: the usual 30 s plus the time a slow line (64 KB/s) needs to send the body.
/// A fixed limit made every upload of a bigger world file fail, however well the connection worked.
fn request_timeout(upload: usize) -> Duration {
    REQUEST_TIMEOUT + Duration::from_secs(upload as u64 / (64 * 1024))
}

fn timeout_err(url: &str, what: &str, after: Duration) -> Error {
    Error::Net {
        msg: format!("Server {} did not respond within {} s ({what}). A firewall, antivirus or proxy may be blocking the connection.", host_of(url), after.as_secs()),
        detail: format!("timeout: {what}"),
    }
}

impl Http {
    pub fn new(proxy: Option<&str>) -> Result<Self> {
        Ok(Http {
            clients: [build_client(Family::Auto, proxy)?, build_client(Family::V4, proxy)?, build_client(Family::V6, proxy)?],
            prefer: Mutex::new(HashMap::new()),
            #[cfg(feature = "pocket")]
            bridge: Mutex::new(None),
            #[cfg(feature = "pocket")]
            bridge_fails: std::sync::atomic::AtomicU32::new(0),
        })
    }

    /// Enables routing requests through Chromium (the WebView2 window). Bridge errors fall back to the regular network.
    #[cfg(feature = "pocket")]
    pub fn set_bridge(&self, b: Option<Arc<crate::browser::Bridge>>) {
        *self.bridge.lock().unwrap() = b;
    }
    /// Counts successful/failed requests through Chromium; after a streak of failures the bridge is switched off.
    #[cfg(feature = "pocket")]
    fn bridge_result(&self, ok: bool) {
        use std::sync::atomic::Ordering::Relaxed;
        if ok {
            self.bridge_fails.store(0, Relaxed);
        } else if self.bridge_fails.fetch_add(1, Relaxed) + 1 >= 5 {
            lwarn!("Chromium failed 5 times in a row – disabling the bridge and using the regular network.");
            self.set_bridge(None);
        }
    }
    #[cfg(feature = "pocket")]
    pub fn bridge(&self) -> Option<Arc<crate::browser::Bridge>> {
        self.bridge.lock().unwrap().clone()
    }

    #[cfg(feature = "pocket")]
    async fn bridge_json(&self, ctx: &Ctx, b: &Arc<crate::browser::Bridge>, method: &reqwest::Method, url: &str, headers: &[(&str, &str)], body: &Body<'_>) -> Result<Value> {
        let mut hdrs: Vec<(String, String)> = vec![("Accept".into(), "application/json".into())];
        hdrs.extend(headers.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let text = match body {
            Body::None => None,
            Body::Json(j) => {
                hdrs.push(("Content-Type".into(), "application/json".into()));
                Some(j.to_string())
            }
            Body::Raw(t) => {
                hdrs.push(("Content-Type".into(), "application/json".into()));
                Some(t.to_string())
            }
            Body::Form(f) => {
                hdrs.push(("Content-Type".into(), "application/x-www-form-urlencoded".into()));
                Some(url::form_urlencoded::Serializer::new(String::new()).extend_pairs(f.iter()).finish())
            }
            Body::Bytes { .. } => return Err(Error::msg("Binary data does not go through the browser.")),
        };
        let mut t = b.start(method.as_str(), url, hdrs, text);
        let t0 = std::time::Instant::now();
        let (status, _) = tokio::select! { _ = ctx.cancel.cancelled() => return Err(Error::Cancelled), r = t.head(Duration::from_secs(45)) => r? };
        ldebug!("← {status} [Chromium] {} ms  {url}", t0.elapsed().as_millis());
        let mut buf: Vec<u8> = vec![];
        loop {
            let next = tokio::select! { _ = ctx.cancel.cancelled() => return Err(Error::Cancelled), r = tokio::time::timeout(REQUEST_TIMEOUT, t.chunk()) => r };
            match next {
                Err(_) => return Err(timeout_err(url, "reading the response", REQUEST_TIMEOUT)),
                Ok(None) => break,
                Ok(Some(Err(e))) => return Err(e),
                Ok(Some(Ok(c))) => {
                    count_dl(c.len());
                    buf.extend_from_slice(&c)
                }
            }
        }
        let text = String::from_utf8_lossy(&buf).to_string();
        if !(200..300).contains(&status) {
            lwarn!("HTTP {status} {method} {url}  body: {}", text.chars().take(300).collect::<String>().replace('\n', " "));
            return Err(Error::Http { status, url: url.to_string(), body: text });
        }
        serde_json::from_str(&text).map_err(|e| Error::msg(format!("Server {} returned an invalid response: {e}", host_of(url))))
    }

    /// Opens a download through Chromium: (status, length, transfer).
    #[cfg(feature = "pocket")]
    async fn bridge_open(&self, ctx: &Ctx, b: &Arc<crate::browser::Bridge>, url: &str) -> Result<(u16, Option<u64>, crate::browser::Transfer)> {
        let mut t = b.start("GET", url, vec![], None);
        let (status, len) = tokio::select! { _ = ctx.cancel.cancelled() => return Err(Error::Cancelled), r = t.head(Duration::from_secs(45)) => r? };
        Ok((status, len, t))
    }

    fn client(&self, f: Family) -> &reqwest::Client {
        &self.clients[f.idx()]
    }

    fn order(&self, host: &str) -> Vec<Family> {
        let pref = self.prefer.lock().unwrap().get(host).copied();
        let mut v = Vec::with_capacity(3);
        if let Some(p) = pref {
            v.push(p);
        }
        for f in [Family::Auto, Family::V4, Family::V6] {
            if !v.contains(&f) {
                v.push(f);
            }
        }
        v
    }

    /// Sends a request with `upload` bytes of body; if the connection itself fails (timeout/connect), tries another
    /// address family. The first failure is reported: a later "IPv6 unreachable" would only hide the real reason.
    async fn send<F>(&self, ctx: &Ctx, url: &str, upload: usize, make: F) -> Result<reqwest::Response>
    where
        F: Fn(&reqwest::Client) -> reqwest::RequestBuilder,
    {
        let host = host_of(url);
        let limit = request_timeout(upload);
        let mut first: Option<Error> = None;
        for fam in self.order(&host) {
            ctx.check()?;
            let t0 = std::time::Instant::now();
            let fut = make(self.client(fam)).send();
            let res = tokio::select! {
                _ = ctx.cancel.cancelled() => return Err(Error::Cancelled),
                r = tokio::time::timeout(limit, fut) => r,
            };
            match res {
                Ok(Ok(resp)) => {
                    ldebug!("← {} [{}] {} ms  {}", resp.status().as_u16(), fam.name(), t0.elapsed().as_millis(), url);
                    if fam != Family::Auto {
                        self.prefer.lock().unwrap().insert(host.clone(), fam);
                    }
                    return Ok(resp);
                }
                Ok(Err(e)) => {
                    let connect_class = e.is_connect() || e.is_timeout();
                    lwarn!("Request failed [{}] {} ms  {}  |  {}", fam.name(), t0.elapsed().as_millis(), url, chain(&e));
                    first.get_or_insert(classify(url, &e));
                    if !connect_class {
                        break;
                    }
                }
                Err(_) => {
                    lwarn!("Request failed [{}] exceeded {} s  {}", fam.name(), limit.as_secs(), url);
                    first.get_or_insert(timeout_err(url, "connection", limit));
                    if upload > 256 * 1024 {
                        break; // the body was on its way: sending it again over another family only wastes minutes
                    }
                }
            }
        }
        Err(first.unwrap_or_else(|| Error::msg("Unknown network error")))
    }

    pub async fn request_json(&self, ctx: &Ctx, method: reqwest::Method, url: &str, headers: &[(&str, &str)], body: Body<'_>) -> Result<Value> {
        let upload = match &body {
            Body::Raw(t) => t.len(),
            Body::Json(j) => j.to_string().len(),
            _ => 0,
        };
        let mut last: Option<Error> = None;
        for attempt in 0..3u32 {
            ctx.check()?;
            ldebug!("→ {} {}{}", method, url, if attempt > 0 { format!("  (attempt {})", attempt + 1) } else { String::new() });
            let r: Result<Value> = async {
                #[cfg(feature = "pocket")]
                {
                if let Some(b) = self.bridge().filter(|_| !matches!(body, Body::Bytes { .. })) {
                    match self.bridge_json(ctx, &b, &method, url, headers, &body).await {
                        Err(Error::Net { detail, .. }) => {
                            self.bridge_result(false);
                            lwarn!("Chromium could not handle the request ({detail}) – trying the regular network.")
                        }
                        other => {
                            self.bridge_result(true);
                            return other;
                        }
                    }
                }
                }
                let resp = self
                    .send(ctx, url, upload, |c| {
                        let mut rb = c.request(method.clone(), url).header("Accept", "application/json");
                        for (k, v) in headers {
                            rb = rb.header(*k, *v);
                        }
                        match &body {
                            Body::None => rb,
                            Body::Json(j) => rb.json(j),
                            Body::Raw(t) => rb.header("Content-Type", "application/json").body(t.to_string()),
                            Body::Form(f) => rb.form(f),
                            Body::Bytes { kind, data } => rb.header("Content-Type", *kind).body(data.to_vec()),
                        }
                    })
                    .await?;
                let status = resp.status();
                if !status.is_success() {
                    let text = tokio::select! { _ = ctx.cancel.cancelled() => return Err(Error::Cancelled), t = resp.text() => t.unwrap_or_default() };
                    lwarn!("HTTP {} {} {}  body: {}", status.as_u16(), method, url, text.chars().take(300).collect::<String>().replace('\n', " "));
                    return Err(Error::Http { status: status.as_u16(), url: url.to_string(), body: text });
                }
                let text = tokio::select! {
                    _ = ctx.cancel.cancelled() => return Err(Error::Cancelled),
                    t = tokio::time::timeout(REQUEST_TIMEOUT, resp.text()) => match t { Ok(Ok(t)) => t, Ok(Err(e)) => return Err(classify(url, &e)), Err(_) => return Err(timeout_err(url, "reading the response", REQUEST_TIMEOUT)) },
                };
                serde_json::from_str(&text).map_err(|e| Error::msg(format!("Server {} returned an invalid response: {e}", host_of(url))))
            }
            .await;
            match r {
                Ok(v) => return Ok(v),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => {
                    let fatal = matches!(&e, Error::Http { status, .. } if *status >= 400 && *status < 500 && *status != 429);
                    last = Some(e);
                    if fatal || attempt == 2 {
                        break;
                    }
                    crate::linfo!("Retrying the request to {} ({}/3)…", host_of(url), attempt + 2);
                    sleep_cancel(ctx, Duration::from_millis(500 * (attempt as u64 + 1))).await?;
                }
            }
        }
        let e = last.unwrap();
        crate::logger::error_err(&format!("Request failed: {method} {url}"), &e);
        Err(e)
    }

    pub async fn get_json(&self, ctx: &Ctx, url: &str, headers: &[(&str, &str)]) -> Result<Value> {
        self.request_json(ctx, reqwest::Method::GET, url, headers, Body::None).await
    }
    pub async fn post_json(&self, ctx: &Ctx, url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Value> {
        self.request_json(ctx, reqwest::Method::POST, url, headers, Body::Json(body)).await
    }
    pub async fn post_form(&self, ctx: &Ctx, url: &str, form: &[(&str, &str)]) -> Result<Value> {
        self.request_json(ctx, reqwest::Method::POST, url, &[], Body::Form(form)).await
    }

    async fn download_once(&self, ctx: &Ctx, url: &str, dest: &Path, opts: &DlOpts) -> Result<Downloaded> {
        let mut part_os = dest.as_os_str().to_owned();
        part_os.push(".part");
        let part = PathBuf::from(part_os);
        if let Some(dir) = dest.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        #[cfg(not(feature = "pocket"))]
        let src: Option<(u16, Option<u64>, Src)> = None;
        #[cfg(feature = "pocket")]
        let mut src: Option<(u16, Option<u64>, Src)> = None;
        #[cfg(feature = "pocket")]
        if let Some(b) = self.bridge() {
            match self.bridge_open(ctx, &b, url).await {
                Ok((st, len, t)) => {
                    self.bridge_result(true);
                    src = Some((st, len, Src::B(t)))
                }
                Err(Error::Net { detail, .. }) => {
                    self.bridge_result(false);
                    lwarn!("Chromium could not handle the download ({detail}) – trying the regular network.")
                }
                Err(e) => return Err(e),
            }
        }
        let (status, clen, mut stream) = match src {
            Some(x) => x,
            None => {
                let resp = self.send(ctx, url, 0, |c| c.get(url)).await?;
                (resp.status().as_u16(), resp.content_length(), Src::N(Box::pin(resp.bytes_stream())))
            }
        };
        if !(200..300).contains(&status) {
            return Err(Error::Http { status, url: url.to_string(), body: String::new() });
        }
        let total = clen.or(opts.size).unwrap_or(0);
        let file = tokio::fs::File::create(&part).await?;
        let mut out = BufWriter::with_capacity(256 * 1024, file);
        let mut hasher = Sha1::new();
        let mut done: u64 = 0;

        let streamed: Result<()> = async {
            loop {
                let next = tokio::select! {
                    _ = ctx.cancel.cancelled() => return Err(Error::Cancelled),
                    r = tokio::time::timeout(IDLE_TIMEOUT, stream.next(url)) => r,
                };
                match next {
                    Err(_) => return Err(timeout_err(url, "no data received during the download", IDLE_TIMEOUT)),
                    Ok(None) => break,
                    Ok(Some(Err(e))) => return Err(e),
                    Ok(Some(Ok(chunk))) => {
                        hasher.update(&chunk);
                        out.write_all(&chunk).await?;
                        count_dl(chunk.len());
                        done += chunk.len() as u64;
                        if let Some(cb) = &opts.on_progress {
                            cb(done, total);
                        }
                    }
                }
            }
            out.flush().await?;
            Ok(())
        }
        .await;

        drop(out);
        if let Err(e) = streamed {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(e);
        }
        let got = hex(hasher.finalize().as_ref());
        if let Some(expected) = &opts.sha1 {
            if !got.eq_ignore_ascii_case(expected) {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(Error::msg(format!("Invalid file SHA1 (expected {expected}, got {got}): {url}")));
            }
        }
        if let Some(sz) = opts.size {
            if sz != done {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(Error::msg(format!("Invalid file size (expected {sz} B, downloaded {done} B): {url}")));
            }
        }
        tokio::fs::rename(&part, dest).await.map_err(|e| Error::msg(format!("Cannot save the file {}: {e}", dest.display())))?;
        ldebug!("✓ {}  {} B", dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), done);
        Ok(Downloaded { sha1: got, size: done })
    }

    /// Downloads a file from a single URL, with retries.
    pub async fn download(&self, ctx: &Ctx, url: &str, dest: &Path, opts: &DlOpts) -> Result<Downloaded> {
        let mut last: Option<Error> = None;
        for attempt in 0..=opts.retries {
            ctx.check()?;
            ldebug!("⇣ {} → {}{}", url, dest.display(), if attempt > 0 { format!("  (attempt {})", attempt + 1) } else { String::new() });
            match self.download_once(ctx, url, dest, opts).await {
                Ok(d) => return Ok(d),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => {
                    lwarn!("Download failed ({}/{}): {}  |  {}", attempt + 1, opts.retries + 1, url, e.detail());
                    let fatal = matches!(&e, Error::Http { status, .. } if *status >= 400 && *status < 500 && *status != 429);
                    last = Some(e);
                    if fatal {
                        break;
                    }
                    if attempt < opts.retries {
                        sleep_cancel(ctx, Duration::from_millis(600 * (attempt as u64 + 1))).await?;
                    }
                }
            }
        }
        Err(last.unwrap_or_else(|| Error::msg("Download failed")))
    }

    /// Tries successive URLs (e.g. CDN mirrors) until one works.
    pub async fn download_any(&self, ctx: &Ctx, urls: &[String], dest: &Path, opts: &DlOpts) -> Result<Downloaded> {
        let mut last: Option<Error> = None;
        for u in urls {
            match self.download(ctx, u, dest, opts).await {
                Ok(d) => return Ok(d),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| Error::msg("No URLs to download from")))
    }

    /// Diagnostics: a request through Chromium (if the bridge is active).
    #[cfg(feature = "pocket")]
    pub async fn probe_browser(&self, url: &str, headers: &[(&str, &str)], timeout: Duration) -> Option<std::result::Result<u16, String>> {
        let b = self.bridge()?;
        let mut t = b.start("GET", url, headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), None);
        Some(match t.head(timeout).await {
            Ok((s, _)) => Ok(s),
            Err(e) => Err(e.to_string()),
        })
    }

    /// For diagnostics: a single request using the chosen address family, with no retries and no fallback.
    pub async fn probe(&self, fam: Family, url: &str, headers: &[(&str, &str)], timeout: Duration) -> std::result::Result<u16, String> {
        let mut rb = self.client(fam).get(url);
        for (k, v) in headers {
            rb = rb.header(*k, *v);
        }
        match tokio::time::timeout(timeout, rb.send()).await {
            Err(_) => Err(format!("timed out ({} s)", timeout.as_secs())),
            Ok(Err(e)) => Err(explain(url, &chain(&e), e.is_timeout())),
            Ok(Ok(r)) => Ok(r.status().as_u16()),
        }
    }
}

pub async fn sleep_cancel(ctx: &Ctx, d: Duration) -> Result<()> {
    tokio::select! {
        _ = ctx.cancel.cancelled() => Err(Error::Cancelled),
        _ = tokio::time::sleep(d) => Ok(()),
    }
}

/// Parallel execution with a limit. The first error aborts the rest (dropped futures get cancelled).
pub async fn pool<T, F, Fut>(ctx: &Ctx, items: Vec<T>, limit: usize, f: F) -> Result<()>
where
    F: Fn(T) -> Fut,
    Fut: Future<Output = Result<()>>,
{
    let mut s = futures_util::stream::iter(items)
        .map(|it| {
            let fut = f(it);
            async move {
                ctx.check()?;
                fut.await
            }
        })
        .buffer_unordered(limit.max(1));
    while let Some(r) = s.next().await {
        r?;
    }
    Ok(())
}

/// SHA1 of a file (blocking – call it inside spawn_blocking).
pub fn sha1_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha1::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(h.finalize().as_ref()))
}
