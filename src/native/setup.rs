//! Installer / updater / repair window (Windows), shown when the exe runs outside an installed copy.
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{pos2, vec2, Rect, Sense, Ui};
use serde_json::Value;

use super::i18n::tr;
use super::theme::*;
use super::widgets::*;
use crate::installer::{self, Env, Mode};

enum Msg {
    Done(Result<installer::Outcome, String>),
    Picked(Option<String>),
}

struct SetupApp {
    st: installer::SetupState,
    env: Env,
    exe: PathBuf,
    dir: String,
    shortcut: bool,
    launch: bool,
    busy: bool,
    done: Option<installer::Outcome>,
    msg: String,
    err: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    t0: std::time::Instant,
}

fn launch_exe(path: &str) -> Result<(), String> {
    let target = PathBuf::from(path);
    let mut cmd = std::process::Command::new(&target);
    if let Some(d) = target.parent() {
        cmd.current_dir(d);
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

impl SetupApp {
    fn texts(&self) -> (&'static str, &'static str, &'static str) {
        match self.st.mode {
            Mode::Install => ("Install Glass Launcher", "Glass Launcher is not installed on this computer yet. It will be installed in your user folder – no administrator rights needed.", "Install"),
            Mode::Update => ("Update Glass Launcher", "An older version is installed. The update replaces only the program file – your instances, worlds and settings stay untouched.", "Update"),
            Mode::Repair => ("Repair Glass Launcher", "This version is already installed. Repair restores the program file and the desktop shortcut. Your data stays untouched.", "Repair"),
            Mode::Newer => ("A newer version is installed", "The installed Glass Launcher is newer than this file. You can start it, or install this older version over it.", "Install this older version"),
        }
    }

    fn run(&mut self) {
        self.busy = true;
        self.err = false;
        self.msg = match self.st.mode {
            Mode::Install => "Installing…",
            Mode::Repair => "Repairing…",
            _ => "Updating…",
        }
        .into();
        let (env, exe, dir, sc, tx) = (self.env.clone(), self.exe.clone(), PathBuf::from(&self.dir), self.shortcut, self.tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Done(installer::perform(&env, &exe, &dir, sc).map_err(|e| e.to_string())));
        });
    }
}

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Picked(p) => {
                    if let Some(p) = p {
                        self.dir = p;
                        self.msg.clear();
                    }
                }
                Msg::Done(Ok(o)) => {
                    self.busy = false;
                    if let Some(e) = &o.shortcut_error {
                        self.msg = format!("Installed, but the desktop shortcut could not be created: {e}");
                        self.err = true;
                    } else {
                        self.msg.clear();
                    }
                    if self.launch {
                        if let Err(e) = launch_exe(&o.exe) {
                            self.msg = e;
                            self.err = true;
                        } else {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    self.done = Some(o);
                }
                Msg::Done(Err(e)) => {
                    self.busy = false;
                    self.msg = e;
                    self.err = true;
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let full = ui.max_rect();
        background(ui.painter(), full, self.t0.elapsed().as_secs_f32());
        // title bar (drag + close)
        let tb = Rect::from_min_size(full.min, vec2(full.width(), 44.0));
        let drag = ui.interact(tb, ui.id().with("drag"), Sense::click_and_drag());
        if drag.is_pointer_button_down_on() && ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let g = ui.painter().layout_no_wrap("Glass Launcher Setup".into(), bold(13.5), MUTED);
        ui.painter().galley(pos2(tb.left() + 24.0, tb.center().y - g.size().y / 2.0), g, MUTED);
        let cr = Rect::from_center_size(pos2(tb.right() - 26.0, tb.center().y), vec2(32.0, 32.0));
        let cresp = ui.interact(cr, ui.id().with("close"), Sense::click());
        if cresp.hovered() {
            ui.painter().rect_filled(cr, 8u8, white(0.08));
        }
        paint_icon(ui, Rect::from_center_size(cr.center(), vec2(16.0, 16.0)), "x", MUTED);
        if cresp.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let area = Rect::from_min_max(pos2(full.left() + 34.0, full.top() + 56.0), pos2(full.right() - 34.0, full.bottom() - 24.0));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        ui.spacing_mut().item_spacing.y = 14.0;
        if let Some(o) = self.done.clone() {
            h1(&mut ui, if matches!(self.st.mode, Mode::Install) { "Installed" } else if matches!(self.st.mode, Mode::Repair) { "Repaired" } else { "Updated" });
            text_wrap(&mut ui, "Glass Launcher is ready. Use the desktop shortcut or the button below to start it.", 14.0, MUTED);
            super::views::path_box(&mut ui, &o.dir);
            if !self.msg.is_empty() {
                text_wrap(&mut ui, tr(&self.msg).into_owned(), 13.0, if self.err { DANGER } else { MUTED });
            }
            ui.horizontal(|ui| {
                if btn("Close").ghost().show(ui).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if btn("Start Glass Launcher").primary().show(ui).clicked() {
                    match launch_exe(&o.exe) {
                        Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => {
                            self.msg = e;
                            self.err = true;
                        }
                    }
                }
            });
            return;
        }
        let (title, lead, go) = self.texts();
        h1(&mut ui, title);
        text_wrap(&mut ui, lead, 14.0, MUTED);
        let installed_in = if matches!(self.st.mode, Mode::Install) { "Install location" } else { "Installed in" };
        panel(&mut ui, 18.0, |ui| {
            text_bold(ui, installed_in, 14.0, TEXT);
            ui.horizontal(|ui| {
                let w = ui.available_width() - 120.0;
                let g = ui.painter().layout_no_wrap(self.dir.clone(), egui::FontId::new(12.5, egui::FontFamily::Monospace), egui::Color32::from_rgb(0xb8, 0xbe, 0xe6));
                let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                sink(ui.painter(), r, 8.0, FIELD_BG);
                ui.painter().with_clip_rect(r.shrink(6.0)).galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, egui::Color32::WHITE);
                if btn("Change…").enabled(!self.busy).show(ui).clicked() {
                    let tx = self.tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Msg::Picked(crate::dialog::pick("folder", "Choose the install folder")));
                    });
                }
            });
            let v = match &self.st.installed {
                Some(i) => format!("Installed: {i} · This file: {}", self.st.current),
                None => format!("Version {}", self.st.current),
            };
            text(ui, v, 12.5, FAINT);
        });
        panel(&mut ui, 18.0, |ui| {
            ui.horizontal(|ui| {
                checkbox(ui, &mut self.shortcut);
                text(ui, "Create / update the desktop shortcut", 13.5, TEXT);
            });
            ui.horizontal(|ui| {
                checkbox(ui, &mut self.launch);
                text(ui, "Start Glass Launcher when finished", 13.5, TEXT);
            });
        });
        if !self.msg.is_empty() {
            text_wrap(&mut ui, tr(&self.msg).into_owned(), 13.0, if self.err { DANGER } else { MUTED });
        }
        ui.horizontal(|ui| {
            if btn("Cancel").ghost().show(ui).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if matches!(self.st.mode, Mode::Newer) && btn("Start installed version").show(ui).clicked() {
                let exe = format!("{}\\GlassLauncher.exe", self.dir);
                match launch_exe(&exe) {
                    Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(e) => {
                        self.msg = e;
                        self.err = true;
                    }
                }
            }
            if btn(go).primary().enabled(!self.busy).show(ui).clicked() {
                self.run();
            }
        });
    }
}

pub fn run_setup(exe: PathBuf) -> Result<(), String> {
    let env = Env::system();
    let st = installer::setup_state(&env);
    let (tx, rx) = channel();
    let polish = sys_locale_is_polish();
    super::i18n::set_polish(polish);
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Glass Launcher Setup").with_inner_size([560.0, 560.0]).with_resizable(false).with_decorations(false),
        renderer: if cfg!(target_os = "linux") { eframe::Renderer::Glow } else { eframe::Renderer::Wgpu },
        ..Default::default()
    };
    eframe::run_native(
        "Glass Launcher Setup",
        opts,
        Box::new(move |cc| {
            super::theme::install_fonts(&cc.egui_ctx);
            super::theme::install_style(&cc.egui_ctx);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(SetupApp { dir: st.dir.clone(), st, env, exe, shortcut: true, launch: true, busy: false, done: None, msg: String::new(), err: false, tx, rx, t0: std::time::Instant::now() }))
        }),
    )
    .map_err(|e| e.to_string())
}

fn sys_locale_is_polish() -> bool {
    ["LC_ALL", "LANG", "LANGUAGE"].iter().filter_map(|k| std::env::var(k).ok()).any(|v| v.to_lowercase().starts_with("pl"))
        || windows_is_polish()
}

#[cfg(windows)]
fn windows_is_polish() -> bool {
    let mut buf = [0u16; 85];
    // SAFETY: the buffer is 85 wide characters (LOCALE_NAME_MAX_LENGTH) as the API requires
    let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    n > 0 && String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]).to_lowercase().starts_with("pl")
}

#[cfg(not(windows))]
fn windows_is_polish() -> bool {
    false
}
