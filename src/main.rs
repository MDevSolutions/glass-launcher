#![cfg_attr(windows, windows_subsystem = "windows")]
//! Glass Launcher – window shell (tao + wry/WebView2). The UI is plain HTML/CSS/JS embedded in the executable.
use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use glass_launcher::app::{App, Hooks, WinCmd};
use glass_launcher::logger;
use glass_launcher::net::Endpoints;
use glass_launcher::paths::Paths;
use glass_launcher::{linfo, lwarn};
use rust_embed::RustEmbed;
use serde_json::{json, Value};
use tao::dpi::LogicalSize;
#[cfg(windows)]
use tao::dpi::PhysicalPosition;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, Window, WindowBuilder, WindowId};
use wry::http::{header::CONTENT_TYPE, Request, Response};
use wry::{PageLoadEvent, WebContext, WebView, WebViewBuilder};

#[derive(RustEmbed)]
#[folder = "ui/"]
struct Assets;

enum UserEvent {
    Eval(String),
    Native(String),
    NetEval(String),
    Win(WinCmd),
    Login(String, tokio::sync::oneshot::Sender<Result<String, String>>),
    CloseLogin,
}

const INIT_JS: &str = r#"
(() => {
  const CHANNELS = new Set(['state:get','config:set','discover:search','discover:versions','instance:create','meta:mcVersions','meta:loaders','mods:list','mods:add','mods:toggle','mods:remove','pack:install','task:cancel','instance:play','instance:stop','instance:delete','instance:folder','instance:update','instance:repair','auth:microsoft','auth:offline','auth:removeNick','auth:useMicrosoft','auth:logout','shell:openData','shell:external','storage:size','ui:log','net:diagnose','shell:openLogs','saves:list','sync:connect','sync:authStart','sync:authPoll','sync:disconnect','sync:status','sync:push','sync:pull','sync:deleteRemote','sync:makePrivate','sync:openBackups','snapshot:list','snapshot:create','snapshot:restore','snapshot:delete','update:checkPack','update:pack','update:checkMods','update:mods','transfer:scan','transfer:export','transfer:import','transfer:openFolder','crash:analyze','crash:openReport','ram:recommend','servers:list','servers:save','servers:remove','servers:ping','servers:importDat','selfupdate:check','selfupdate:install','selfupdate:restart','setup:state','setup:pick','setup:run','setup:launch','location:get','location:move','queue:cancel','instance:duplicate','dialog:pick','screens:list','screens:thumb','screens:open','screens:folder','mods:bulk','mods:info']);
  const EVENTS = new Set(['task','log','game','instances','toast','win:max','crash','queue','files:dropped','sync:hint','app:update']);
  const pending = new Map(); let seq = 0; const handlers = {};
  const post = (m) => window.ipc.postMessage(JSON.stringify(m));
  Object.defineProperty(window, '__resolve', { value: (id, res) => { const p = pending.get(id); if (p) { pending.delete(id); p(res); } } });
  Object.defineProperty(window, '__emit', { value: (ev, payload) => { (handlers[ev] || []).slice().forEach((cb) => { try { cb(payload); } catch (e) { console.error(e); } }); } });
  Object.defineProperty(window, 'api', { value: Object.freeze({
    invoke: (channel, arg) => { if (!CHANNELS.has(channel)) throw new Error('Channel not allowed: ' + channel); return new Promise((resolve) => { const id = ++seq; pending.set(id, resolve); post({ id, ch: channel, arg: arg === undefined ? null : arg }); }); },
    on: (event, cb) => { if (!EVENTS.has(event)) throw new Error('Event not allowed: ' + event); (handlers[event] = handlers[event] || []).push(cb); return () => { handlers[event] = (handlers[event] || []).filter((x) => x !== cb); }; },
    win: { minimize: () => post({ win: 'minimize' }), toggleMaximize: () => post({ win: 'toggle-max' }), close: () => post({ win: 'close' }) },
  }) });
  window.addEventListener('DOMContentLoaded', () => {
    document.addEventListener('mousedown', (e) => {
      if (e.button !== 0 || !e.target.closest || !e.target.closest('.titlebar') || e.target.closest('.win-controls')) return;
      post({ win: e.detail >= 2 ? 'toggle-max' : 'drag' });
    });
    window.addEventListener('error', (e) => post({ id: 0, ch: 'ui:log', arg: { level: 'error', msg: e.message + ' (' + (e.filename || '').split('/').pop() + ':' + e.lineno + ')' } }));
  });
})();
"#;

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

fn error_box(title: &str, msg: &str) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        MessageBoxW(std::ptr::null_mut(), w(msg).as_ptr(), w(title).as_ptr(), MB_OK | MB_ICONERROR);
    }
    #[cfg(not(windows))]
    {
        eprintln!("{title}: {msg}");
        let _ = rfd::MessageDialog::new().set_title(title).set_description(msg).set_level(rfd::MessageLevel::Error).show();
    }
}

fn crash_log(msg: &str) {
    let line = format!("[{}] {msg}\n", chrono::Local::now().to_rfc3339());
    let mut spots = vec![logger::file_path()];
    spots.push(std::env::temp_dir().join("glass-launcher-crash.log"));
    for f in spots {
        if f.as_os_str().is_empty() {
            continue;
        }
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(mut h) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
            use std::io::Write;
            if h.write_all(line.as_bytes()).is_ok() {
                return;
            }
        }
    }
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn load_icon() -> Option<Icon> {
    let data = Assets::get("assets/icon.png")?;
    let dec = png::Decoder::new(std::io::Cursor::new(data.data.as_ref()));
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()].chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        _ => return None,
    };
    Icon::from_rgba(rgba, info.width, info.height).ok()
}

#[cfg(windows)]
const WV_ARGS: &str = "--disable-web-security --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

fn with_args(b: WebViewBuilder) -> WebViewBuilder {
    #[cfg(windows)]
    {
        use wry::WebViewBuilderExtWindows;
        return b.with_additional_browser_args(WV_ARGS);
    }
    #[cfg(not(windows))]
    b
}

fn build_webview(window: &Window, builder: WebViewBuilder) -> wry::Result<WebView> {
    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "dragonfly", target_os = "netbsd", target_os = "openbsd"))]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window.default_vbox().expect("gtk vbox");
        builder.build_gtk(vbox)
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "dragonfly", target_os = "netbsd", target_os = "openbsd")))]
    {
        builder.build(window)
    }
}

/// The small installer / updater window (a downloaded exe that is not an installed copy). Returns when the window closes.
fn run_setup() {
    use glass_launcher::installer::{self, Env};
    let env = Env::system();
    let exe = glass_launcher::selfupdate::installed_exe().unwrap_or_default();
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = match WindowBuilder::new()
        .with_title("Glass Launcher Setup")
        .with_inner_size(LogicalSize::new(560.0, 560.0))
        .with_resizable(false)
        .with_decorations(false)
        .with_window_icon(load_icon())
        .build(&event_loop)
    {
        Ok(w) => w,
        Err(e) => {
            error_box("Glass Launcher Setup", &format!("Cannot open the window: {e}"));
            return;
        }
    };
    #[cfg(windows)]
    if let Some(m) = window.current_monitor() {
        let (ms, ws, mp) = (m.size(), window.outer_size(), m.position());
        window.set_outer_position(PhysicalPosition::new(mp.x + (ms.width as i32 - ws.width as i32) / 2, mp.y + (ms.height as i32 - ws.height as i32) / 2));
    }
    // the WebView2 profile goes to the temp folder – nothing may be created next to the downloaded exe
    let wv_dir = std::env::temp_dir().join("GlassLauncherSetup");
    let mut web_ctx = WebContext::new(Some(wv_dir.clone()));
    let start_url = if cfg!(windows) { "http://app.localhost/setup.html" } else { "app://localhost/setup.html" };
    let ipc_proxy = proxy.clone();
    let builder = with_args(WebViewBuilder::new_with_web_context(&mut web_ctx))
        .with_background_color((11, 13, 23, 255))
        .with_initialization_script(INIT_JS)
        .with_custom_protocol("app".into(), |_id, req: Request<Vec<u8>>| {
            let mut path = req.uri().path().trim_start_matches('/').to_string();
            if path.is_empty() {
                path = "setup.html".into();
            }
            match Assets::get(&path) {
                Some(f) => Response::builder().header(CONTENT_TYPE, mime(&path)).header("Cache-Control", "no-store").body(Cow::Owned(f.data.into_owned())).unwrap(),
                None => Response::builder().status(404).body(Cow::Borrowed(&b"not found"[..])).unwrap(),
            }
        })
        .with_navigation_handler(|url| url.starts_with("app://") || url.starts_with("http://app.localhost") || url.starts_with("about:"))
        .with_ipc_handler(move |req: Request<String>| {
            let Ok(m) = serde_json::from_str::<Value>(req.body()) else { return };
            if let Some(w) = m["win"].as_str() {
                let _ = ipc_proxy.send_event(UserEvent::Native(w.to_string()));
                return;
            }
            let id = m["id"].as_u64().unwrap_or(0);
            let ch = m["ch"].as_str().unwrap_or("").to_string();
            let arg = m["arg"].clone();
            let (proxy, env, exe) = (ipc_proxy.clone(), env.clone(), exe.clone());
            std::thread::spawn(move || {
                let res: Result<Value, String> = match ch.as_str() {
                    "setup:state" => Ok(json!(installer::setup_state(&env))),
                    "setup:pick" => Ok(json!(glass_launcher::dialog::pick("folder", "Choose the install folder"))),
                    "setup:run" => {
                        let dir = std::path::PathBuf::from(arg["dir"].as_str().unwrap_or(""));
                        installer::perform(&env, &exe, &dir, arg["shortcut"].as_bool().unwrap_or(true)).map(|o| json!(o)).map_err(|e| e.to_string())
                    }
                    "setup:launch" => {
                        let target = std::path::PathBuf::from(arg["exe"].as_str().unwrap_or(""));
                        let mut cmd = std::process::Command::new(&target);
                        if let Some(d) = target.parent() {
                            cmd.current_dir(d);
                        }
                        match cmd.spawn() {
                            Ok(_) => {
                                let _ = proxy.send_event(UserEvent::Native("close".into()));
                                Ok(json!(true))
                            }
                            Err(e) => Err(format!("Could not start {}: {e}", target.display())),
                        }
                    }
                    _ => Err(format!("Unknown channel: {ch}")),
                };
                let payload = match res {
                    Ok(d) => json!({"ok": true, "data": d}),
                    Err(e) => json!({"ok": false, "error": e}),
                };
                if id != 0 {
                    let _ = proxy.send_event(UserEvent::Eval(format!("window.__resolve({id},{payload})")));
                }
            });
        })
        .with_url(start_url);
    let webview = match build_webview(&window, builder) {
        Ok(w) => w,
        Err(e) => {
            error_box("Glass Launcher Setup", &format!("Could not start the interface (WebView2).\n\nInstall the \"Microsoft Edge WebView2 Runtime\" (it ships with Windows 11 and recent Windows 10; download: https://developer.microsoft.com/microsoft-edge/webview2/).\n\n{e}"));
            return;
        }
    };
    event_loop.run(move |event, _t, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Eval(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::Native(cmd)) => match cmd.as_str() {
                "close" => *flow = ControlFlow::Exit,
                "drag" => {
                    let _ = window.drag_window();
                }
                _ => {}
            },
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

/// The legacy web interface (WebView) is only used on request (`--web` or GLASS_UI=web).
fn use_web_ui() -> bool {
    std::env::args().any(|a| a == "--web") || std::env::var("GLASS_UI").as_deref() == Ok("web")
}

fn main() {
    // a downloaded exe that is not an installed copy → installer / updater / repair window
    if let Ok(exe) = glass_launcher::selfupdate::installed_exe() {
        // the installer / updater window is a Windows feature; on Linux and macOS the binary simply runs where it is
        let preview = std::env::var("GLASS_SETUP_PREVIEW").is_ok();
        if (cfg!(windows) && glass_launcher::installer::is_setup_mode(&exe)) || preview {
            if use_web_ui() {
                run_setup();
            } else if let Err(e) = glass_launcher::native::setup::run_setup(exe) {
                error_box("Glass Launcher Setup", &format!("Cannot open the window: {e}"));
            }
            return;
        }
    }
    // after an update the previous process is still shutting down for a moment (shared WebView2 profile)
    // (the single-instance lock below is waited for, so only a short grace period for WebView2 to let go of the profile)
    let handoff = std::env::args().any(|a| a == "--updated" || a == "--moved-from");
    if handoff {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        glass_launcher::selfupdate::cleanup_old(&d);
    }
    if let Ok(exe) = glass_launcher::selfupdate::installed_exe() {
        glass_launcher::installer::refresh_install_info(&glass_launcher::installer::Env::system(), &exe);
    }
    let paths = Arc::new(Paths::detect());
    if let Err(e) = paths.ensure() {
        crash_log(&format!("No access to the data folder: {e}"));
        error_box("Glass Launcher", &format!("Cannot write to the folder:\n{}\n\nPlace the launcher somewhere you have write access (e.g. Desktop or Documents) and do not run it from inside a ZIP archive preview.\n\n{e}", paths.data.display()));
        return;
    }
    logger::init(&paths.logs.join("launcher.log"));
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("panic: {info}");
        crash_log(&msg);
        error_box("Glass Launcher – error", &msg);
    }));

    // only one launcher instance at a time
    let lock_file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(paths.data.join(".lock")).ok();
    if let Some(f) = &lock_file {
        let mut locked = f.try_lock().is_ok();
        if !locked && handoff {
            for _ in 0..200 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                if f.try_lock().is_ok() {
                    locked = true;
                    break;
                }
            }
        }
        if !locked {
            error_box("Glass Launcher", "The launcher is already running.");
            return;
        }
    }

    // after "move the launcher": the old folder is removed once the previous process has exited
    {
        let args: Vec<String> = std::env::args().collect();
        if let (Some(i), true) = (args.iter().position(|a| a == "--moved-from"), args.iter().any(|a| a == "--delete-old")) {
            if let Some(old) = args.get(i + 1).map(std::path::PathBuf::from) {
                let new = paths.root.clone();
                std::thread::spawn(move || {
                    for attempt in 1..=30 {
                        match glass_launcher::installer::remove_old_folder(&old, &new) {
                            Ok(()) => {
                                linfo!("✓ Old launcher folder removed: {}", old.display());
                                return;
                            }
                            Err(e) if attempt == 30 => lwarn!("{e}"),
                            Err(_) => std::thread::sleep(std::time::Duration::from_millis(1000)),
                        }
                    }
                });
            }
        }
    }

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio");
    // the native (egui) interface is the default; `--web` / GLASS_UI=web starts the legacy web interface
    if !use_web_ui() {
        if let Err(e) = glass_launcher::native::run(paths.clone(), rt) {
            crash_log(&format!("native interface: {e}"));
            error_box("Glass Launcher", &e);
        }
        return;
    }
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy: EventLoopProxy<UserEvent> = event_loop.create_proxy();

    // log → console in the UI
    {
        let p = proxy.clone();
        logger::set_sink(Arc::new(move |line: &str| {
            let _ = p.send_event(UserEvent::Eval(format!("window.__emit('log',{})", js_str(line))));
        }));
    }

    let hooks = Hooks {
        emit: {
            let p = proxy.clone();
            Arc::new(move |ev: &str, payload: Value| {
                let _ = p.send_event(UserEvent::Eval(format!("window.__emit({},{})", js_str(ev), payload)));
            })
        },
        window: {
            let p = proxy.clone();
            Arc::new(move |c| {
                let _ = p.send_event(UserEvent::Win(c));
            })
        },
        login: {
            let p = proxy.clone();
            Arc::new(move |url: String| {
                let (tx, rx) = tokio::sync::oneshot::channel();
                let _ = p.send_event(UserEvent::Login(url, tx));
                rx
            })
        },
    };
    let app = match App::new(paths.clone(), Endpoints::default(), hooks) {
        Ok(a) => a,
        Err(e) => {
            crash_log(&format!("Failed to initialize the application: {e}"));
            error_box("Glass Launcher", &format!("Failed to initialize networking:\n{e}"));
            return;
        }
    };
    logger::set_ui_debug(app.store.load_config().verbose_log);
    {
        let a = app.clone();
        rt.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(6)).await;
            a.update_hint().await;
            a.sync_reminder(false).await;
        });
    }

    linfo!("=== Glass Launcher {} start ===", env!("CARGO_PKG_VERSION"));
    linfo!("System: {} {}, RAM {} MB", std::env::consts::OS, std::env::consts::ARCH, glass_launcher::app::total_ram_mb());
    linfo!("Launcher folder: {}", paths.root.display());
    linfo!("Data folder: {}", paths.data.display());
    linfo!("Log file: {}", logger::file_path().display());
    linfo!("CurseForge key: {}", if app.store.load_config().curseforge_api_key.is_empty() { "missing" } else { "set" });

    let window = WindowBuilder::new()
        .with_title("Glass Launcher")
        .with_inner_size(LogicalSize::new(1200.0, 780.0))
        .with_min_inner_size(LogicalSize::new(1000.0, 660.0))
        .with_decorations(false)
        .with_window_icon(load_icon())
        .build(&event_loop)
        .expect("window");
    #[cfg(windows)]
    if let Some(m) = window.current_monitor() {
        let (ms, ws) = (m.size(), window.outer_size());
        let mp = m.position();
        window.set_outer_position(PhysicalPosition::new(mp.x + (ms.width as i32 - ws.width as i32) / 2, mp.y + (ms.height as i32 - ws.height as i32) / 2));
    }

    let mut web_ctx = WebContext::new(Some(paths.webview.clone()));
    let start_url = if cfg!(windows) { "http://app.localhost/index.html" } else { "app://localhost/index.html" };
    let eval_after = std::env::var("GLASS_EVAL").ok();

    let ipc_app = app.clone();
    let ipc_proxy = proxy.clone();
    let handle = rt.handle().clone();
    let builder = with_args(WebViewBuilder::new_with_web_context(&mut web_ctx))
        .with_background_color((11, 13, 23, 255))
        .with_devtools(true)
        .with_initialization_script(INIT_JS)
        .with_custom_protocol("app".into(), |_id, req: Request<Vec<u8>>| {
            let mut path = req.uri().path().trim_start_matches('/').to_string();
            if path.is_empty() {
                path = "index.html".into();
            }
            match Assets::get(&path) {
                Some(f) => Response::builder().header(CONTENT_TYPE, mime(&path)).header("Cache-Control", "no-store").body(Cow::Owned(f.data.into_owned())).unwrap(),
                None => Response::builder().status(404).body(Cow::Borrowed(&b"not found"[..])).unwrap(),
            }
        })
        .with_navigation_handler(|url| {
            if url.starts_with("app://") || url.starts_with("http://app.localhost") || url.starts_with("about:") || url.starts_with("data:") {
                return true;
            }
            if url.to_lowercase().starts_with("https://") {
                glass_launcher::app::open_external(&url);
            }
            false
        })
        .with_new_window_req_handler(|url, _| {
            if url.to_lowercase().starts_with("https://") {
                glass_launcher::app::open_external(&url);
            }
            wry::NewWindowResponse::Deny
        })
        .with_ipc_handler(move |req: Request<String>| {
            let Ok(m) = serde_json::from_str::<Value>(req.body()) else { return };
            if let Some(w) = m["win"].as_str() {
                let _ = ipc_proxy.send_event(UserEvent::Native(w.to_string()));
                return;
            }
            let id = m["id"].as_u64().unwrap_or(0);
            let ch = m["ch"].as_str().unwrap_or("").to_string();
            let arg = m["arg"].clone();
            let (app, proxy) = (ipc_app.clone(), ipc_proxy.clone());
            handle.spawn(async move {
                let res = app.handle(&ch, arg).await;
                if id != 0 {
                    let _ = proxy.send_event(UserEvent::Eval(format!("window.__resolve({id},{res})")));
                }
            });
        })
        .with_drag_drop_handler({
            let p = proxy.clone();
            move |ev| {
                // a file/folder dropped on the window → the UI offers to import it
                if let wry::DragDropEvent::Drop { paths, .. } = ev {
                    let v: Vec<String> = paths.iter().map(|x| x.to_string_lossy().to_string()).collect();
                    let _ = p.send_event(UserEvent::Eval(format!("window.__emit('files:dropped',{})", json!(v))));
                    return true;
                }
                false
            }
        })
        .with_on_page_load_handler({
            let p = proxy.clone();
            move |ev, _url| {
                if let (PageLoadEvent::Finished, Some(js)) = (ev, &eval_after) {
                    let _ = p.send_event(UserEvent::Eval(js.clone()));
                }
            }
        })
        .with_url(start_url);
    let webview = match build_webview(&window, builder) {
        Ok(w) => w,
        Err(e) => {
            crash_log(&format!("Failed to create the WebView2 view: {e}"));
            #[cfg(not(windows))]
            error_box("Glass Launcher", &format!("Could not start the interface.\n\nOn Linux install WebKitGTK 4.1 (Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-0; Fedora: sudo dnf install webkit2gtk4.1) and start the launcher again.\n\n{e}"));
            #[cfg(windows)]
            error_box("Glass Launcher", &format!("Could not start the interface (WebView2).\n\nInstall the \"Microsoft Edge WebView2 Runtime\" (it ships with Windows 11 and recent Windows 10; download: https://developer.microsoft.com/microsoft-edge/webview2/ ) and start the launcher again.\n\n{e}"));
            return;
        }
    };

    // hidden network window: launcher requests are performed by the Chromium (WebView2) network stack
    let net_mode = app.store.load_config().extra.get("networkMode").and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    let use_browser = (cfg!(windows) || std::env::var("GLASS_NET").as_deref() == Ok("browser")) && net_mode != "native";
    let mut net_view: Option<(Window, WebView)> = None;
    if use_browser {
        let bridge = glass_launcher::browser::Bridge::new({
            let p = proxy.clone();
            Arc::new(move |js: String| {
                let _ = p.send_event(UserEvent::NetEval(js));
            })
        });
        let (app2, bridge2) = (app.clone(), bridge.clone());
        let net_html = Assets::get("net.html").map(|f| String::from_utf8_lossy(&f.data).to_string()).unwrap_or_default();
        let nw = WindowBuilder::new().with_title("Glass Launcher – network").with_visible(false).with_inner_size(LogicalSize::new(200.0, 120.0)).build(&event_loop);
        match nw {
            Ok(nw) => {
                let nb = with_args(WebViewBuilder::new_with_web_context(&mut web_ctx))
                    .with_ipc_handler(move |req: Request<String>| {
                        let body = req.body();
                        if body.contains("\"t\":\"ready\"") {
                            linfo!("Network: Chromium (WebView2) bridge ready – downloads go through the browser network stack.");
                            app2.http.set_bridge(Some(bridge2.clone()));
                        } else {
                            bridge2.on_message(body);
                        }
                    })
                    .with_html(net_html);
                match build_webview(&nw, nb) {
                    Ok(v) => net_view = Some((nw, v)),
                    Err(e) => lwarn!("Could not start the Chromium bridge ({e}) – using the regular network."),
                }
            }
            Err(e) => lwarn!("Could not create the network window ({e}) – using the regular network."),
        }
    } else {
        linfo!("Network: regular connections (native mode).");
    }

    // Microsoft sign-in window (created on demand)
    struct LoginWin {
        window: Window,
        _webview: WebView,
        _ctx: WebContext,
        tx: Arc<Mutex<Option<tokio::sync::oneshot::Sender<Result<String, String>>>>>,
    }
    let mut login: Option<LoginWin> = None;
    let mut last_max = false;
    let _guard = rt.enter();
    let main_id: WindowId = window.id();

    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Eval(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::NetEval(js)) => {
                if let Some((_, v)) = &net_view {
                    let _ = v.evaluate_script(&js);
                }
            }
            Event::UserEvent(UserEvent::Native(cmd)) => match cmd.as_str() {
                "minimize" => window.set_minimized(true),
                "toggle-max" => window.set_maximized(!window.is_maximized()),
                "close" => {
                    app.shutdown();
                    *flow = ControlFlow::Exit;
                }
                "drag" => {
                    let _ = window.drag_window();
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::Win(c)) => match c {
                WinCmd::Minimize => window.set_minimized(true),
                WinCmd::Restore => {
                    if window.is_minimized() {
                        window.set_minimized(false);
                    }
                    window.set_focus();
                }
            },
            Event::UserEvent(UserEvent::Login(url, tx)) => {
                if login.is_some() {
                    let _ = tx.send(Err("The sign-in window is already open.".into()));
                    return;
                }
                let lw = WindowBuilder::new().with_title("Microsoft sign-in").with_inner_size(LogicalSize::new(500.0, 680.0)).with_resizable(false).with_window_icon(load_icon()).build(target);
                let Ok(lw) = lw else {
                    let _ = tx.send(Err("Cannot open the sign-in window.".into()));
                    return;
                };
                let shared = Arc::new(Mutex::new(Some(tx)));
                let (s2, p2) = (shared.clone(), proxy.clone());
                let mut lctx = WebContext::new(Some(paths.webview.join("login")));
                let b = WebViewBuilder::new_with_web_context(&mut lctx)
                    .with_incognito(true)
                    .with_navigation_handler(move |u| {
                        if u.starts_with(glass_launcher::auth::REDIRECT) {
                            let res = url::Url::parse(&u).ok().map(|p| {
                                let q: std::collections::HashMap<_, _> = p.query_pairs().into_owned().collect();
                                match q.get("code") {
                                    Some(c) => Ok(c.clone()),
                                    None => Err(q.get("error_description").or(q.get("error")).cloned().unwrap_or_else(|| "The sign-in returned no code.".into())),
                                }
                            });
                            if let Some(tx) = s2.lock().unwrap().take() {
                                let _ = tx.send(res.unwrap_or_else(|| Err("Invalid sign-in response.".into())));
                            }
                            let _ = p2.send_event(UserEvent::CloseLogin);
                            return false;
                        }
                        true
                    })
                    .with_url(&url);
                match build_webview(&lw, b) {
                    Ok(wv) => login = Some(LoginWin { window: lw, _webview: wv, _ctx: lctx, tx: shared }),
                    Err(e) => {
                        if let Some(tx) = shared.lock().unwrap().take() {
                            let _ = tx.send(Err(format!("Cannot start the sign-in window: {e}")));
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::CloseLogin) => {
                login = None;
                window.set_focus();
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
                if window_id == main_id {
                    app.shutdown();
                    logger::log(logger::Level::Info, "Closing the launcher.");
                    *flow = ControlFlow::Exit;
                } else if let Some(l) = login.take() {
                    if let Some(tx) = l.tx.lock().unwrap().take() {
                        let _ = tx.send(Err("The sign-in window was closed.".into()));
                    }
                    drop(l.window);
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Resized(_), .. } if window_id == main_id => {
                let m = window.is_maximized();
                if m != last_max {
                    last_max = m;
                    let _ = webview.evaluate_script(&format!("window.__emit('win:max',{})", json!(m)));
                }
            }
            _ => {}
        }
    });
}

#[allow(dead_code)]
fn _unused() {
    lwarn!("");
}
