//! Chromium network bridge: requests are performed by a hidden WebView2 window (the Edge/Chromium network stack, so
//! system proxy, PAC/WPAD, certificates and firewalls treat them like a browser). Data comes back to Rust over IPC (base64).
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::error::{host_of, Error, Result};

pub enum Msg {
    Head(u16, Option<u64>),
    Chunk(Vec<u8>),
    End,
    Err(String),
}

pub struct Bridge {
    next: AtomicU64,
    map: Mutex<HashMap<u64, UnboundedSender<Msg>>>,
    eval: Arc<dyn Fn(String) + Send + Sync>,
}

pub struct Transfer {
    id: u64,
    rx: UnboundedReceiver<Msg>,
    bridge: Arc<Bridge>,
    url: String,
}

impl Bridge {
    /// `eval` runs a JS snippet in the hidden network window (UI thread).
    pub fn new(eval: Arc<dyn Fn(String) + Send + Sync>) -> Arc<Self> {
        Arc::new(Bridge { next: AtomicU64::new(1), map: Mutex::new(HashMap::new()), eval })
    }

    pub fn start(self: &Arc<Self>, method: &str, url: &str, headers: Vec<(String, String)>, body: Option<String>) -> Transfer {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = unbounded_channel();
        self.map.lock().unwrap().insert(id, tx);
        let h: serde_json::Map<String, Value> = headers.into_iter().map(|(k, v)| (k, Value::String(v))).collect();
        // large request bodies are sent in pieces so a single script never exceeds its size limit
        const CHUNK: usize = 256 * 1024;
        let mut chunked = false;
        let mut body = body;
        if body.as_ref().map(|b| b.len() > CHUNK).unwrap_or(false) {
            let text = body.take().unwrap();
            let mut start = 0;
            while start < text.len() {
                let mut end = (start + CHUNK).min(text.len());
                while !text.is_char_boundary(end) {
                    end += 1;
                }
                (self.eval)(format!("window.__netBody({id},{})", Value::String(text[start..end].to_string())));
                start = end;
            }
            chunked = true;
        }
        let req = json!({"method": method, "url": url, "headers": h, "body": body, "chunked": chunked});
        (self.eval)(format!("window.__netStart({id},{req})"));
        Transfer { id, rx, bridge: self.clone(), url: url.to_string() }
    }

    /// Messages from the network window (`window.ipc.postMessage`).
    pub fn on_message(&self, raw: &str) {
        let Ok(m) = serde_json::from_str::<Value>(raw) else { return };
        let Some(id) = m["id"].as_u64() else { return };
        let msg = match m["t"].as_str() {
            Some("h") => Msg::Head(m["status"].as_u64().unwrap_or(0) as u16, m["length"].as_u64()),
            Some("c") => match base64::engine::general_purpose::STANDARD.decode(m["b"].as_str().unwrap_or("")) {
                Ok(b) => Msg::Chunk(b),
                Err(e) => Msg::Err(format!("decode error: {e}")),
            },
            Some("e") => Msg::End,
            Some("x") => Msg::Err(m["err"].as_str().unwrap_or("network error").to_string()),
            _ => return,
        };
        let terminal = matches!(msg, Msg::End | Msg::Err(_));
        let mut map = self.map.lock().unwrap();
        if let Some(tx) = map.get(&id) {
            let _ = tx.send(msg);
        }
        if terminal {
            map.remove(&id);
        }
    }
}

impl Transfer {
    pub async fn head(&mut self, timeout: Duration) -> Result<(u16, Option<u64>)> {
        match tokio::time::timeout(timeout, self.rx.recv()).await {
            Err(_) => Err(Error::Net { msg: format!("The browser (Chromium) got no response from {} within {} s.", host_of(&self.url), timeout.as_secs()), detail: "chromium: head timeout".into() }),
            Ok(Some(Msg::Head(s, l))) => Ok((s, l)),
            Ok(Some(Msg::Err(e))) => Err(self.net_err(&e)),
            Ok(_) => Err(Error::Net { msg: "Unexpected response from the Chromium bridge.".into(), detail: "chromium: bad head".into() }),
        }
    }

    /// Next piece of data; `None` = end of stream.
    pub async fn chunk(&mut self) -> Option<Result<Vec<u8>>> {
        match self.rx.recv().await {
            Some(Msg::Chunk(b)) => Some(Ok(b)),
            Some(Msg::End) | None => None,
            Some(Msg::Err(e)) => Some(Err(self.net_err(&e))),
            Some(Msg::Head(..)) => Some(Err(Error::msg("Unexpected response header."))),
        }
    }

    fn net_err(&self, e: &str) -> Error {
        Error::Net { msg: format!("Could not connect to {} (via Chromium): {e}", host_of(&self.url)), detail: format!("chromium: {e}") }
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        self.bridge.map.lock().unwrap().remove(&self.id);
        (self.bridge.eval)(format!("window.__netAbort({})", self.id));
    }
}
