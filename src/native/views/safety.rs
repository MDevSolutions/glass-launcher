//! Nothing gets lost: trash for instances, files to download by hand, dropped files, closing during a game, shortcuts.
use std::time::{Duration, Instant};

use egui::{vec2, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, ToastAct, View};
use super::common::*;

pub struct Missing {
    pub id: String,
    pub name: String,
    pub files: Vec<Value>,
    asked: Option<Instant>,
    busy: bool,
}

#[derive(Default)]
pub struct Safety {
    /// The player confirmed closing the launcher while the game runs.
    pub quit: bool,
    pub close_ask: bool,
    pub missing: Option<Missing>,
    pub trash: Vec<Value>,
    trash_asked: bool,
    trash_open: bool,
    trash_rm: Option<(String, String)>,
    /// Dropped files waiting for the player to choose an instance.
    drop: Option<(Vec<String>, String)>,
}

fn inst_name(app: &GlassApp, id: &str) -> String {
    app.sh.instances.iter().find(|i| s(i, "id") == id).map(|i| s(i, "name").to_string()).unwrap_or_default()
}

// ───────────────────────── instance menu (library tile, instance page) ─────────────────────────

pub fn inst_menu(app: &mut GlassApp, ctx: &egui::Context, menu: egui::Id, anchor: Rect, id: &str) {
    let mut items: Vec<(&str, String, bool)> = vec![
        ("sliders", "Instance settings".into(), false),
        ("gem", "Appearance and group…".into(), false),
        ("copy", "Duplicate…".into(), false),
        ("refresh", "Change Minecraft or loader version…".into(), false),
        ("folder", "Open game folder".into(), false),
        ("wrench", "Verify and repair files".into(), false),
        ("history", "Snapshots and rollback".into(), false),
        ("cloud-up", "Share with friends…".into(), false),
        ("server", "Create a server from it…".into(), false),
        ("gamepad", "More FPS…".into(), false),
        ("arrow-up", "Export instance…".into(), false),
        ("trash", "Delete instance".into(), true),
    ];
    if cfg!(windows) {
        items.insert(11, ("external", "Create desktop shortcut".into(), false));
    }
    let Some(i) = popup_menu(ctx, menu, anchor, &items) else { return };
    let tab = |app: &mut GlassApp, t: &str| {
        app.views.inst.want_tab = Some(t.into());
        app.sh.goto = Some(View::Instance(id.to_string()));
    };
    match items[i].0 {
        "sliders" => tab(app, "settings"),
        "history" => tab(app, "snapshots"),
        "folder" => app.sh.call("noop", "instance:folder", json!({"id": id})),
        "wrench" => app.sh.call(&format!("sf_repair:{id}"), "instance:repair", json!({"id": id})),
        "external" => app.sh.call("sf_shortcut", "shortcut:create", json!({"id": id})),
        "trash" => app.views.confirm_delete = Some(id.to_string()),
        "refresh" => super::modals::open_change(app, id),
        "cloud-up" => super::friends::open_share(app, id),
        "gamepad" => super::friends::open_fps(app, id),
        "server" => {
            app.sh.goto = Some(View::Servers);
            super::hosted::open_create(app, id);
        }
        // numbers used by the dialogs: 1 look, 2 duplicate, 6 export
        "gem" => app.views.pending_menu = Some((1, id.to_string())),
        "copy" => app.views.pending_menu = Some((2, id.to_string())),
        _ => app.views.pending_menu = Some((6, id.to_string())),
    }
}

// ───────────────────────── replies ─────────────────────────

/// Offers the window with files to download by hand after an install, update or repair. True when there is something in it.
pub fn offer_missing(app: &mut GlassApp, id: &str, failures: &Value) -> bool {
    let files = failures.as_array().cloned().unwrap_or_default();
    if files.is_empty() || id.is_empty() {
        return false;
    }
    open_missing(app, id, files);
    true
}

fn open_missing(app: &mut GlassApp, id: &str, files: Vec<Value>) {
    let name = inst_name(app, id);
    app.views.safe.missing = Some(Missing { id: id.into(), name, files, asked: None, busy: false });
}

/// Opens the window for an instance; the list is read from its pack file.
pub fn ask_missing(app: &mut GlassApp, id: &str) {
    app.sh.call(&format!("sf_miss:{id}"), "missing:list", json!({"id": id}));
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let d = &v["data"];
    let (kind, id) = key.split_once(':').unwrap_or((key, ""));
    if kind == "sf_trash" {
        app.views.safe.trash = d.as_array().cloned().unwrap_or_default();
        return;
    }
    if kind == "sf_scan" {
        let mut left = true;
        if let Some(m) = app.views.safe.missing.as_mut().filter(|m| m.id == id) {
            m.busy = false;
            if ok {
                m.files = d["files"].as_array().cloned().unwrap_or_default();
                left = m.files.iter().any(|f| !b(f, "done"));
            }
        }
        if ok && n(d, "placed") > 0 {
            app.sh.toast(format!("Found in Downloads and added: {}.", plural(n(d, "placed"), "file", "files")), "ok");
            super::instance::load_mods(app, id);
        }
        if !left {
            app.views.safe.missing = None;
            app.sh.toast("All files are in place.", "ok");
        }
        return;
    }
    if !ok {
        app.sh.toast(v["error"].as_str().unwrap_or("Error").to_string(), "error");
        return;
    }
    match kind {
        "sf_del" => {
            let undo = ToastAct::Call("sf_undo".into(), "trash:restore".into(), json!({"key": s(d, "key")}));
            app.sh.toast_act(format!("“{}” is in the trash for 30 days.", s(d, "name")), "ok", Some(("Undo".into(), undo)));
            app.views.safe.trash_asked = false;
            if matches!(&app.view, View::Instance(i) if i == s(d, "id")) {
                app.sh.goto = Some(View::Library);
            }
        }
        "sf_undo" => {
            app.views.safe.trash_asked = false;
            app.sh.toast("The instance is back in your library.", "ok");
        }
        "sf_trm" => app.views.safe.trash_asked = false,
        "sf_shortcut" => app.sh.toast(format!("Shortcut “{}” is on the desktop.", s(d, "name")), "ok"),
        "sf_miss" => {
            let files = d.as_array().cloned().unwrap_or_default();
            if files.is_empty() {
                app.sh.toast("All files are in place.", "ok");
            } else {
                open_missing(app, id, files);
            }
        }
        "sf_repair" => {
            if !offer_missing(app, id, &d["failures"]) {
                let r = n(d, "repaired");
                app.sh.toast(if r > 0 { format!("Repaired files: {r}. Everything is in order now.") } else { "Everything is in order – no file needed repairing.".to_string() }, "ok");
            }
            super::instance::load_mods(app, id);
        }
        "sf_add" => {
            let (added, skipped) = (d["added"].as_array().map(|a| a.len()).unwrap_or(0), d["skipped"].as_array().cloned().unwrap_or_default());
            super::instance::load_mods(app, id);
            if added > 0 {
                app.sh.toast(format!("Files added: {added}."), "ok");
            }
            if !skipped.is_empty() {
                let names: Vec<&str> = skipped.iter().filter_map(|x| x.as_str()).take(3).collect();
                app.sh.toast(format!("Not a mod, shader or resource pack: {}", names.join(", ")), "warn");
            }
        }
        _ => {}
    }
}

// ───────────────────────── dropped files ─────────────────────────

/// Decides what to do with files dropped on the window: packs are imported, everything else goes to an instance.
pub fn dropped(app: &mut GlassApp, paths: Vec<String>) {
    let (mut packs, mut files) = (vec![], vec![]);
    for p in paths {
        let path = std::path::Path::new(&p);
        let jar_or_content = crate::localfiles::folder_of(path).is_some();
        if jar_or_content {
            files.push(p);
        } else {
            packs.push(p);
        }
    }
    if let Some(p) = packs.first() {
        app.sh.call("xm_import", "transfer:import", json!({"path": p}));
    }
    if files.is_empty() {
        return;
    }
    if let View::Instance(id) = app.view.clone() {
        add(app, &id, files);
    } else if app.sh.instances.is_empty() {
        app.sh.toast("You first need an instance to add this to.", "warn");
    } else {
        let first = app.sh.instances.iter().max_by_key(|i| n(i, "lastPlayed")).map(|i| s(i, "id").to_string()).unwrap_or_default();
        app.views.safe.drop = Some((files, first));
    }
}

fn add(app: &mut GlassApp, id: &str, paths: Vec<String>) {
    app.sh.call(&format!("sf_add:{id}"), "mods:addFiles", json!({"id": id, "paths": paths}));
}

// ───────────────────────── dialogs ─────────────────────────

pub fn trash_button(app: &mut GlassApp, ui: &mut Ui) {
    let k = app.views.safe.trash.len();
    if k > 0 && btn(&format!("Trash ({k})")).icon("trash").show(ui).clicked() {
        app.views.safe.trash_open = true;
    }
}

pub fn show(app: &mut GlassApp, ctx: &egui::Context) {
    if !app.views.safe.trash_asked {
        app.views.safe.trash_asked = true;
        app.sh.call("sf_trash", "trash:list", Value::Null);
    }
    match std::env::var("GLASS_MODAL").as_deref() {
        Ok("missing") if app.views.safe.missing.is_none() && !app.sh.instances.is_empty() => {
            let id = s(&app.sh.instances[0], "id").to_string();
            open_missing(app, &id, vec![
                json!({"name": "Example Mod", "fileName": "example-mod-1.2.jar", "folder": "mods", "size": 1234567, "url": "https://www.curseforge.com", "reason": "x"}),
                json!({"name": "Another Mod With A Long Name", "fileName": "another.jar", "folder": "mods", "size": 34567, "url": "https://www.curseforge.com", "done": true}),
                json!({"name": "Removed Mod", "fileName": "", "folder": "mods", "size": 0, "url": null, "reason": "the file was removed from CurseForge"}),
            ]);
        }
        Ok("trash") => {
            app.views.safe.trash_open = true;
            app.views.safe.trash = vec![json!({"key": "a", "name": "Old Pack", "deleted": chrono::Utc::now().timestamp_millis() - 86_400_000 * 3, "worlds": 2})];
        }
        Ok("closing") => app.views.safe.close_ask = true,
        _ => {}
    }
    closing(app, ctx);
    missing(app, ctx);
    trash(app, ctx);
    choose_target(app, ctx);
}

fn closing(app: &mut GlassApp, ctx: &egui::Context) {
    if !app.views.safe.close_ask {
        return;
    }
    if app.sh.running.is_none() && std::env::var_os("GLASS_MODAL").is_none() {
        // the game ended in the meantime
        app.views.safe.close_ask = false;
        return;
    }
    let mut act = 0;
    let closed = modal(ctx, "m_closing", 560.0, |ui| {
        h2(ui, "The game is still running", 24.0);
        text_wrap(ui, "The launcher counts your play time, finds the cause when the game crashes and reminds you about unsent saves. If you close it now, this session is not counted. The game itself keeps running either way.", 14.0, MUTED);
        modal_foot(ui, |ui| {
            if btn("Minimise").icon("arrow-down").primary().show(ui).clicked() {
                act = 1;
            }
            if btn("Close anyway").show(ui).clicked() {
                act = 2;
            }
        });
    });
    match act {
        1 => {
            app.views.safe.close_ask = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        2 => {
            app.views.safe.quit = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        _ if closed => app.views.safe.close_ask = false,
        _ => {}
    }
}

fn missing(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(m) = app.views.safe.missing.as_mut() else { return };
    // the Downloads folder is looked through every 2 seconds while the window is open
    let due = m.asked.map(|t| t.elapsed() >= Duration::from_secs(2)).unwrap_or(true);
    let task = app.sh.task.is_some();
    let scan = (due && !m.busy && !task).then(|| (m.id.clone(), m.files.clone()));
    if scan.is_some() {
        m.asked = Some(Instant::now());
        m.busy = true;
    }
    let (name, files) = (m.name.clone(), m.files.clone());
    if let Some((id, files)) = scan {
        app.sh.call(&format!("sf_scan:{id}"), "missing:collect", json!({"id": id, "files": files}));
    }
    ctx.request_repaint_after(Duration::from_millis(1000));
    let mut open: Vec<String> = vec![];
    let mut act = 0;
    let closed = modal(ctx, "m_missing", 700.0, |ui| {
        h2(ui, "Files to download by hand", 24.0);
        text_wrap(ui, format!("The authors of these files do not allow other programs to download them. Open the page, click Download, and the launcher will find the file in your Downloads folder and put it into “{name}” by itself."), 14.0, MUTED);
        let h = (files.len() as f32 * 62.0).min(340.0);
        egui::ScrollArea::vertical().id_salt("miss_list").max_height(h).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for f in &files {
                let w = ui.available_width() - 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
                sink(ui.painter(), r, 10.0, FIELD_BG);
                let done = b(f, "done");
                paint_icon(ui, Rect::from_center_size(egui::pos2(r.left() + 24.0, r.center().y), vec2(18.0, 18.0)), if done { "check" } else { "download" }, if done { OK } else { EMBER });
                let g = one_line(ui.painter(), s(f, "name"), bold(14.5), TEXT, w - 250.0);
                ui.painter().galley(egui::pos2(r.left() + 48.0, r.top() + 8.0), g, TEXT);
                let sub = if s(f, "fileName").is_empty() {
                    super::super::i18n::tr(s(f, "reason")).into_owned()
                } else if n(f, "size") > 0 {
                    format!("{} · {}", s(f, "fileName"), super::settings::fmt_bytes(n(f, "size") as f64))
                } else {
                    s(f, "fileName").to_string()
                };
                let g = one_line(ui.painter(), &sub, body(12.5), FAINT, w - 250.0);
                ui.painter().galley(egui::pos2(r.left() + 48.0, r.top() + 29.0), g, FAINT);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(10.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
                if done {
                    chip(&mut c, "Done", ChipKind::Ok);
                } else if !s(f, "url").is_empty() && btn("Open page").icon("external").small().show(&mut c).clicked() {
                    open.push(s(f, "url").to_string());
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(14.0).color(DIAMOND));
            text(ui, "Watching the Downloads folder…", 13.0, FAINT);
        });
        modal_foot(ui, |ui| {
            if btn("Close").show(ui).clicked() {
                act = 1;
            }
        });
    });
    for u in open {
        app.sh.call("noop", "shell:external", json!({"url": u}));
    }
    if closed || act == 1 {
        app.views.safe.missing = None;
    }
}

fn trash(app: &mut GlassApp, ctx: &egui::Context) {
    if let Some((key, name)) = app.views.safe.trash_rm.clone() {
        match ask_modal(ctx, "m_trash_rm", "Delete permanently?", &[format!("“{name}” will be deleted together with its worlds, mods and configuration. This cannot be undone.")], "Delete", true, Some("trash"), None, false) {
            Some(true) => {
                app.views.safe.trash_rm = None;
                app.sh.call("sf_trm", "trash:remove", json!({"key": key}));
            }
            Some(false) => app.views.safe.trash_rm = None,
            None => {}
        }
        return;
    }
    if !app.views.safe.trash_open {
        return;
    }
    let items = app.views.safe.trash.clone();
    let mut close = items.is_empty();
    let closed = modal(ctx, "m_trash", 640.0, |ui| {
        h2(ui, "Trash", 24.0);
        text_wrap(ui, "Deleted instances stay here for 30 days with everything they had, worlds included. After that they are removed for good.", 14.0, MUTED);
        egui::ScrollArea::vertical().id_salt("trash_list").max_height((items.len() as f32 * 62.0).min(340.0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for it in &items {
                let w = ui.available_width() - 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
                sink(ui.painter(), r, 10.0, FIELD_BG);
                let g = one_line(ui.painter(), s(it, "name"), bold(14.5), TEXT, w - 230.0);
                ui.painter().galley(egui::pos2(r.left() + 16.0, r.top() + 8.0), g, TEXT);
                let left = (30 - (chrono::Utc::now().timestamp_millis() - n(it, "deleted")) / 86_400_000).max(0);
                let tr = |t: &str| super::super::i18n::tr(t).into_owned();
                let sub = format!("{} · {}", tr(&plural(n(it, "worlds"), "world", "worlds")), tr(&format!("days left: {left}")));
                let g = one_line(ui.painter(), &sub, body(12.5), FAINT, w - 230.0);
                ui.painter().galley(egui::pos2(r.left() + 16.0, r.top() + 29.0), g, FAINT);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(10.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
                if icon_btn(&mut c, "trash", 36.0).on_hover_text(super::super::i18n::tr("Delete permanently")).clicked() {
                    app.views.safe.trash_rm = Some((s(it, "key").into(), s(it, "name").into()));
                }
                if btn("Restore").icon("history").small().show(&mut c).clicked() {
                    app.sh.call("sf_undo", "trash:restore", json!({"key": s(it, "key")}));
                }
            }
        });
        modal_foot(ui, |ui| {
            if btn("Close").show(ui).clicked() {
                close = true;
            }
        });
    });
    if closed || close {
        app.views.safe.trash_open = false;
    }
}

fn choose_target(app: &mut GlassApp, ctx: &egui::Context) {
    let Some((files, mut id)) = app.views.safe.drop.take() else { return };
    let insts = app.sh.instances.clone();
    let mut act = 0;
    let closed = modal(ctx, "m_drop", 520.0, |ui| {
        h2(ui, "Add files to an instance", 24.0);
        let names: Vec<String> = files.iter().map(|f| std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect();
        let more = names.len().saturating_sub(4);
        text_wrap(ui, format!("{}{}", names.iter().take(4).cloned().collect::<Vec<_>>().join("\n"), if more > 0 { format!("\n+ {more}") } else { String::new() }), 13.5, MUTED);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            clbl(ui, "Add to instance");
            let items: Vec<(&str, String)> = insts.iter().map(|i| (s(i, "id"), format!("{}\t{} · {}", s(i, "name"), s(i, "mcVersion"), loader_label(i)))).collect();
            dropdown(ui, "drop_inst", &items, &mut id, 0.0);
        });
        modal_foot(ui, |ui| {
            if btn("Add").icon("plus").primary().enabled(!id.is_empty()).show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        add(app, &id, files);
    } else if !closed && act == 0 {
        app.views.safe.drop = Some((files, id));
    }
}
