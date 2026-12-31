//! Native (egui) user interface. The Standard edition contains no web engine at all; the Pocket edition adds a hidden
//! Chromium view as its network adapter. Everything here talks to the backend through the `App::handle` channels.
pub mod icons_data;
pub mod i18n;
#[cfg(feature = "pocket")]
pub mod netbridge;
pub mod setup;
pub mod theme;
pub mod views;
pub mod widgets;
#[cfg(windows)]
pub mod win;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{pos2, vec2, Color32, Rect, Sense, Ui, ViewportCommand};
use serde_json::{json, Value};

use crate::app::{App, Hooks, WinCmd};
use crate::ctx::{Ctx, Progress};
use crate::net::Endpoints;
use crate::paths::Paths;
use theme::*;
use widgets::*;

// ------------------------------------------------------------------ messages from the backend
pub enum Msg {
    Reply(String, Value),
    Event(String, Value),
    /// A decoded, scaled-down picture (`true` = pixel art, drawn without smoothing).
    Image(String, bool, Option<egui::ColorImage>),
    /// A `glass://` link, or another start of the launcher.
    Link(crate::link::Target),
}

/// Handle to the backend: runs `App::handle` on the tokio runtime and wakes the UI when something comes back.
#[derive(Clone)]
pub struct Core {
    pub app: Arc<App>,
    rt: tokio::runtime::Handle,
    tx: Sender<Msg>,
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl Core {
    fn wake(&self) {
        if let Some(c) = self.ctx.lock().unwrap().as_ref() {
            c.request_repaint();
        }
    }
    /// Asks for another frame in `ms` milliseconds (the interface does not repaint on its own).
    pub fn wake_after(&self, ms: u64) {
        if let Some(c) = self.ctx.lock().unwrap().as_ref() {
            c.request_repaint_after(Duration::from_millis(ms));
        }
    }
    /// Calls a backend channel; the answer arrives as `Msg::Reply(key, {ok,data|error})`.
    pub fn call(&self, key: &str, channel: &str, arg: Value) {
        let (app, tx, key, channel) = (self.app.clone(), self.tx.clone(), key.to_string(), channel.to_string());
        let me = self.clone();
        // GLASS_MOCK=<file.json> ({"channel": data}) answers calls from a file – used to compare screens with the web UI.
        let mock = std::env::var("GLASS_MOCK").ok().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|m| m.get(&channel).cloned());
        self.rt.spawn(async move {
            let v = match mock {
                Some(d) => serde_json::json!({"ok": true, "data": d}),
                None => app.handle(&channel, arg).await,
            };
            let _ = tx.send(Msg::Reply(key, v));
            me.wake();
        });
    }
    pub fn fetch_image(&self, url: &str, pixelated: bool) {
        let (app, tx, url) = (self.app.clone(), self.tx.clone(), url.to_string());
        let me = self.clone();
        self.rt.spawn(async move {
            let dir = app.paths.cache.join("img");
            let _ = tokio::fs::create_dir_all(&dir).await;
            let name = {
                use sha1::{Digest, Sha1};
                let mut h = Sha1::new();
                h.update(url.as_bytes());
                h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>()
            };
            let file = dir.join(name);
            if !file.exists() {
                let ctx = Ctx::new(app.paths.clone(), app.http.clone(), app.ep.clone(), Progress::noop(), tokio_util::sync::CancellationToken::new());
                if app.http.download(&ctx, &url, &file, &crate::net::DlOpts { retries: 1, ..Default::default() }).await.is_err() {
                    let _ = tx.send(Msg::Image(url, pixelated, None));
                    me.wake();
                    return;
                }
            }
            let img = tokio::task::spawn_blocking(move || {
                let img = decode_image(&std::fs::read(&file).ok()?);
                if img.is_none() {
                    let _ = std::fs::remove_file(&file); // damaged download: try again next time
                }
                img
            });
            let _ = tx.send(Msg::Image(url, pixelated, img.await.ok().flatten()));
            me.wake();
        });
    }
}

/// Largest side of a logo kept in memory (the biggest place on screen is about 150 points).
const LOGO_PX: u32 = 256;

/// PNG / JPEG / WebP / GIF → pixels, scaled down to what the interface can show. Runs on a worker thread.
fn decode_image(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let img = if img.width().max(img.height()) > LOGO_PX { img.thumbnail(LOGO_PX, LOGO_PX) } else { img };
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

// ------------------------------------------------------------------ state shared by all views
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum View {
    Library,
    Discover,
    Saves,
    Servers,
    Console,
    Settings,
    Instance(String),
    Game,
}

/// What the button on a notification does.
#[derive(Clone)]
pub enum ToastAct {
    Go(View),
    /// reply key, channel, argument
    Call(String, String, Value),
    /// Opens the window with files to download by hand (instance id).
    Missing(String),
    /// Opens the update window of a modpack (instance id).
    Pack(String),
}

pub struct Toast {
    pub text: String,
    pub kind: String,
    pub born: Instant,
    pub id: u64,
    pub act: Option<(String, ToastAct)>,
    /// Stays until the player looks at the launcher; the time to disappear is counted from then.
    pub hold: bool,
}

pub struct Shared {
    pub core: Core,
    pub config: Value,
    pub instances: Vec<Value>,
    pub running: Option<String>,
    pub launching: Option<String>,
    pub task: Option<Value>,
    pub queue: Vec<Value>,
    pub logs: VecDeque<String>,
    pub version: String,
    pub total_ram: u64,
    pub toasts: Vec<Toast>,
    pub replies: VecDeque<(String, Value)>,
    pub images: HashMap<String, Option<egui::TextureHandle>>,
    pub img_requested: HashSet<String>,
    pub goto: Option<View>,
    pub t0: Instant,
    pub loaded: bool,
}

impl Shared {
    pub fn toast(&mut self, text: impl Into<String>, kind: &str) {
        let act = (kind == "error").then(|| ("Details".to_string(), ToastAct::Go(View::Console)));
        self.toast_act(text, kind, act);
    }
    /// A notification with a button (label, action).
    pub fn toast_act(&mut self, text: impl Into<String>, kind: &str, act: Option<(String, ToastAct)>) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.toasts.push(Toast { text: i18n::tr(&text.into()).into_owned(), kind: kind.into(), born: Instant::now(), id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), act, hold: false });
        while self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }
    pub fn call(&self, key: &str, channel: &str, arg: Value) {
        self.core.call(key, channel, arg);
    }
    pub fn lang_pl(&self) -> bool {
        self.config.get("lang").and_then(|v| v.as_str()) == Some("pl")
    }
    /// Draws a remote image (nearest-neighbour for skins) or returns false while it loads.
    pub fn image(&mut self, ui: &Ui, url: &str, rect: Rect, radius: f32, pixelated: bool) -> bool {
        if url.is_empty() {
            return false;
        }
        match self.images.get(url) {
            Some(Some(tex)) => {
                // pictures that are not square are cropped to the middle, like `object-fit: cover`
                let (tw, th) = (tex.size()[0] as f32, tex.size()[1] as f32);
                let k = (tw / rect.width()).min(th / rect.height());
                let (u, v) = (rect.width() * k / tw, rect.height() * k / th);
                let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), egui::vec2(u, v));
                egui::Image::new((tex.id(), rect.size())).uv(uv).corner_radius(radius as u8).paint_at(ui, rect);
                true
            }
            Some(None) => false,
            None => {
                if self.img_requested.insert(url.to_string()) {
                    self.core.fetch_image(url, pixelated);
                }
                false
            }
        }
    }
}

pub struct GlassApp {
    pub sh: Shared,
    rx: Receiver<Msg>,
    pub view: View,
    views: views::ViewState,
    link: Option<crate::link::Target>,
    #[cfg(feature = "pocket")]
    net: Option<netbridge::Net>,
}

pub fn hsl(h: f32, s: f32, l: f32, a: f32) -> Color32 {
    let (s, l) = (s / 100.0, l / 100.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h % 360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    rgba(((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8, a)
}

impl GlassApp {
    fn new(cc: &eframe::CreationContext<'_>, core: Core, rx: Receiver<Msg>, link: Option<crate::link::Target>) -> Self {
        #[cfg(windows)]
        win::attach(cc, 144, true);
        #[cfg(feature = "pocket")]
        let net = netbridge::start(cc, &core.app, &core.ctx);
        install_fonts(&cc.egui_ctx);
        install_style(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        *core.ctx.lock().unwrap() = Some(cc.egui_ctx.clone());
        core.call("state", "state:get", Value::Null);
        let sh = Shared {
            core,
            config: json!({}),
            instances: vec![],
            running: None,
            launching: None,
            task: None,
            queue: vec![],
            logs: VecDeque::new(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            total_ram: 8192,
            toasts: vec![],
            replies: VecDeque::new(),
            images: HashMap::new(),
            img_requested: HashSet::new(),
            goto: None,
            t0: Instant::now(),
            loaded: false,
        };
        let start = match std::env::var("GLASS_VIEW").as_deref() {
            Ok("console") => View::Console,
            Ok("settings") => View::Settings,
            Ok("servers") => View::Servers,
            Ok("saves") => View::Saves,
            Ok(v) if v.starts_with("instance:") => View::Instance(v[9..].to_string()),
            Ok("discover") => View::Discover,
            Ok("game") => View::Game,
            _ => View::Library,
        };
        GlassApp {
            sh,
            rx,
            view: start,
            views: views::ViewState::default(),
            link,
            #[cfg(feature = "pocket")]
            net,
        }
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Reply(key, v) => {
                    theme::cover_glyphs(ctx, &v);
                    if key == "state" {
                        // GLASS_DEMO_STATE=<file.json> replaces the loaded state (used for screenshots and layout checks)
                        let v = match std::env::var("GLASS_DEMO_STATE").ok().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                            Some(d) => json!({"ok": true, "data": d}),
                            None => v,
                        };
                        if v["ok"].as_bool() == Some(true) {
                            let d = &v["data"];
                            self.sh.config = d["config"].clone();
                            self.sh.instances = d["instances"].as_array().cloned().unwrap_or_default();
                            self.sh.total_ram = d["totalRam"].as_u64().unwrap_or(8192);
                            self.sh.task = d["task"].is_object().then(|| d["task"].clone());
                            self.sh.running = d["running"].as_str().map(String::from);
                            self.sh.logs = d["logs"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                            self.sh.version = d["version"].as_str().unwrap_or(env!("CARGO_PKG_VERSION")).to_string();
                            self.sh.loaded = true;
                        } else {
                            self.sh.toast(format!("Could not load the launcher state: {}", v["error"].as_str().unwrap_or("?")), "error");
                        }
                    } else if key == "config" {
                        if v["ok"].as_bool() == Some(true) {
                            self.sh.config = v["data"].clone();
                        }
                    } else {
                        self.sh.replies.push_back((key, v));
                    }
                }
                Msg::Event(name, p) => match name.as_str() {
                    "task" => self.sh.task = p.is_object().then_some(p),
                    "log" => {
                        if let Some(l) = p.as_str() {
                            self.sh.logs.push_back(l.to_string());
                            while self.sh.logs.len() > 4000 {
                                self.sh.logs.pop_front();
                            }
                        }
                    }
                    "game" => {
                        if p["ready"].as_bool() == Some(true) {
                            self.views.game_ready = true;
                        } else {
                            let was = self.sh.running.clone();
                            self.sh.running = p["id"].as_str().map(String::from);
                            self.sh.launching = None;
                            self.views.world_changed();
                            if self.sh.running.is_some() {
                                self.view = View::Game;
                            } else if was.is_some() && self.view == View::Game {
                                self.view = View::Library;
                            }
                        }
                    }
                    "instances" => self.sh.instances = p.as_array().cloned().unwrap_or_default(),
                    "queue" => self.sh.queue = p.as_array().cloned().unwrap_or_default(),
                    "toast" => {
                        let text = p["text"].as_str().unwrap_or("").to_string();
                        let kind = p["kind"].as_str().unwrap_or("info").to_string();
                        let act = if let Some(id) = p["missing"].as_str() {
                            Some(("Files".to_string(), ToastAct::Missing(id.into())))
                        } else if kind == "error" || p["view"].as_str() == Some("console") {
                            Some(("Details".to_string(), ToastAct::Go(View::Console)))
                        } else {
                            None
                        };
                        self.sh.toast_act(text, &kind, act);
                    }
                    "crash" | "app:update" => views::extra_on_event(self, &name, p),
                    "sync:hint" => {
                        let text = p["text"].as_str().unwrap_or("").to_string();
                        self.sh.toast_act(text, "info", Some(("Saves".into(), ToastAct::Go(View::Saves))));
                    }
                    "pack:state" | "pack:new" => views::pack_event(self, &name, &p),
                    other => self.views.on_event(other, p),
                },
                Msg::Image(url, pixelated, img) => {
                    if self.sh.images.len() >= 400 {
                        // long browsing: forget old pictures, visible ones come back from the disk cache
                        self.sh.images.clear();
                        self.sh.img_requested.clear();
                        self.sh.img_requested.insert(url.clone());
                    }
                    let opt = if pixelated { egui::TextureOptions::NEAREST } else { egui::TextureOptions::LINEAR };
                    let tex = img.map(|i| ctx.load_texture(url.as_str(), i, opt));
                    self.sh.images.insert(url, tex);
                }
                Msg::Link(t) => self.link = Some(t),
            }
        }
        if self.sh.loaded {
            if let Some(t) = self.link.take() {
                self.open_link(t);
            }
        }
        i18n::set_polish(self.sh.lang_pl());
        if let Some(v) = self.sh.goto.take() {
            self.view = v;
        }
    }

    /// `glass://` links only ever switch the visible screen.
    fn open_link(&mut self, t: crate::link::Target) {
        use crate::link::Target as T;
        self.view = match t {
            T::Focus => return,
            T::Library => View::Library,
            T::Discover => View::Discover,
            T::Saves | T::Github => View::Saves,
            T::Servers => View::Servers,
            T::Settings => View::Settings,
            T::Console => View::Console,
            T::Pack { user, slug } => {
                views::open_pack_link(self, &user, &slug);
                View::Library
            }
            T::Play { id, join, world } => {
                if self.sh.running.is_some() {
                    self.sh.toast("The game is already running.", "warn");
                    View::Game
                } else if self.sh.instances.iter().any(|i| i["id"].as_str() == Some(&id)) {
                    self.sh.launching = Some(id.clone());
                    self.views.game_ready = false;
                    self.views.last_play = json!({"id": id, "join": join, "world": world});
                    self.sh.call("play", "instance:play", self.views.last_play.clone());
                    View::Game
                } else {
                    self.sh.toast("This shortcut points to an instance that does not exist here.", "warn");
                    View::Library
                }
            }
            T::Instance(id) if self.sh.instances.iter().any(|i| i["id"].as_str() == Some(&id)) => View::Instance(id),
            T::Instance(_) => {
                self.sh.toast("This link points to an instance that does not exist here.", "warn");
                View::Library
            }
        };
    }

    // ---------------------------------------------------------------- window chrome
    fn titlebar(&mut self, ui: &mut Ui, rect: Rect) {
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        // on Windows the system itself moves the window (see `win`)
        #[cfg(not(windows))]
        {
            let drag = ui.interact(Rect::from_min_max(rect.min, pos2(rect.right() - 144.0, rect.bottom())), ui.id().with("tb-drag"), Sense::click_and_drag());
            // Start the OS window drag right on press (waiting for drag_started loses the button on some systems).
            if drag.is_pointer_button_down_on() && ui.ctx().input(|i| i.pointer.primary_pressed()) {
                let now = ui.ctx().input(|i| i.time);
                let last: f64 = ui.ctx().data(|d| d.get_temp(egui::Id::new("tb_last_press"))).unwrap_or(-10.0);
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("tb_last_press"), now));
                if now - last < 0.4 {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                } else {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
        }
        // brand
        let logo = Rect::from_min_size(pos2(rect.left() + 20.0, rect.center().y - 11.0), vec2(22.0, 22.0));
        paint_icon(ui, logo, "cube", Color32::from_rgb(0x9a, 0xd8, 0xf0));
        ui.painter().text(pos2(logo.right() + 10.0, rect.center().y), egui::Align2::LEFT_CENTER, "Glass Launcher", heading(16.0), TEXT);
        // window controls
        for (i, (name, kind)) in [("min", 0), ("max", 1), ("close", 2)].into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(rect.right() - 144.0 + 48.0 * i as f32, rect.top()), vec2(48.0, rect.height()));
            let resp = ui.interact(r, ui.id().with(name), Sense::click());
            let hov = resp.hovered();
            if hov {
                ui.painter().rect_filled(r, 0.0, if kind == 2 { Color32::from_rgb(0xe5, 0x38, 0x4f) } else { white(0.08) });
            }
            let col = if hov { Color32::WHITE } else { MUTED };
            let c = r.center();
            let st = egui::Stroke::new(1.4, col);
            match kind {
                0 => {
                    ui.painter().line_segment([pos2(c.x - 4.0, c.y), pos2(c.x + 4.0, c.y)], st);
                }
                1 if maximized => {
                    // "restore": two overlapping windows
                    ui.painter().rect_stroke(Rect::from_center_size(c + vec2(-1.2, 1.2), vec2(6.6, 6.6)), 1u8, st, egui::StrokeKind::Middle);
                    ui.painter().line(vec![c + vec2(-2.0, -4.4), c + vec2(4.4, -4.4), c + vec2(4.4, 2.0)], st);
                }
                1 => {
                    ui.painter().rect_stroke(Rect::from_center_size(c, vec2(7.6, 7.6)), 1u8, st, egui::StrokeKind::Middle);
                }
                _ => {
                    ui.painter().line_segment([pos2(c.x - 3.5, c.y - 3.5), pos2(c.x + 3.5, c.y + 3.5)], st);
                    ui.painter().line_segment([pos2(c.x + 3.5, c.y - 3.5), pos2(c.x - 3.5, c.y + 3.5)], st);
                }
            }
            if resp.clicked() {
                match kind {
                    0 => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                    1 => ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                    _ => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                }
            }
        }
    }

    /// Invisible grips along the window edges so the frameless window can be resized (Windows does it by itself, see `win`).
    #[cfg(not(windows))]
    fn resize_grips(&mut self, ui: &mut Ui, full: Rect) {
        use egui::viewport::ResizeDirection as D;
        if ui.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let g = 5.0;
        let c = 12.0;
        let zones = [
            (Rect::from_min_max(full.left_top() + vec2(c, 0.0), pos2(full.right() - c, full.top() + g)), D::North, egui::CursorIcon::ResizeVertical),
            (Rect::from_min_max(pos2(full.left() + c, full.bottom() - g), full.right_bottom() - vec2(c, 0.0)), D::South, egui::CursorIcon::ResizeVertical),
            (Rect::from_min_max(full.left_top() + vec2(0.0, c), pos2(full.left() + g, full.bottom() - c)), D::West, egui::CursorIcon::ResizeHorizontal),
            (Rect::from_min_max(pos2(full.right() - g, full.top() + c), full.right_bottom() - vec2(0.0, c)), D::East, egui::CursorIcon::ResizeHorizontal),
            (Rect::from_min_size(full.left_top(), vec2(c, c)), D::NorthWest, egui::CursorIcon::ResizeNwSe),
            (Rect::from_min_size(pos2(full.right() - c, full.top()), vec2(c, c)), D::NorthEast, egui::CursorIcon::ResizeNeSw),
            (Rect::from_min_size(pos2(full.left(), full.bottom() - c), vec2(c, c)), D::SouthWest, egui::CursorIcon::ResizeNeSw),
            (Rect::from_min_size(pos2(full.right() - c, full.bottom() - c), vec2(c, c)), D::SouthEast, egui::CursorIcon::ResizeNwSe),
        ];
        for (i, (r, dir, cur)) in zones.into_iter().enumerate() {
            let resp = ui.interact(r, ui.id().with(("grip", i)), Sense::click_and_drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(cur);
            }
            if resp.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }

    fn rail(&mut self, ui: &mut Ui, rect: Rect) {
        glass(ui.painter(), rect, 12.0);
        let acc = self.sh.config["account"]["name"].as_str().unwrap_or("Player").to_string();
        let active = match &self.view {
            View::Instance(_) => View::Library,
            v => v.clone(),
        };
        let mut items: Vec<(View, &str, &str)> = vec![];
        if self.sh.running.is_some() || self.sh.launching.is_some() {
            items.push((View::Game, "gamepad", "Game"));
        }
        items.extend([
            (View::Library, "library", "Library"),
            (View::Discover, "compass", "Discover"),
            (View::Saves, "cloud-sync", "Saves"),
            (View::Servers, "server", "Servers"),
            (View::Console, "console", "Console"),
            (View::Settings, "settings", "Settings"),
        ]);
        let mut y = rect.top() + 13.0;
        for (v, icon_name, label) in items {
            let r = Rect::from_min_size(pos2(rect.left() + 8.0, y), vec2(rect.width() - 16.0, 46.0));
            let resp = ui.interact(r, ui.id().with(("nav", label)), Sense::click());
            let on = active == v;
            if on {
                sink(ui.painter(), r, 9.0, Color32::from_rgb(0x12, 0x15, 0x2b));
            }
            let col = if on { DIAMOND } else if resp.hovered() { TEXT } else { MUTED };
            paint_icon(ui, Rect::from_center_size(r.center(), vec2(23.0, 23.0)), icon_name, col);
            if v == View::Game {
                ui.painter().circle_filled(pos2(r.right() - 8.0, r.top() + 8.0), 4.0, EMBER);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), ui.id().with(("tip", label)), egui::PopupAnchor::Pointer).gap(10.0).show(|ui| {
                    ui.label(i18n::tr(label));
                });
            }
            if resp.clicked() {
                self.view = v.clone();
                self.views.on_enter(&v);
            }
            y += 52.0;
        }
        // avatar
        let ar = Rect::from_min_size(pos2(rect.left() + 8.0, rect.bottom() - 13.0 - 46.0), vec2(46.0, 46.0));
        let resp = ui.interact(ar, ui.id().with("avatar"), Sense::click());
        raise(ui.painter(), ar, 10.0, true);
        gradient_rrect(ui.painter(), ar, 10.0, 135.0, &[(0.0, Color32::from_rgb(0x7a, 0x5c, 0xff)), (1.0, Color32::from_rgb(0x3f, 0xc6, 0xb6))]);
        ui.painter().text(ar.center(), egui::Align2::CENTER_CENTER, acc.chars().next().unwrap_or('G').to_uppercase().to_string(), heading(19.0), Color32::WHITE);
        let url = format!("https://minotar.net/helm/{}/92.png", acc);
        self.sh.image(ui, &url, ar, 10.0, true);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        self.account_popup(ui.ctx(), ar, rect.right() + 10.0, resp.clicked());
    }

    /// The account menu next to the avatar: switches between the Microsoft account and the offline nicks.
    fn account_popup(&mut self, ctx: &egui::Context, avatar: Rect, left: f32, toggle: bool) {
        let id = egui::Id::new("account_popup");
        let mut open = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if toggle {
            open = !open;
            self.views.acct_err.clear();
        }
        if open {
            let account = self.sh.config["account"].clone();
            let maxh = (avatar.bottom() - TITLE_H - 90.0).max(120.0);
            let (mut picked, mut settings) = (false, false);
            let area = egui::Area::new(id.with("area")).order(egui::Order::Foreground).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(pos2(left, avatar.bottom())).show(ctx, |ui| {
                let bg = ui.painter().add(egui::Shape::Noop);
                let r = egui::Frame::new().inner_margin(10i8).show(ui, |ui| {
                    ui.set_width(280.0);
                    egui::ScrollArea::vertical().id_salt(id.with("scroll")).min_scrolled_height(maxh).max_height(maxh).auto_shrink([false, true]).show(ui, |ui| {
                        picked = views::settings::account_body(self, ui, true);
                    });
                    ui.add_space(4.0);
                    settings = btn("Account settings").icon("settings").ghost().show(ui).clicked();
                });
                ui.painter().set(bg, float_shape(r.response.rect, 12.0));
            });
            if settings {
                self.view = View::Settings;
                self.views.on_enter(&View::Settings);
                self.views.settings_tab = "account".into();
            }
            let outside = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten()).is_some_and(|p| !area.response.rect.contains(p) && !avatar.contains(p));
            // a nick typed into the field closes the menu once it has been accepted; an error keeps it open
            let switched = ctx.data(|d| d.get_temp::<Value>(id.with("was"))).is_some_and(|w| w != account);
            ctx.data_mut(|d| d.insert_temp(id.with("was"), account));
            if picked || settings || outside || switched || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                open = false;
            }
        }
        if !open {
            ctx.data_mut(|d| d.remove::<Value>(id.with("was")));
        }
        ctx.data_mut(|d| d.insert_temp(id, open));
    }

    /// `.toasts`: 380px column bottom-right (22px margins, above the task dock), gap 12.
    fn toasts(&mut self, ui: &mut Ui, full: Rect) {
        if let Ok(v) = std::env::var("GLASS_TOAST") {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                for part in v.split(';') {
                    if let Some((k, m)) = part.split_once('|') {
                        self.sh.toast(m.to_string(), k);
                    }
                }
            });
        }
        let now = Instant::now();
        // the web UI pauses the timer while the pointer is over a toast
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let hovered: Option<u64> = ui.ctx().data(|d| d.get_temp(egui::Id::new("toast_hover")));
        if ui.input(|i| i.focused) {
            for t in self.sh.toasts.iter_mut().filter(|t| t.hold) {
                (t.hold, t.born) = (false, now);
            }
        }
        self.sh.toasts.retain(|t| t.hold || Some(t.id) == hovered || now.duration_since(t.born) < Duration::from_secs(if t.act.is_some() { 12 } else { 6 }));
        let dock_h: f32 = ui.ctx().data(|d| d.get_temp(egui::Id::new("dock_h"))).unwrap_or(0.0);
        let width = 380.0f32.min(full.width() - 130.0);
        let mut y = full.bottom() - 22.0 - dock_h;
        let mut dismiss: Option<u64> = None;
        let mut run: Option<ToastAct> = None;
        let mut new_hover: Option<u64> = None;
        for t in self.sh.toasts.iter().rev() {
            let (ico, col, bg, bd) = match t.kind.as_str() {
                "error" => ("alert", Color32::from_rgb(0xff, 0x8d, 0xa1), rgba(255, 107, 134, 0.18), rgba(255, 107, 134, 0.55)),
                "ok" => ("check", Color32::from_rgb(0x82, 0xf0, 0xb8), rgba(94, 234, 160, 0.16), rgba(94, 234, 160, 0.5)),
                "warn" => ("alert", Color32::from_rgb(0xff, 0xc0, 0x8f), rgba(255, 161, 97, 0.18), rgba(255, 161, 97, 0.55)),
                _ => ("info", DIAMOND, rgba(77, 227, 208, 0.16), Color32::TRANSPARENT),
            };
            let label = t.act.as_ref().map(|a| i18n::tr(&a.0).into_owned()).unwrap_or_default();
            let act = t.act.is_some();
            let act_w = if act { 8.0 + ui.painter().layout_no_wrap(label.clone(), bold(14.0), DIAMOND).size().x + 8.0 + 12.0 } else { 0.0 };
            let text_w = width - 2.0 - 14.0 - 24.0 - 12.0 - act_w - 12.0 - 26.0 - 10.0;
            let mut job = egui::text::LayoutJob::single_section(t.text.clone(), egui::TextFormat { font_id: body(14.0), color: TEXT, line_height: Some(21.0), ..Default::default() });
            job.wrap.max_width = text_w;
            let g = ui.painter().layout_job(job);
            let h = (g.size().y + 32.0).max(53.0);
            let r = Rect::from_min_size(pos2(full.right() - 22.0 - width, y - h), vec2(width, h));
            let p = ui.painter();
            p.add(float_shape(r, 10.0));
            p.rect_stroke(r, 10u8, egui::Stroke::new(1.0, bd), egui::StrokeKind::Inside);
            let cy = r.center().y;
            p.circle_filled(pos2(r.left() + 15.0 + 12.0, cy), 12.0, bg);
            paint_icon(ui, Rect::from_center_size(pos2(r.left() + 27.0, cy), vec2(14.0, 14.0)), ico, col);
            ui.painter().galley(pos2(r.left() + 51.0, cy - g.size().y / 2.0), g, TEXT);
            // dismiss
            let xr = Rect::from_min_size(pos2(r.right() - 1.0 - 10.0 - 26.0, cy - 13.0), vec2(26.0, 26.0));
            let xrsp = ui.interact(xr, ui.id().with(("toast_x", t.id)), Sense::click());
            if xrsp.hovered() {
                ui.painter().rect_filled(xr, 7u8, white(0.08));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_icon(ui, Rect::from_center_size(xr.center(), vec2(14.0, 14.0)), "x", if xrsp.hovered() { Color32::WHITE } else { FAINT });
            if xrsp.clicked() {
                dismiss = Some(t.id);
            }
            if act {
                let g = ui.painter().layout_no_wrap(label, bold(14.0), DIAMOND);
                let ar = Rect::from_min_size(pos2(xr.left() - 12.0 - g.size().x - 16.0, cy - 14.0), vec2(g.size().x + 16.0, 28.0));
                let arsp = ui.interact(ar, ui.id().with(("toast_a", t.id)), Sense::click());
                if arsp.hovered() {
                    ui.painter().rect_filled(ar, 7u8, white(0.07));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().galley(pos2(ar.left() + 8.0, cy - g.size().y / 2.0), g, DIAMOND);
                if arsp.clicked() {
                    dismiss = Some(t.id);
                    run = t.act.as_ref().map(|a| a.1.clone());
                    dismiss = Some(t.id);
                }
            }
            if ptr.map(|q| r.contains(q)).unwrap_or(false) {
                new_hover = Some(t.id);
            }
            y -= h + 12.0;
        }
        ui.ctx().data_mut(|d| match new_hover {
            Some(i) => {
                d.insert_temp(egui::Id::new("toast_hover"), i);
            }
            None => d.remove::<u64>(egui::Id::new("toast_hover")),
        });
        if let Some(id) = dismiss {
            self.sh.toasts.retain(|t| t.id != id);
        }
        match run {
            Some(ToastAct::Go(v)) => self.sh.goto = Some(v),
            Some(ToastAct::Call(key, ch, arg)) => self.sh.call(&key, &ch, arg),
            Some(ToastAct::Missing(id)) => views::safety::ask_missing(self, &id),
            Some(ToastAct::Pack(id)) => views::open_pack_update(self, &id),
            None => {}
        }
        if self.sh.toasts.iter().any(|t| !t.hold) {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
    }
}

impl eframe::App for GlassApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pump(&ctx);
        // closing the window would end the play-time counter and the crash check of a running game
        if self.sh.running.is_some() && !self.views.safe.quit && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.views.safe.close_ask = true;
        }
        #[cfg(feature = "pocket")]
        if let Some(n) = &self.net {
            n.pump();
        }
        // nothing is redrawn while nothing happens: every view that shows something moving asks for its own next frame
        let full = ui.max_rect();
        #[cfg(windows)]
        win::set_scale(ctx.pixels_per_point());
        background(ui.painter(), full);

        let title = Rect::from_min_size(full.min, vec2(full.width(), TITLE_H));
        self.titlebar(ui, title);
        let rail = Rect::from_min_size(pos2(full.left() + 14.0, full.top() + TITLE_H + 4.0), vec2(62.0, full.height() - TITLE_H - 4.0 - 16.0));
        self.rail(ui, rail);
        let main = Rect::from_min_max(pos2(full.left() + 84.0 + 22.0, full.top() + TITLE_H + 4.0), pos2(full.right() - 26.0, full.bottom()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(main).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(Rect::from_min_max(pos2(full.left() + 84.0, main.top()), full.right_bottom()));
        views::show(self, &mut child, main);
        self.toasts(ui, full);
        #[cfg(not(windows))]
        self.resize_grips(ui, full);
    }
}

/// Window options shared by the launcher and the installer.
fn window_options(title: &str, size: [f32; 2]) -> eframe::NativeOptions {
    let mut viewport = egui::ViewportBuilder::default().with_title(title).with_inner_size(size).with_decorations(false);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let mut o = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    // OpenGL is the most widely available path on Linux (also in VMs); Windows and macOS use wgpu (DX12/Metal)
    #[cfg(target_os = "linux")]
    {
        o.renderer = eframe::Renderer::Glow;
    }
    #[cfg(not(target_os = "linux"))]
    {
        o.renderer = eframe::Renderer::Wgpu;
        // the launcher must not wake the gaming GPU of a laptop
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(s) = &mut o.wgpu_options.wgpu_setup {
            s.power_preference = eframe::wgpu::PowerPreference::LowPower;
            // Every Windows that can run the launcher has DX12 (with a software fallback). Loading the Vulkan and OpenGL
            // drivers next to it would only cost start-up time and memory.
            #[cfg(windows)]
            if std::env::var_os("WGPU_BACKEND").is_none() {
                s.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
            }
            // a handful of small textures: no need to reserve GPU memory in 100 MB blocks
            let base = s.device_descriptor.clone();
            s.device_descriptor = Arc::new(move |a| eframe::wgpu::DeviceDescriptor { memory_hints: eframe::wgpu::MemoryHints::MemoryUsage, ..base(a) });
        }
    }
    o
}

pub fn run(paths: Arc<Paths>, rt: tokio::runtime::Runtime, link: Option<crate::link::Target>) -> Result<(), String> {
    let (tx, rx) = channel::<Msg>();
    let ctx_slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let wake = {
        let slot = ctx_slot.clone();
        move || {
            if let Some(c) = slot.lock().unwrap().as_ref() {
                c.request_repaint();
            }
        }
    };
    let hooks = Hooks {
        emit: {
            let (tx, wake) = (tx.clone(), wake.clone());
            Arc::new(move |ev: &str, payload: Value| {
                let _ = tx.send(Msg::Event(ev.to_string(), payload));
                wake();
            })
        },
        window: {
            #[cfg(windows)]
            let hook = |c: WinCmd| match c {
                WinCmd::Minimize => win::minimize(),
                WinCmd::Restore => win::raise(),
            };
            #[cfg(not(windows))]
            let hook = {
                let slot = ctx_slot.clone();
                move |c: WinCmd| {
                    if let Some(x) = slot.lock().unwrap().as_ref() {
                        let min = matches!(c, WinCmd::Minimize);
                        x.send_viewport_cmd(ViewportCommand::Minimized(min));
                        if !min {
                            x.send_viewport_cmd(ViewportCommand::Focus);
                        }
                    }
                }
            };
            Arc::new(hook)
        },
        login: Arc::new(|_url: String| {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let _ = tx.send(Err("Microsoft sign-in is not available in the native interface yet.".to_string()));
            rx
        }),
    };
    {
        let (tx, wake) = (tx.clone(), wake.clone());
        crate::logger::set_sink(Arc::new(move |line: &str| {
            let _ = tx.send(Msg::Event("log".into(), json!(line)));
            wake();
        }));
    }
    #[cfg(windows)]
    {
        let (tx, wake, data) = (tx.clone(), wake.clone(), paths.data.clone());
        rt.spawn(async move {
            let on = move |t| {
                win::raise();
                let _ = tx.send(Msg::Link(t));
                wake();
            };
            if let Err(e) = crate::link::listen(data, on).await {
                crate::lwarn!("glass:// links cannot reach the running launcher: {e}");
            }
        });
    }
    let app = App::new(paths, Endpoints::default(), hooks).map_err(|e| e.to_string())?;
    {
        let a = app.clone();
        rt.spawn_blocking(move || crate::trash::purge(&a.paths));
    }
    crate::logger::set_ui_debug(app.store.load_config().verbose_log);
    {
        let a = app.clone();
        rt.spawn(async move {
            tokio::time::sleep(Duration::from_secs(6)).await;
            a.update_hint().await;
            a.sync_reminder(false).await;
        });
        let a = app.clone();
        rt.spawn(async move {
            tokio::time::sleep(Duration::from_secs(4)).await;
            a.watch_packs().await;
        });
    }
    let servers = app.clone();
    let core = Core { app, rt: rt.handle().clone(), tx, ctx: ctx_slot };
    let mut opts = window_options("Glass Launcher", [1200.0, 780.0]);
    opts.viewport = opts.viewport.with_min_inner_size([940.0, 620.0]);
    let _guard = rt.enter();
    let r = eframe::run_native("Glass Launcher", opts, Box::new(move |cc| Ok(Box::new(GlassApp::new(cc, core, rx, link))))).map_err(|e| e.to_string());
    // the window is gone; the player's servers still have to save their worlds
    servers.stop_servers();
    r
}
