//! Favourite servers: a list in `data/servers.json`, status checks (Server List Ping) and quick join.
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::store::{read_json, write_json_atomic};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub address: String,
    /// Instance to launch on quick join (empty = last played).
    pub instance: String,
}

pub fn load(paths: &Paths) -> Vec<Server> {
    read_json(&paths.data.join("servers.json")).unwrap_or_default()
}

pub fn save(paths: &Paths, list: &[Server]) -> Result<()> {
    write_json_atomic(&paths.data.join("servers.json"), &list)
}

/// "host" | "host:port" → (host, port). Returns None for an empty/invalid address.
pub fn parse_addr(a: &str) -> Option<(String, u16)> {
    let a = a.trim().trim_start_matches("minecraft://");
    if a.is_empty() || a.len() > 255 || a.chars().any(|c| c.is_whitespace() || c == '/' || c == '"' || c == '\\') {
        return None;
    }
    if let Some((h, p)) = a.rsplit_once(':') {
        if !h.is_empty() && !h.contains(':') {
            return Some((h.to_string(), p.parse().ok().filter(|p| *p > 0)?));
        }
    }
    Some((a.to_string(), 25565))
}

/// Does this Minecraft version have quick play (start straight into a world or server)?
pub fn quick_play(mc: &str) -> bool {
    let minor = mc.strip_prefix("1.").and_then(|r| r.split(['.', '-']).next()).and_then(|m| m.parse::<u32>().ok());
    match minor {
        Some(m) => m >= 20,
        None => !mc.starts_with("1."), // snapshots like "24w14a" and versions like "26.1"
    }
}

/// Game arguments for joining a server (new versions: quick play; older: --server/--port).
pub fn join_args(mc: &str, host: &str, port: u16) -> Vec<String> {
    if quick_play(mc) {
        vec!["--quickPlayMultiplayer".into(), format!("{host}:{port}")]
    } else {
        vec!["--server".into(), host.into(), "--port".into(), port.to_string()]
    }
}

fn varint(mut v: u32, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

async fn read_varint(s: &mut TcpStream) -> std::io::Result<u32> {
    let (mut n, mut shift) = (0u32, 0);
    loop {
        let b = s.read_u8().await?;
        n |= ((b & 0x7f) as u32) << shift;
        if b & 0x80 == 0 {
            return Ok(n);
        }
        shift += 7;
        if shift > 35 {
            return Err(std::io::Error::other("bad VarInt"));
        }
    }
}

fn flatten_motd(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(o) => {
            let mut t = o.get("text").and_then(Value::as_str).unwrap_or("").to_string();
            if let Some(extra) = o.get("extra").and_then(Value::as_array) {
                for e in extra {
                    t.push_str(&flatten_motd(e));
                }
            }
            t
        }
        Value::Array(a) => a.iter().map(flatten_motd).collect(),
        _ => String::new(),
    }
}

fn strip_codes(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '§' {
            it.next();
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub online: bool,
    pub players: u32,
    pub max: u32,
    pub version: String,
    pub motd: String,
    pub ping_ms: u64,
    pub error: Option<String>,
}

pub async fn ping(addr: &str) -> Status {
    let off = |e: String| Status { online: false, players: 0, max: 0, version: String::new(), motd: String::new(), ping_ms: 0, error: Some(e) };
    let Some((host, port)) = parse_addr(addr) else { return off("Invalid address".into()) };
    let r = tokio::time::timeout(Duration::from_secs(5), async {
        let t0 = Instant::now();
        let mut s = TcpStream::connect((host.as_str(), port)).await.map_err(|e| Error::msg(format!("Cannot connect: {e}")))?;
        let mut hs = vec![0u8];
        varint(765, &mut hs);
        varint(host.len() as u32, &mut hs);
        hs.extend(host.as_bytes());
        hs.extend(port.to_be_bytes());
        varint(1, &mut hs);
        let mut pkt = vec![];
        varint(hs.len() as u32, &mut pkt);
        pkt.extend(hs);
        pkt.extend([1u8, 0u8]);
        s.write_all(&pkt).await?;
        let len = read_varint(&mut s).await? as usize;
        if len == 0 || len > 1 << 20 {
            return Err(Error::msg("Unexpected server response"));
        }
        let _id = read_varint(&mut s).await?;
        let jl = read_varint(&mut s).await? as usize;
        if jl > len || jl > 1 << 20 {
            return Err(Error::msg("Unexpected server response"));
        }
        let mut buf = vec![0u8; jl];
        s.read_exact(&mut buf).await?;
        let ms = t0.elapsed().as_millis() as u64;
        let v: Value = serde_json::from_slice(&buf)?;
        Ok::<_, Error>(Status {
            online: true,
            players: v["players"]["online"].as_u64().unwrap_or(0) as u32,
            max: v["players"]["max"].as_u64().unwrap_or(0) as u32,
            version: v["version"]["name"].as_str().unwrap_or("").to_string(),
            motd: strip_codes(&flatten_motd(&v["description"])),
            ping_ms: ms,
            error: None,
        })
    })
    .await;
    match r {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => off(e.detail()),
        Err(_) => off("Server is not responding (timed out)".into()),
    }
}

// ───────────────────────── import from servers.dat ─────────────────────────

/// Minimal read-only NBT parser (no compression) – extracts the `servers[].{name,ip}` entries.
pub fn parse_servers_dat(data: &[u8]) -> Vec<(String, String)> {
    struct R<'a>(&'a [u8], usize);
    impl R<'_> {
        fn take(&mut self, n: usize) -> Option<&[u8]> {
            let e = self.1.checked_add(n)?;
            let s = self.0.get(self.1..e)?;
            self.1 = e;
            Some(s)
        }
        fn u8(&mut self) -> Option<u8> { Some(self.take(1)?[0]) }
        fn i32(&mut self) -> Option<i32> { Some(i32::from_be_bytes(self.take(4)?.try_into().ok()?)) }
        fn u16(&mut self) -> Option<usize> { Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?) as usize) }
        fn string(&mut self) -> Option<String> {
            let n = self.u16()?;
            Some(String::from_utf8_lossy(self.take(n)?).to_string())
        }
    }
    // returns a value only for String; skips the rest. depth guards against excessive recursion
    fn skip(r: &mut R, t: u8, depth: u32) -> Option<()> {
        if depth > 16 { return None; }
        match t {
            1 => { r.take(1)?; }
            2 => { r.take(2)?; }
            3 | 5 => { r.take(4)?; }
            4 | 6 => { r.take(8)?; }
            7 => { let n = r.i32()?; r.take(usize::try_from(n).ok()?)?; }
            8 => { r.string()?; }
            9 => {
                let it = r.u8()?;
                let n = r.i32()?;
                for _ in 0..n.max(0) { if it == 0 { break; } skip(r, it, depth + 1)?; }
            }
            10 => loop {
                let t = r.u8()?;
                if t == 0 { break; }
                r.string()?;
                skip(r, t, depth + 1)?;
            },
            11 => { let n = r.i32()?; r.take(usize::try_from(n).ok()?.checked_mul(4)?)?; }
            12 => { let n = r.i32()?; r.take(usize::try_from(n).ok()?.checked_mul(8)?)?; }
            _ => return None,
        }
        Some(())
    }
    let mut out = vec![];
    let mut r = R(data, 0);
    let run = |r: &mut R, out: &mut Vec<(String, String)>| -> Option<()> {
        if r.u8()? != 10 { return None; }
        r.string()?;
        loop {
            let t = r.u8()?;
            if t == 0 { break; }
            let name = r.string()?;
            if t == 9 && name == "servers" {
                let it = r.u8()?;
                let n = r.i32()?;
                for _ in 0..n.clamp(0, 500) {
                    if it != 10 { return None; }
                    let (mut nm, mut ip) = (String::new(), String::new());
                    loop {
                        let t2 = r.u8()?;
                        if t2 == 0 { break; }
                        let k = r.string()?;
                        if t2 == 8 && (k == "name" || k == "ip") {
                            let v = r.string()?;
                            if k == "name" { nm = v } else { ip = v }
                        } else {
                            skip(r, t2, 2)?;
                        }
                    }
                    if !ip.is_empty() { out.push((nm, ip)); }
                }
            } else {
                skip(r, t, 1)?;
            }
        }
        Some(())
    };
    let _ = run(&mut r, &mut out);
    out
}

/// Adds servers from the instance's `servers.dat` to the list (no duplicates). Returns the number added.
pub fn import_dat(paths: &Paths, inst_id: &str) -> Result<usize> {
    let f = paths.game_dir(inst_id).join("servers.dat");
    let data = std::fs::read(&f).map_err(|_| Error::msg("This instance has no saved servers yet (servers.dat appears after you add a server in the game)."))?;
    let found = parse_servers_dat(&data);
    let mut list = load(paths);
    let mut added = 0;
    for (name, ip) in found {
        let Some((host, port)) = parse_addr(&ip) else { continue };
        let addr = if port == 25565 { host.clone() } else { format!("{host}:{port}") };
        if list.iter().any(|s| s.address.eq_ignore_ascii_case(&addr)) { continue; }
        list.push(Server { id: format!("s{}-{added}", chrono::Utc::now().timestamp_millis()), name: if name.trim().is_empty() { host } else { name.chars().take(40).collect() }, address: addr, instance: inst_id.to_string() });
        added += 1;
    }
    if added > 0 { save(paths, &list)?; }
    Ok(added)
}
