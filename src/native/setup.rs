//! Windows of the installer (install / update / repair) and of the uninstaller.
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{pos2, vec2, Rect, Sense, Ui, ViewportCommand};

use super::i18n::tr;
use super::theme::*;
use super::widgets::*;
use crate::installer::{self, Choices, Env, Mode};

const SIZE: [f32; 2] = [600.0, 640.0];
/// Width of the close button area in the title bar.
const CLOSE_W: f32 = 52.0;

enum Msg {
    Installed(Result<installer::Outcome, String>),
    Removed(Result<(), String>),
    Picked(Option<String>),
    DataSize(u64),
}

enum Page {
    Setup(installer::SetupState),
    Installed(installer::Outcome),
    Uninstall,
    Removed,
}

struct SetupApp {
    page: Page,
    env: Env,
    exe: PathBuf,
    dir: String,
    desktop: bool,
    start_menu: bool,
    launch: bool,
    delete_data: bool,
    /// The second click that a permanent deletion of the player's data needs.
    armed: bool,
    data_size: Option<u64>,
    busy: bool,
    updated: &'static str,
    msg: String,
    err: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

fn launch_exe(path: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new(path);
    if let Some(d) = path.parent() {
        cmd.current_dir(d);
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn folder_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => folder_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

fn option_row(ui: &mut Ui, on: &mut bool, label: &str) {
    ui.horizontal(|ui| {
        checkbox(ui, on);
        text(ui, label, 13.5, TEXT);
    });
}

/// Title bar and the content area below it.
fn frame(ui: &mut Ui, title: &str) -> Ui {
    let full = ui.max_rect();
    #[cfg(windows)]
    super::win::set_scale(ui.ctx().pixels_per_point());
    background(ui.painter(), full);
    let tb = Rect::from_min_size(full.min, vec2(full.width(), TITLE_H));
    #[cfg(not(windows))]
    {
        let drag = ui.interact(tb, ui.id().with("drag"), Sense::click_and_drag());
        if drag.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }
    let logo = Rect::from_min_size(pos2(tb.left() + 20.0, tb.center().y - 11.0), vec2(22.0, 22.0));
    paint_icon(ui, logo, "cube", egui::Color32::from_rgb(0x9a, 0xd8, 0xf0));
    ui.painter().text(pos2(logo.right() + 10.0, tb.center().y), egui::Align2::LEFT_CENTER, tr(title), heading(16.0), TEXT);
    let cr = Rect::from_min_max(pos2(tb.right() - CLOSE_W, tb.top()), tb.right_bottom());
    let resp = ui.interact(cr, ui.id().with("close"), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(cr, 0.0, egui::Color32::from_rgb(0xe5, 0x38, 0x4f));
    }
    paint_icon(ui, Rect::from_center_size(cr.center(), vec2(15.0, 15.0)), "x", if resp.hovered() { egui::Color32::WHITE } else { MUTED });
    if resp.clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
    let area = Rect::from_min_max(pos2(full.left() + 34.0, tb.bottom() + 14.0), pos2(full.right() - 34.0, full.bottom() - 24.0));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
    c.spacing_mut().item_spacing.y = 14.0;
    c
}

/// Buttons sit at the bottom right on every page.
fn footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let m = ui.max_rect();
    let r = Rect::from_min_max(pos2(m.left(), m.bottom() - 44.0), m.right_bottom());
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)));
    c.spacing_mut().item_spacing.x = 10.0;
    add(&mut c);
}

impl SetupApp {
    fn message(&self, ui: &mut Ui) {
        if !self.msg.is_empty() {
            text_wrap(ui, tr(&self.msg).into_owned(), 13.0, if self.err { DANGER } else { MUTED });
        }
    }

    fn fail(&mut self, e: String) {
        self.busy = false;
        self.err = true;
        self.msg = e;
    }

    fn start(&mut self, ctx: &egui::Context, exe: &Path) {
        match launch_exe(exe) {
            Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
            Err(e) => self.fail(e),
        }
    }

    /// Runs `f` in the background and wakes the window with its result.
    fn spawn(&mut self, ctx: &egui::Context, busy: bool, f: impl FnOnce() -> Msg + Send + 'static) {
        self.busy |= busy;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Picked(p) => {
                    if let Some(p) = p {
                        self.dir = p;
                        self.msg.clear();
                    }
                }
                Msg::DataSize(n) => self.data_size = Some(n),
                Msg::Installed(Ok(o)) => {
                    self.busy = false;
                    self.err = o.warning.is_some();
                    self.msg = o.warning.clone().unwrap_or_default();
                    let exe = PathBuf::from(&o.exe);
                    self.page = Page::Installed(o);
                    if self.launch && !self.err {
                        self.start(ctx, &exe);
                    }
                }
                Msg::Removed(Ok(())) => {
                    self.busy = false;
                    self.msg.clear();
                    self.page = Page::Removed;
                }
                Msg::Installed(Err(e)) | Msg::Removed(Err(e)) => self.fail(e),
            }
        }
    }

    fn setup_page(&mut self, ui: &mut Ui, st: &installer::SetupState) {
        let ctx = ui.ctx().clone();
        let (title, lead, go, progress, done) = match st.mode {
            Mode::Install => ("Install Glass Launcher", "The launcher is installed for your user account only – no administrator rights are needed.", "Install", "Installing…", "Installed"),
            Mode::Update => ("Update Glass Launcher", "An older version is installed. The update replaces only the program file – your instances, worlds and settings stay untouched.", "Update now", "Updating…", "Updated"),
            Mode::Repair => ("Repair Glass Launcher", "This version is already installed. Repair restores the program file, the shortcuts and the Windows registration. Your data stays untouched.", "Repair", "Repairing…", "Repaired"),
            Mode::Newer => ("A newer version is installed", "The installed Glass Launcher is newer than this file. You can start it, or install this older version over it.", "Install this older version", "Installing…", "Installed"),
        };
        h1(ui, title);
        text_wrap(ui, lead, 14.0, MUTED);
        panel(ui, 18.0, |ui| {
            text_bold(ui, if st.mode == Mode::Install { "Install location" } else { "Installed in" }, 14.0, TEXT);
            ui.horizontal(|ui| {
                let change = st.mode == Mode::Install;
                let w = ui.available_width() - if change { 120.0 } else { 0.0 };
                let (r, resp) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                sink(ui.painter(), r, 8.0, FIELD_BG);
                let mut job = egui::text::LayoutJob::simple_singleline(self.dir.clone(), egui::FontId::new(12.5, egui::FontFamily::Monospace), egui::Color32::from_rgb(0xb8, 0xbe, 0xe6));
                job.wrap = egui::text::TextWrapping::truncate_at_width(w - 24.0);
                let g = ui.painter().layout_job(job);
                ui.painter().galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, TEXT);
                resp.on_hover_text(&self.dir);
                // an installed copy is updated where it is; moving it is a feature of the launcher itself
                if change && btn("Change…").enabled(!self.busy).show(ui).clicked() {
                    let title = tr("Choose the install folder").into_owned();
                    self.spawn(&ctx, false, move || Msg::Picked(crate::dialog::pick("folder", &title)));
                }
            });
            let v = match &st.installed {
                Some(i) => format!("Installed: {i} · This file: {}", st.current),
                None => format!("Version {}", st.current),
            };
            text(ui, v, 12.5, FAINT);
        });
        panel(ui, 18.0, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            option_row(ui, &mut self.desktop, "Desktop shortcut");
            option_row(ui, &mut self.start_menu, "Start menu shortcut");
            option_row(ui, &mut self.launch, "Start Glass Launcher when finished");
        });
        text_wrap(ui, "glass:// links will open the launcher, and it can be removed in Windows Settings → Apps.", 12.5, FAINT);
        self.message(ui);
        footer(ui, |ui| {
            if btn(go).primary().enabled(!self.busy).show(ui).clicked() {
                self.err = false;
                self.msg = progress.into();
                self.updated = done;
                let (env, exe, dir) = (self.env.clone(), self.exe.clone(), PathBuf::from(&self.dir));
                let choices = Choices { desktop: self.desktop, start_menu: self.start_menu };
                self.spawn(&ctx, true, move || Msg::Installed(installer::perform(&env, &exe, &dir, choices).map_err(|e| e.to_string())));
            }
            if st.mode == Mode::Newer && btn("Start installed version").show(ui).clicked() {
                let exe = Path::new(&self.dir).join(installer::EXE_NAME);
                self.start(&ctx, &exe);
            }
            if btn("Cancel").ghost().enabled(!self.busy).show(ui).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        });
    }

    fn installed_page(&mut self, ui: &mut Ui, o: &installer::Outcome) {
        let ctx = ui.ctx().clone();
        h1(ui, self.updated);
        text_wrap(ui, "Glass Launcher is ready. You will find it in the Start menu.", 14.0, MUTED);
        super::views::path_box(ui, &o.dir);
        self.message(ui);
        footer(ui, |ui| {
            if btn("Start Glass Launcher").primary().show(ui).clicked() {
                self.start(&ctx, Path::new(&o.exe));
            }
            if btn("Close").ghost().show(ui).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        });
    }

    fn uninstall_page(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        h1(ui, "Uninstall Glass Launcher");
        text_wrap(ui, "The program, its shortcuts and the glass:// links will be removed from this computer.", 14.0, MUTED);
        super::views::path_box(ui, &self.dir);
        if self.data_size != Some(0) {
            panel(ui, 18.0, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                let before = self.delete_data;
                option_row(ui, &mut self.delete_data, "Also delete my worlds, instances and settings");
                if before != self.delete_data {
                    self.armed = false;
                    self.msg.clear();
                }
                let size = self.data_size.map(|n| format!(" ({})", super::views::settings::fmt_bytes(n as f64))).unwrap_or_default();
                let (t, c) = if self.delete_data {
                    ("Everything in the “data” folder will be deleted permanently. Worlds that are not in the cloud cannot be recovered.", DANGER)
                } else {
                    ("The “data” folder stays where it is – a later installation in the same place will find it again.", MUTED)
                };
                text_wrap(ui, format!("{}{size}", tr(t)), 12.5, c);
            });
        }
        self.message(ui);
        let label = if self.delete_data && self.armed { "Delete everything permanently" } else { "Uninstall" };
        footer(ui, |ui| {
            if btn(label).danger().enabled(!self.busy).show(ui).clicked() {
                if self.delete_data && !self.armed {
                    self.armed = true;
                } else {
                    self.err = false;
                    self.msg = "Uninstalling…".into();
                    let (env, dir, all) = (self.env.clone(), PathBuf::from(&self.dir), self.delete_data);
                    self.spawn(&ctx, true, move || Msg::Removed(installer::uninstall(&env, &dir, all).map_err(|e| e.to_string())));
                }
            }
            if btn("Cancel").ghost().enabled(!self.busy).show(ui).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        });
    }

    fn removed_page(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        h1(ui, "Uninstalled");
        let kept = Path::new(&self.dir).join("data").is_dir();
        text_wrap(ui, if kept { "Glass Launcher was removed. Your worlds and settings are still in this folder:" } else { "Glass Launcher was removed from this computer." }, 14.0, MUTED);
        if kept {
            super::views::path_box(ui, &self.dir);
        }
        footer(ui, |ui| {
            if btn("Close").primary().show(ui).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        });
    }
}

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pump(&ctx);
        let removing = matches!(self.page, Page::Uninstall | Page::Removed);
        let mut c = frame(ui, if removing { "Uninstall Glass Launcher" } else { "Glass Launcher Setup" });
        // the page is taken out while it draws, so it can change the rest of the state
        let page = std::mem::replace(&mut self.page, Page::Removed);
        match &page {
            Page::Setup(st) => self.setup_page(&mut c, st),
            Page::Installed(o) => self.installed_page(&mut c, o),
            Page::Uninstall => self.uninstall_page(&mut c),
            Page::Removed => self.removed_page(&mut c),
        }
        self.page = page;
    }
}

fn open(page: Page, exe: PathBuf, dir: String) -> Result<(), String> {
    super::i18n::set_polish(sys_locale_is_polish());
    let title = if matches!(page, Page::Uninstall) { "Uninstall Glass Launcher" } else { "Glass Launcher Setup" };
    let title = tr(title).into_owned();
    let mut opts = super::window_options(&title, SIZE);
    opts.viewport = opts.viewport.with_resizable(false);
    eframe::run_native(
        &title.clone(),
        opts,
        Box::new(move |cc| {
            #[cfg(windows)]
            super::win::attach(cc, CLOSE_W as u32, false);
            install_fonts(&cc.egui_ctx);
            install_style(&cc.egui_ctx);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let (tx, rx) = channel();
            let mut app = SetupApp {
                page,
                env: Env::system(),
                exe,
                dir,
                desktop: true,
                start_menu: true,
                launch: true,
                delete_data: false,
                armed: false,
                data_size: None,
                busy: false,
                updated: "Installed",
                msg: String::new(),
                err: false,
                tx,
                rx,
            };
            if matches!(app.page, Page::Uninstall) {
                let data = Path::new(&app.dir).join("data");
                app.spawn(&cc.egui_ctx, false, move || Msg::DataSize(folder_size(&data)));
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())
}

pub fn run_setup(exe: PathBuf) -> Result<(), String> {
    let st = installer::setup_state(&Env::system());
    let dir = st.dir.clone();
    open(Page::Setup(st), exe, dir)
}

/// The uninstaller window for the launcher installed in `dir`.
pub fn run_uninstall(dir: PathBuf) -> Result<(), String> {
    open(Page::Uninstall, PathBuf::new(), dir.to_string_lossy().into_owned())
}

pub(super) fn sys_locale_is_polish() -> bool {
    ["LC_ALL", "LANG", "LANGUAGE"].iter().filter_map(|k| std::env::var(k).ok()).any(|v| v.to_lowercase().starts_with("pl")) || windows_is_polish()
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
