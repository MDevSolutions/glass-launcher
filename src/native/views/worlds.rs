//! The "Worlds" tab of an instance: play straight into a world, copies with history (local and in the cloud), moving.
use std::collections::HashMap;
use std::sync::Arc;

use egui::{pos2, vec2, Color32, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::i18n::tr;
use super::super::theme::*;
use super::super::widgets::*;
use super::super::GlassApp;
use super::common::*;

pub struct History {
    world: Value,
    local: Vec<Value>,
    /// None = still loading; Err text when the cloud did not answer.
    cloud: Option<Result<Vec<Value>, String>>,
}

pub struct Xfer {
    world: String,
    name: String,
    to: String,
    mv: bool,
}

#[derive(Default)]
pub struct WorldsState {
    id: String,
    data: Option<Value>,
    asked: bool,
    icons: HashMap<String, Arc<[u8]>>,
    hist: Option<History>,
    xfer: Option<Xfer>,
    /// title, text, button, danger, channel, argument
    confirm: Option<(String, String, String, bool, String, Value)>,
}

fn reload(app: &mut GlassApp) {
    let id = app.views.wl.id.clone();
    app.views.wl.asked = true;
    app.sh.call(&format!("wl_list:{id}"), "worlds:list", json!({"id": id}));
}

/// Something changed the worlds elsewhere (a download, a version change).
pub fn stale(app: &mut GlassApp) {
    app.views.wl.stale();
}

impl WorldsState {
    pub fn stale(&mut self) {
        self.asked = false;
    }
}

fn load_hist(app: &mut GlassApp, world: &str, key: &str) {
    let id = app.views.wl.id.clone();
    app.sh.call(&format!("wl_copies:{world}"), "worlds:copies", json!({"id": id, "world": world}));
    if !key.is_empty() {
        app.sh.call(&format!("wl_cloud:{world}"), "sync:history", json!({"key": key}));
    }
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let d = &v["data"];
    let err = v["error"].as_str().unwrap_or("Error").to_string();
    let (kind, arg) = key.split_once(':').unwrap_or((key, ""));
    match kind {
        "wl_list" => {
            if arg == app.views.wl.id {
                if ok {
                    app.views.wl.icons = d["worlds"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|w| {
                                    use base64::Engine;
                                    let b = base64::engine::general_purpose::STANDARD.decode(s(w, "icon").strip_prefix("data:image/png;base64,")?).ok()?;
                                    Some((s(w, "folder").to_string(), b.into()))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    app.views.wl.data = Some(d.clone());
                } else {
                    app.views.wl.data = Some(json!({"worlds": [], "deleted": []}));
                    app.sh.toast(err, "error");
                }
            }
        }
        "wl_copies" => {
            if let Some(h) = app.views.wl.hist.as_mut().filter(|h| s(&h.world, "folder") == arg) {
                h.local = d.as_array().cloned().unwrap_or_default();
            }
        }
        "wl_cloud" => {
            if let Some(h) = app.views.wl.hist.as_mut().filter(|h| s(&h.world, "folder") == arg) {
                h.cloud = Some(if ok { Ok(d.as_array().cloned().unwrap_or_default()) } else { Err(err) });
            }
        }
        // anything that changed something: say what and refresh
        _ => {
            if ok {
                let msg = match kind {
                    "wl_backup" => "A copy of the world is saved.",
                    "wl_restore" => "The world is back in the chosen state. The previous one is among the copies.",
                    "wl_delete" => "The world was deleted. A copy is kept – you can restore it below.",
                    "wl_xfer" => "The world is in its new place.",
                    "wl_datapack" => "Data pack added. It starts working the next time you open the world.",
                    _ => "",
                };
                if !msg.is_empty() {
                    app.sh.toast(msg, "ok");
                }
            } else {
                app.sh.toast(err.replace("LOCAL_CHANGES: ", ""), "error");
            }
            reload(app);
            let open = app.views.wl.hist.as_ref().map(|h| (s(&h.world, "folder").to_string(), String::new()));
            if let Some((w, k)) = open {
                load_hist(app, &w, &k);
            }
        }
    }
}

fn mode_label(m: &str) -> &'static str {
    match m {
        "survival" => "Survival",
        "creative" => "Creative",
        "adventure" => "Adventure",
        "spectator" => "Spectator",
        "hardcore" => "Hardcore",
        _ => "",
    }
}


pub fn show(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id").to_string();
    if app.views.wl.id != id {
        app.views.wl = WorldsState { id: id.clone(), ..Default::default() };
    }
    if !app.views.wl.asked {
        reload(app);
    }
    let pl = app.sh.lang_pl();
    ui.spacing_mut().item_spacing.y = 10.0;
    let Some(data) = app.views.wl.data.clone() else {
        text(ui, "Loading worlds…", 14.0, MUTED);
        return;
    };
    let worlds = data["worlds"].as_array().cloned().unwrap_or_default();
    let deleted = data["deleted"].as_array().cloned().unwrap_or_default();
    let busy = app.sh.running.is_some() || app.sh.launching.is_some();
    // screenshot hook: GLASS_MODAL=worldhist|worldxfer
    if let (Ok(m), Some(w)) = (std::env::var("GLASS_MODAL"), worlds.first()) {
        if m == "worldhist" && app.views.wl.hist.is_none() {
            app.views.wl.hist = Some(History { world: w.clone(), local: vec![], cloud: None });
            load_hist(app, s(w, "folder"), s(w, "cloudKey"));
        } else if m == "worldxfer" && app.views.wl.xfer.is_none() {
            app.views.wl.xfer = Some(Xfer { world: s(w, "folder").into(), name: s(w, "name").into(), to: "atm9".into(), mv: true });
        }
    }
    if worlds.is_empty() && deleted.is_empty() {
        empty_small(ui, false, "compass", "No worlds yet", "Create a world in the game and it will show up here – with copies, history and one-click play.", None);
        return;
    }
    for w in &worlds {
        row(app, ui, &id, w, busy, pl);
    }
    if !deleted.is_empty() {
        ui.add_space(14.0);
        h2(ui, "Deleted worlds", 18.0);
        for w in &deleted {
            let (r, _) = card(ui, 58.0);
            let mut rr = right(ui, r);
            if btn("Restore").icon("history").small().enabled(!busy).show(&mut rr).clicked() {
                app.views.wl.hist = Some(History { world: w.clone(), local: vec![], cloud: Some(Ok(vec![])) });
                load_hist(app, s(w, "folder"), "");
            }
            let g = one_line(ui.painter(), s(w, "folder"), bold(14.5), MUTED, r.width() - 260.0);
            ui.painter().galley(pos2(r.left() + 16.0, r.top() + 10.0), g, MUTED);
            let sub = tr(&format!("last copy: {}", super::saves::fmt_when(n(w, "lastCopy") as f64, pl))).into_owned();
            let g = one_line(ui.painter(), &sub, body(12.5), FAINT, r.width() - 260.0);
            ui.painter().galley(pos2(r.left() + 16.0, r.top() + 31.0), g, FAINT);
        }
    }
    history(app, ui.ctx(), &id, pl, busy);
    xfer(app, ui.ctx(), &id);
    confirm(app, ui.ctx());
}

fn card(ui: &mut Ui, h: f32) -> (Rect, bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let hov = ui.rect_contains_pointer(r);
    ui.painter().rect_filled(r, 9u8, rgba(22, 25, 49, 0.55));
    ui.painter().rect_stroke(r, 9u8, egui::Stroke::new(1.0, if hov { rgba(154, 123, 255, 0.35) } else { white(0.09) }), egui::StrokeKind::Inside);
    (r, hov)
}

fn right(ui: &mut Ui, r: Rect) -> Ui {
    let mut u = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(r.left() + 200.0, r.top()), pos2(r.right() - 14.0, r.bottom()))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    u.spacing_mut().item_spacing.x = 10.0;
    u
}

fn row(app: &mut GlassApp, ui: &mut Ui, id: &str, w: &Value, busy: bool, pl: bool) {
    let folder = s(w, "folder").to_string();
    let (r, _) = card(ui, 72.0);
    let ib = Rect::from_min_size(pos2(r.left() + 12.0, r.center().y - 24.0), vec2(48.0, 48.0));
    match app.views.wl.icons.get(&folder) {
        Some(b) => egui::Image::from_bytes(format!("bytes://world/{id}/{folder}/{}.png", b.len()), egui::load::Bytes::Shared(b.clone())).corner_radius(7).paint_at(ui, ib),
        None => {
            sink(ui.painter(), ib, 7.0, Color32::from_rgb(0x12, 0x15, 0x2b));
            paint_icon(ui, Rect::from_center_size(ib.center(), vec2(22.0, 22.0)), "compass", DIAMOND);
        }
    }
    let mut rr = right(ui, r);
    let more = icon_btn(&mut rr, "more", 36.0);
    let menu = ui.id().with(("world_menu", &folder));
    if more.clicked() {
        menu_open(ui.ctx(), menu, true);
    }
    if btn("Play").icon("play").primary().enabled(!busy).show(&mut rr).on_hover_text(tr("Starts the game straight in this world (Minecraft 1.20 and newer)")).clicked() {
        super::play(app, json!({"id": id, "world": folder}));
    }
    if n(w, "copies") > 0 {
        chip(&mut rr, &plural(n(w, "copies"), "copy", "copies"), ChipKind::Plain);
    }
    let edge = rr.min_rect().left();
    let tx = ib.right() + 14.0;
    let tw = (edge - 14.0 - tx).max(60.0);
    let g = one_line(ui.painter(), s(w, "name"), heading(16.0), TEXT, tw);
    ui.painter().galley(pos2(tx, r.top() + 13.0), g, TEXT);
    let mut parts: Vec<String> = vec![];
    if !mode_label(s(w, "mode")).is_empty() {
        parts.push(tr(mode_label(s(w, "mode"))).into_owned());
    }
    if !s(w, "version").is_empty() {
        parts.push(s(w, "version").to_string());
    }
    parts.push(super::saves::fmt_when(n(w, "lastPlayed") as f64, pl));
    parts.push(super::settings::fmt_bytes(n(w, "size") as f64));
    let g = one_line(ui.painter(), &parts.join(" · "), body(12.5), FAINT, tw);
    ui.painter().galley(pos2(tx, r.top() + 39.0), g, FAINT);

    let mut items: Vec<(&str, String, bool)> = vec![
        ("history", "Copies and history…".into(), false),
        ("copy", "Save a copy now".into(), false),
        ("arrow-up", "Copy or move to another instance…".into(), false),
        ("plus", "Add a data pack…".into(), false),
        ("folder", "Open world folder".into(), false),
        ("trash", "Delete world…".into(), true),
    ];
    if cfg!(windows) {
        items.insert(4, ("external", "Create desktop shortcut".into(), false));
    }
    let Some(i) = popup_menu(ui.ctx(), menu, more.rect, &items) else { return };
    match items[i].0 {
        "history" => {
            let key = s(w, "cloudKey").to_string();
            app.views.wl.hist = Some(History { world: w.clone(), local: vec![], cloud: if key.is_empty() { Some(Ok(vec![])) } else { None } });
            load_hist(app, &folder, &key);
        }
        "copy" => app.sh.call("wl_backup", "worlds:backup", json!({"id": id, "world": folder})),
        "arrow-up" => app.views.wl.xfer = Some(Xfer { world: folder, name: s(w, "name").into(), to: app.sh.instances.iter().find(|i| s(i, "id") != id).map(|i| s(i, "id").to_string()).unwrap_or_else(|| id.to_string()), mv: false }),
        "plus" => app.sh.call("wl_datapack", "worlds:datapack", json!({"id": id, "world": folder})),
        "external" => app.sh.call("sf_shortcut", "shortcut:create", json!({"id": id, "world": folder, "name": s(w, "name")})),
        "folder" => app.sh.call("noop", "worlds:open", json!({"id": id, "world": folder})),
        _ => app.views.wl.confirm = Some(("Delete this world?".into(), format!("“{}” disappears from the game. A copy of its current state is kept, so you can restore it from this tab.", s(w, "name")), "Delete".into(), true, "worlds:delete".into(), json!({"id": id, "world": folder}))),
    }
}

fn history(app: &mut GlassApp, ctx: &egui::Context, id: &str, pl: bool, busy: bool) {
    if app.views.wl.confirm.is_some() {
        return;
    }
    let Some(h) = app.views.wl.hist.as_ref() else { return };
    let (world, local, cloud) = (h.world.clone(), h.local.clone(), h.cloud.clone());
    let folder = s(&world, "folder").to_string();
    let name = if s(&world, "name").is_empty() { folder.clone() } else { s(&world, "name").to_string() };
    let mut ask = None;
    let mut rm = None;
    let mut close = false;
    let closed = modal(ctx, "m_world_hist", 700.0, |ui| {
        h2(ui, &name, 24.0);
        text_wrap(ui, "The launcher copies worlds by itself before a modpack update, a version change and every restore. Restoring always copies the current state first, so nothing is lost.", 13.5, MUTED);
        egui::ScrollArea::vertical().id_salt("wh").max_height(360.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            clbl(ui, "On this computer");
            if local.is_empty() {
                text(ui, "No copies yet.", 13.5, FAINT);
            }
            for c in &local {
                let (r, _) = card(ui, 54.0);
                let mut rr = right(ui, r);
                if icon_btn(&mut rr, "trash", 34.0).on_hover_text(tr("Delete this copy")).clicked() {
                    rm = Some(s(c, "id").to_string());
                }
                if btn("Restore").icon("history").small().enabled(!busy).show(&mut rr).clicked() {
                    ask = Some(("worlds:restore", json!({"id": id, "world": folder, "copy": s(c, "id")}), super::saves::fmt_when(n(c, "created") as f64, pl)));
                }
                let g = one_line(ui.painter(), &super::saves::fmt_when(n(c, "created") as f64, pl), bold(14.0), TEXT, r.width() - 240.0);
                ui.painter().galley(pos2(r.left() + 14.0, r.top() + 8.0), g, TEXT);
                let sub = format!("{} · {}", tr(s(c, "reason")), super::settings::fmt_bytes(n(c, "size") as f64));
                let g = one_line(ui.painter(), &sub, body(12.5), FAINT, r.width() - 240.0);
                ui.painter().galley(pos2(r.left() + 14.0, r.top() + 29.0), g, FAINT);
            }
            match &cloud {
                Some(Ok(l)) if l.is_empty() => {}
                None => {
                    clbl(ui, "In the cloud (GitHub)");
                    text(ui, "Loading…", 13.5, FAINT);
                }
                Some(Err(e)) => {
                    clbl(ui, "In the cloud (GitHub)");
                    text_wrap(ui, e.clone(), 13.0, EMBER);
                }
                Some(Ok(l)) => {
                    ui.add_space(6.0);
                    clbl(ui, "In the cloud (GitHub)");
                    for c in l {
                        let (r, _) = card(ui, 54.0);
                        let mut rr = right(ui, r);
                        if btn("Restore").icon("cloud-down").small().enabled(!busy).show(&mut rr).clicked() {
                            ask = Some(("sync:pull", json!({"key": s(&world, "cloudKey"), "instId": id, "confirmOverwrite": true, "at": s(c, "commit")}), super::saves::fmt_when(n(c, "date") as f64, pl)));
                        }
                        let g = one_line(ui.painter(), &super::saves::fmt_when(n(c, "date") as f64, pl), bold(14.0), TEXT, r.width() - 240.0);
                        ui.painter().galley(pos2(r.left() + 14.0, r.top() + 8.0), g, TEXT);
                        let g = one_line(ui.painter(), s(c, "device"), body(12.5), FAINT, r.width() - 240.0);
                        ui.painter().galley(pos2(r.left() + 14.0, r.top() + 29.0), g, FAINT);
                    }
                }
            }
        });
        modal_foot(ui, |ui| {
            if btn("Close").show(ui).clicked() {
                close = true;
            }
        });
    });
    if let Some(c) = rm {
        app.sh.call("wl_rmcopy", "worlds:deleteCopy", json!({"id": id, "world": folder, "copy": c}));
    }
    if let Some((ch, arg, when)) = ask {
        app.views.wl.confirm = Some(("Restore this world?".into(), format!("“{name}” will go back to its state from {when}. The current state is copied first."), "Restore".into(), false, ch.into(), arg));
    }
    if closed || close {
        app.views.wl.hist = None;
    }
}

fn xfer(app: &mut GlassApp, ctx: &egui::Context, id: &str) {
    let Some(mut x) = app.views.wl.xfer.take() else { return };
    let insts = app.sh.instances.clone();
    let mut act = 0;
    let closed = modal(ctx, "m_world_xfer", 560.0, |ui| {
        h2(ui, &x.name, 24.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            clbl(ui, "Target instance");
            let items: Vec<(&str, String)> = insts.iter().map(|i| (s(i, "id"), format!("{}\t{} · {}", s(i, "name"), s(i, "mcVersion"), loader_label(i)))).collect();
            dropdown(ui, "xfer_inst", &items, &mut x.to, 0.0);
        });
        if x.to != id {
            check_row(ui, &mut x.mv, "Move instead of copying");
        }
        let v = |i: &str| insts.iter().find(|x| s(x, "id") == i).map(|x| s(x, "mcVersion").to_string()).unwrap_or_default();
        if v(id) != v(&x.to) {
            notice_box(ui, "alert", &format!("The target instance has Minecraft {}. A world opened in another version may change for good, so copying is safer than moving.", v(&x.to)), false);
        }
        modal_foot(ui, |ui| {
            if btn(if x.mv && x.to != id { "Move" } else { "Copy" }).primary().show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        app.sh.call("wl_xfer", "worlds:transfer", json!({"id": id, "world": x.world, "to": x.to, "move": x.mv && x.to != id}));
    } else if !closed && act == 0 {
        app.views.wl.xfer = Some(x);
    }
}

fn confirm(app: &mut GlassApp, ctx: &egui::Context) {
    let Some((title, body, label, danger, ch, arg)) = app.views.wl.confirm.clone() else { return };
    match ask_modal(ctx, "m_world_ask", &title, &[body], &label, danger, Some(if danger { "trash" } else { "history" }), None, false) {
        Some(true) => {
            app.views.wl.confirm = None;
            app.sh.call(if danger { "wl_delete" } else { "wl_restore" }, &ch, arg);
        }
        Some(false) => app.views.wl.confirm = None,
        None => {}
    }
}
