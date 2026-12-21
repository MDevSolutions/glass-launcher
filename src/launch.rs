//! Building JVM/game arguments and launching the Minecraft process.
use std::path::{Path, PathBuf};
use std::process::Stdio;

use regex::Regex;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::error::{Error, Result};
use crate::mojang::{rules_allow, Prepared};
use crate::paths::Paths;
use crate::store::{Config, Instance};
use crate::{ldebug, linfo};

const DEFAULT_JVM_FLAGS: [&str; 3] = ["-XX:+UseG1GC", "-XX:+UnlockExperimentalVMOptions", "-XX:MaxGCPauseMillis=50"];
pub const SEP: &str = if cfg!(windows) { ";" } else { ":" };

#[derive(Clone, Debug)]
pub struct GameAccount {
    pub microsoft: bool,
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub xuid: String,
}

#[derive(Clone, Debug)]
pub struct Cmd {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

/// Parses `KEY=VALUE` lines (empty lines and `#` comments are skipped). Also returns the list of invalid lines.
pub fn parse_env(text: &str) -> (Vec<(String, String)>, Vec<String>) {
    let (mut ok, mut bad) = (vec![], vec![]);
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        match l.split_once('=') {
            Some((k, v)) if !k.trim().is_empty() && k.trim().chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.trim().starts_with(|c: char| c.is_ascii_digit()) => ok.push((k.trim().to_string(), v.trim().to_string())),
            _ => bad.push(l.to_string()),
        }
    }
    (ok, bad)
}

/// JVM flags tuned for the G1 garbage collector (proven sets for heavily modded games).
pub const TUNED_JVM_FLAGS: [&str; 16] = [
    "-XX:+UseG1GC", "-XX:+ParallelRefProcEnabled", "-XX:MaxGCPauseMillis=200", "-XX:+UnlockExperimentalVMOptions", "-XX:+DisableExplicitGC",
    "-XX:G1NewSizePercent=30", "-XX:G1MaxNewSizePercent=40", "-XX:G1HeapRegionSize=8M", "-XX:G1ReservePercent=20", "-XX:G1HeapWastePercent=5",
    "-XX:G1MixedGCCountTarget=4", "-XX:InitiatingHeapOccupancyPercent=15", "-XX:G1MixedGCLiveThresholdPercent=90", "-XX:G1RSetUpdatingPauseTimePercent=5",
    "-XX:SurvivorRatio=32", "-XX:MaxTenuringThreshold=1",
];

pub fn split_args(s: &str) -> Vec<String> {
    let re = Regex::new(r#"(?:[^\s"]+|"[^"]*")+"#).unwrap();
    re.find_iter(s).map(|m| m.as_str().trim_matches('"').to_string()).collect()
}

pub fn substitute(s: &str, vars: &std::collections::HashMap<&str, String>) -> String {
    let re = Regex::new(r"\$\{([^}]+)\}").unwrap();
    re.replace_all(s, |c: &regex::Captures| vars.get(&c[1]).cloned().unwrap_or_default()).to_string()
}

pub fn expand_args(list: Option<&Value>, vars: &std::collections::HashMap<&str, String>, features: &Value) -> Vec<String> {
    let mut out = vec![];
    for a in list.and_then(Value::as_array).into_iter().flatten() {
        if let Some(s) = a.as_str() {
            out.push(substitute(s, vars));
            continue;
        }
        if !rules_allow(a.get("rules"), features) {
            continue;
        }
        match &a["value"] {
            Value::Array(v) => out.extend(v.iter().filter_map(Value::as_str).map(|s| substitute(s, vars))),
            Value::String(s) => out.push(substitute(s, vars)),
            _ => {}
        }
    }
    out
}

pub fn build_command(paths: &Paths, prep: &Prepared, inst: &Instance, acc: &GameAccount, cfg: &Config, java: &Path, game_dir: &Path) -> Cmd {
    let json = &prep.json;
    let cp = prep.classpath.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>().join(SEP);
    let s = |p: &Path| p.to_string_lossy().to_string();
    let mut vars: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    vars.insert("auth_player_name", acc.name.clone());
    vars.insert("auth_uuid", acc.uuid.clone());
    vars.insert("auth_access_token", acc.access_token.clone());
    vars.insert("auth_session", format!("token:{}:{}", acc.access_token, acc.uuid));
    vars.insert("auth_xuid", acc.xuid.clone());
    vars.insert("clientid", String::new());
    vars.insert("user_type", if acc.microsoft { "msa" } else { "legacy" }.into());
    vars.insert("user_properties", "{}".into());
    vars.insert("version_name", json["id"].as_str().unwrap_or("").into());
    vars.insert("version_type", json["type"].as_str().unwrap_or("release").into());
    vars.insert("game_directory", s(game_dir));
    vars.insert("assets_root", s(&paths.assets));
    vars.insert("assets_index_name", prep.assets.index_name.clone());
    vars.insert("game_assets", s(prep.assets.virtual_dir.as_deref().unwrap_or(&paths.assets)));
    vars.insert("natives_directory", s(&prep.natives_dir));
    vars.insert("launcher_name", "GlassLauncher".into());
    vars.insert("launcher_version", "2.0.0".into());
    vars.insert("classpath", cp.clone());
    vars.insert("classpath_separator", SEP.into());
    vars.insert("library_directory", s(&paths.libraries));
    vars.insert("primary_jar", s(&prep.jar_path));
    vars.insert("path", prep.log_config.as_deref().map(s).unwrap_or_default());
    let features = json!({});

    let ram = inst.ram.filter(|r| *r > 0).unwrap_or(if cfg.ram > 0 { cfg.ram } else { 4096 });
    let mut jvm: Vec<String> = vec![format!("-Xmx{ram}M"), format!("-Xms{}M", ram.min(1024)), "-Dfile.encoding=UTF-8".into()];
    let custom = split_args(if !inst.java_args.is_empty() { &inst.java_args } else { &cfg.java_args });
    if custom.is_empty() {
        if cfg.jvm_profile == "basic" || ram < 3072 {
            jvm.extend(DEFAULT_JVM_FLAGS.iter().map(|s| s.to_string()));
        } else {
            jvm.extend(TUNED_JVM_FLAGS.iter().map(|s| s.to_string()));
            jvm.push("-XX:+PerfDisableSharedMem".into());
        }
    } else {
        jvm.extend(custom);
    }

    let mut json_jvm = if json["arguments"]["jvm"].is_array() {
        expand_args(Some(&json["arguments"]["jvm"]), &vars, &features)
    } else {
        expand_args(
            Some(&json!(["-Djava.library.path=${natives_directory}", "-Dminecraft.launcher.brand=${launcher_name}", "-Dminecraft.launcher.version=${launcher_version}", "-cp", "${classpath}"])),
            &vars,
            &features,
        )
    };
    if !json_jvm.iter().any(|a| a == "-cp" || a == "-classpath") {
        json_jvm.push("-cp".into());
        json_jvm.push(cp);
    }
    jvm.extend(json_jvm);
    if let (Some(arg), Some(_)) = (&prep.log_arg, &prep.log_config) {
        jvm.push(substitute(arg, &vars));
    }

    let game: Vec<String> = if json["arguments"]["game"].is_array() {
        expand_args(Some(&json["arguments"]["game"]), &vars, &features)
    } else {
        json["minecraftArguments"].as_str().unwrap_or("").split(' ').filter(|a| !a.is_empty()).map(|a| substitute(a, &vars)).collect()
    };
    let mut args = jvm;
    args.push(json["mainClass"].as_str().unwrap_or("").to_string());
    args.extend(game);
    if inst.fullscreen {
        args.push("--fullscreen".into());
    } else if inst.width >= 320 && inst.height >= 240 {
        args.extend(["--width".into(), inst.width.to_string(), "--height".into(), inst.height.to_string()]);
    }
    let (env, _) = parse_env(&inst.env);
    Cmd { exe: java.to_path_buf(), args, cwd: game_dir.to_path_buf(), env }
}

pub fn masked_command(cmd: &Cmd, token: &str) -> String {
    std::iter::once(cmd.exe.to_string_lossy().to_string())
        .chain(cmd.args.iter().cloned())
        .map(|a| if !token.is_empty() && token != "0" { a.replace(token, "***") } else { a })
        .map(|a| if a.chars().any(char::is_whitespace) { format!("\"{a}\"") } else { a })
        .collect::<Vec<_>>()
        .join(" ")
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir_all(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

pub struct Running {
    pub pid: u32,
    /// Exit code (None – killed/unknown) after the game ends.
    pub exited: tokio::sync::oneshot::Receiver<Option<i32>>,
}

/// Launches the game; every output line goes to `on_line`.
pub async fn launch_game(paths: &Paths, prep: &Prepared, cmd: &Cmd, token: &str, on_line: impl Fn(String) + Send + Sync + 'static) -> Result<Running> {
    tokio::fs::create_dir_all(&cmd.cwd).await?;
    if prep.assets.map_to_resources {
        if let Some(vd) = &prep.assets.virtual_dir {
            let res = cmd.cwd.join("resources");
            if !res.exists() {
                let _ = copy_dir_all(vd, &res);
            }
        }
    }
    linfo!("Starting the game: {}  (arguments: {}, classpath: {} files, directory: {})", cmd.exe.display(), cmd.args.len(), prep.classpath.len(), cmd.cwd.display());
    let masked = masked_command(cmd, token);
    ldebug!("Full command (token masked): {masked}");
    let _ = tokio::fs::write(paths.logs.join("last-launch.txt"), &masked).await;

    let mut c = tokio::process::Command::new(&cmd.exe);
    c.envs(cmd.env.iter().map(|(k, v)| (k, v))).args(&cmd.args).current_dir(&cmd.cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::proc::configure(&mut c);
    c.kill_on_drop(false); // the game must live independently of launcher tasks
    let mut child = c.spawn().map_err(|e| Error::msg(format!("Cannot start Java ({}): {e}", cmd.exe.display())))?;
    let pid = child.id().unwrap_or(0);
    let on_line = std::sync::Arc::new(on_line);
    let mut readers = vec![];
    if let Some(o) = child.stdout.take() {
        let f = on_line.clone();
        readers.push(tokio::spawn(async move {
            let mut l = BufReader::new(o).lines();
            while let Ok(Some(x)) = l.next_line().await {
                if !x.is_empty() {
                    f(x)
                }
            }
        }));
    }
    if let Some(o) = child.stderr.take() {
        let f = on_line.clone();
        readers.push(tokio::spawn(async move {
            let mut l = BufReader::new(o).lines();
            while let Ok(Some(x)) = l.next_line().await {
                if !x.is_empty() {
                    f(x)
                }
            }
        }));
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let st = child.wait().await.ok().and_then(|s| s.code());
        for r in readers {
            let _ = r.await;
        }
        let _ = tx.send(st);
    });
    Ok(Running { pid, exited: rx })
}

/// Runs the player's command (before launch / after the game closes) in the system shell with a timeout.
pub async fn run_hook(label: &str, command: &str, cwd: &Path, env: &[(String, String)], timeout: std::time::Duration) -> Result<()> {
    let command = command.trim();
    if command.is_empty() {
        return Ok(());
    }
    linfo!("Command ({label}): {command}");
    #[cfg(windows)]
    let mut c = {
        let mut c = tokio::process::Command::new("cmd");
        c.arg("/C").arg(command);
        c
    };
    #[cfg(not(windows))]
    let mut c = {
        let mut c = tokio::process::Command::new("sh");
        c.arg("-c").arg(command);
        c
    };
    c.current_dir(cwd).envs(env.iter().map(|(k, v)| (k, v))).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::proc::configure(&mut c);
    c.kill_on_drop(true);
    let out = match tokio::time::timeout(timeout, c.output()).await {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => return Err(Error::msg(format!("Cannot run the command ({label}): {e}"))),
        Err(_) => return Err(Error::msg(format!("The command ({label}) ran longer than {} s and was stopped.", timeout.as_secs()))),
    };
    for l in String::from_utf8_lossy(&out.stdout).lines().chain(String::from_utf8_lossy(&out.stderr).lines()).take(40) {
        linfo!("[{label}] {l}");
    }
    if !out.status.success() {
        return Err(Error::msg(format!("The command ({label}) failed (exit code {}).", out.status.code().map(|c| c.to_string()).unwrap_or_else(|| "?".into()))));
    }
    Ok(())
}

/// The game's logging config (Mojang's `client-1.12.xml`) makes Java print every record as multi-line log4j XML.
/// This folds each `<log4j:Event>…</log4j:Event>` block into one readable line:
/// `LEVEL [thread] logger: message` (stack traces follow as separate lines).
#[derive(Default)]
pub struct Log4jFolder {
    buf: Option<String>,
}

impl Log4jFolder {
    /// Feeds one raw output line; returns the lines to show (possibly none while an event is still being collected).
    pub fn feed(&mut self, raw: &str) -> Vec<(crate::logger::Level, String)> {
        let t = raw.trim();
        if let Some(buf) = self.buf.as_mut() {
            buf.push('\n');
            buf.push_str(raw);
            if t.contains("</log4j:Event>") {
                let ev = self.buf.take().unwrap_or_default();
                return Self::render(&ev);
            }
            if buf.len() > 200_000 {
                self.buf = None; // runaway block: give up and drop it
            }
            return vec![];
        }
        if t.starts_with("<log4j:Event") {
            if t.contains("</log4j:Event>") {
                return Self::render(t);
            }
            self.buf = Some(raw.to_string());
            return vec![];
        }
        if t.is_empty() {
            return vec![];
        }
        vec![(crate::logger::Level::Info, t.to_string())]
    }

    fn attr(ev: &str, name: &str) -> String {
        let key = format!("{name}=\"");
        ev.find(&key)
            .and_then(|i| {
                let rest = &ev[i + key.len()..];
                rest.find('"').map(|j| rest[..j].to_string())
            })
            .unwrap_or_default()
    }

    fn cdata(ev: &str, tag: &str) -> String {
        let open = format!("<log4j:{tag}>");
        let close = format!("</log4j:{tag}>");
        let (Some(a), Some(b)) = (ev.find(&open), ev.find(&close)) else { return String::new() };
        if b < a + open.len() {
            return String::new();
        }
        let inner = ev[a + open.len()..b].trim();
        inner.strip_prefix("<![CDATA[").and_then(|x| x.strip_suffix("]]>")).unwrap_or(inner).trim_end().to_string()
    }

    fn render(ev: &str) -> Vec<(crate::logger::Level, String)> {
        use crate::logger::Level;
        let level = Self::attr(ev, "level").to_uppercase();
        let thread = Self::attr(ev, "thread");
        let logger = Self::attr(ev, "logger");
        let msg = Self::cdata(ev, "Message");
        let lvl = match level.as_str() {
            "FATAL" | "ERROR" => Level::Error,
            "WARN" => Level::Warn,
            "DEBUG" | "TRACE" => Level::Debug,
            _ => Level::Info,
        };
        let short_logger = logger.rsplit('.').next().unwrap_or(&logger);
        let mut out = vec![];
        let mut lines = msg.lines();
        let first = lines.next().unwrap_or("");
        let head = if matches!(lvl, Level::Warn | Level::Error) { format!("{level} ") } else { String::new() };
        out.push((lvl, format!("{head}[{thread}] {short_logger}: {first}")));
        for l in lines {
            out.push((lvl, format!("    {l}")));
        }
        let thr = Self::cdata(ev, "Throwable");
        for l in thr.lines().take(60) {
            out.push((lvl, format!("    {l}")));
        }
        out
    }
}

/// Does the process `pid` own a visible top-level window with a title? (Minecraft's GLFW window.) Windows only.
pub fn has_visible_window(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{HWND, LPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible};
        struct St {
            pid: u32,
            found: bool,
        }
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> i32 {
            let st = &mut *(lparam as *mut St);
            let mut p = 0u32;
            GetWindowThreadProcessId(hwnd, &mut p);
            if p == st.pid && IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
                st.found = true;
                return 0;
            }
            1
        }
        let mut st = St { pid, found: false };
        unsafe {
            EnumWindows(Some(cb), &mut st as *mut St as LPARAM);
        }
        st.found
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Asks the game to quit like a normal window close (WM_CLOSE to its visible windows), so Minecraft saves the world and
/// exits cleanly. Returns true if the game was asked to close (WM_CLOSE on Windows, SIGTERM elsewhere).
pub fn request_close(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{HWND, LPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};
        struct St {
            pid: u32,
            sent: bool,
        }
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> i32 {
            let st = &mut *(lparam as *mut St);
            let mut p = 0u32;
            GetWindowThreadProcessId(hwnd, &mut p);
            if p == st.pid && IsWindowVisible(hwnd) != 0 && PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 {
                st.sent = true;
            }
            1
        }
        let mut st = St { pid, sent: false };
        unsafe {
            EnumWindows(Some(cb), &mut st as *mut St as LPARAM);
        }
        st.sent
    }
    #[cfg(unix)]
    {
        // SIGTERM runs the JVM shutdown hooks; Minecraft's client hook saves the world and exits normally.
        unsafe { libc::kill(pid as i32, libc::SIGTERM) == 0 }
    }
}
