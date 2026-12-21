//! Instance page: mods / shaders / resource packs, screenshots, snapshots and settings.
use std::collections::HashMap;

use egui::{pos2, vec2, Color32, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{hsl, GlassApp, View};
use super::common::*;
use super::settings::{fmt_bytes, fmt_gb};

#[derive(Default, Clone)]
pub struct InstSettings {
    pub id: String,
    pub name: String,
    pub ram: f64,
    pub args: String,
    pub w: String,
    pub h: String,
    pub fs: bool,
    pub java: String,
    pub env: String,
    pub pre: String,
    pub post: String,
    pub dirty: bool,
}

#[derive(Default)]
pub struct InstState {
    pub id: String,
    pub tab: String,
    pub filter: String,
    pub mods: HashMap<String, Vec<Value>>,
    pub snaps: HashMap<String, Vec<Value>>,
    pub shots: HashMap<String, Vec<Value>>,
    pub thumbs: HashMap<String, Option<std::sync::Arc<[u8]>>>,
    pub sel: std::collections::HashSet<String>,
    pub settings: Option<InstSettings>,
    pub snap_reason: String,
    pub confirm: Option<(String, String, String)>, // (kind, id, label)
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let mut p = key.splitn(2, ':');
    let kind = p.next().unwrap_or("");
    let id = p.next().unwrap_or("").to_string();
    match kind {
        "ins_mods" => {
            if ok {
                app.views.inst.mods.insert(id, v["data"].as_array().cloned().unwrap_or_default());
            }
        }
        "ins_snaps" => {
            app.views.inst.snaps.insert(id, if ok { v["data"].as_array().cloned().unwrap_or_default() } else { vec![] });
        }
        "ins_shots" => {
            app.views.inst.shots.insert(id, if ok { v["data"].as_array().cloned().unwrap_or_default() } else { vec![] });
        }
        "ins_thumb" => {
            // id = "<instance>|<file>"
            use base64::Engine;
            let bytes = v["data"].as_str().and_then(|d| d.split_once(',')).and_then(|(_, b)| base64::engine::general_purpose::STANDARD.decode(b).ok());
            app.views.inst.thumbs.insert(id, bytes.map(|b| b.into()));
        }
        "ins_reload" => {
            // after a mutation: refresh everything shown
            let cur = app.views.inst.id.clone();
            if ok {
                if let Some(t) = v["data"].as_str() {
                    app.sh.toast(t.to_string(), "ok");
                }
            } else {
                app.sh.toast(v["error"].as_str().unwrap_or("Error").replace("LOCAL_CHANGES: ", ""), "error");
            }
            app.views.inst.snaps.remove(&cur);
            load_mods(app, &cur);
        }
        _ => {}
    }
}

fn load_mods(app: &mut GlassApp, id: &str) {
    app.sh.call(&format!("ins_mods:{id}"), "mods:list", json!({"id": id}));
}

pub fn show(app: &mut GlassApp, ui: &mut Ui, id: &str) {
    let Some(inst) = app.sh.instances.iter().find(|i| s(i, "id") == id).cloned() else {
        app.sh.goto = Some(View::Library);
        return;
    };
    if app.views.inst.id != id {
        app.views.inst = InstState { id: id.to_string(), tab: std::env::var("GLASS_TAB").unwrap_or_else(|_| "mod".into()), ..Default::default() };
        load_mods(app, id);
    }
    // back
    ui.add_space(6.0);
    if btn("Library").icon("back").ghost().small().show(ui).clicked() {
        app.sh.goto = Some(View::Library);
    }
    ui.add_space(8.0);
    head(app, ui, &inst);
    ui.add_space(16.0);
    tabs(app, ui, &inst);
    ui.add_space(14.0);
    match app.views.inst.tab.clone().as_str() {
        "settings" => settings(app, ui, &inst),
        "snapshots" => snapshots(app, ui, &inst),
        "screens" => screens(app, ui, &inst),
        k => content(app, ui, &inst, k),
    }
    confirm(app, ui.ctx());
}

fn head(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id").to_string();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 108.0), Sense::hover());
    let hue = accent_of(inst);
    glass(ui.painter(), rect, 16.0);
    glow(&ui.painter().with_clip_rect(rect), pos2(rect.left() + 80.0, rect.top()), 260.0, hsl(hue, 80.0, 55.0, 0.20));
    let lr = Rect::from_min_size(pos2(rect.left() + 22.0, rect.center().y - 36.0), vec2(72.0, 72.0));
    let url = s(inst, "logo");
    gradient_rrect(ui.painter(), lr, 16.0, 135.0, &[(0.0, hsl(hue, 70.0, 52.0, 1.0)), (1.0, hsl(hue + 40.0, 70.0, 38.0, 1.0))]);
    ui.painter().text(lr.center(), egui::Align2::CENTER_CENTER, s(inst, "name").chars().next().unwrap_or('?').to_uppercase().to_string(), heading(30.0), Color32::WHITE);
    if !url.is_empty() {
        app.sh.image(ui, url, lr, 16.0, false);
    }
    let x = lr.right() + 18.0;
    let g = ui.painter().layout_no_wrap(s(inst, "name").to_string(), heading(26.0), TEXT);
    ui.painter().galley(pos2(x, rect.top() + 16.0), g, TEXT);
    let mut cr = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, rect.top() + 52.0), vec2(rect.width() - 360.0, 26.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    if !s(inst, "group").is_empty() {
        chip(&mut cr, s(inst, "group"), ChipKind::Diamond);
    }
    chip(&mut cr, s(inst, "mcVersion"), ChipKind::Accent);
    chip(&mut cr, &loader_label(inst), if inst.get("loader").map(|l| l.is_object()).unwrap_or(false) { ChipKind::Diamond } else { ChipKind::Plain });
    chip(&mut cr, origin_label(s(inst, "origin")), ChipKind::Plain);
    let played = n(inst, "playSeconds");
    let line = format!("{}{}", rel_time(n(inst, "lastPlayed")), if played > 0 { format!(" · {}h {}m played in total", played / 3600, played % 3600 / 60) } else { String::new() });
    let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&line).into_owned(), bold(12.5), FAINT);
    ui.painter().galley(pos2(x, rect.bottom() - 26.0), g, FAINT);
    let running = app.sh.running.as_deref() == Some(id.as_str());
    let busy = app.sh.running.is_some() || app.sh.launching.is_some();
    let ar = Rect::from_min_size(pos2(rect.right() - 230.0, rect.center().y - 22.0), vec2(210.0, 44.0));
    let mut ch = ui.new_child(egui::UiBuilder::new().max_rect(ar).layout(egui::Layout::right_to_left(egui::Align::Center)));
    if btn("").icon("more").show(&mut ch).clicked() {
        menu_open(ui.ctx(), ui.id().with("inst_more"), true);
    }
    if running {
        if btn("Stop game").icon("stop").danger().show(&mut ch).clicked() {
            app.sh.call("noop", "instance:stop", Value::Null);
        }
    } else if btn("Play").icon("play").primary().big().enabled(!busy).show(&mut ch).clicked() {
        app.sh.launching = Some(id.clone());
        app.views.game_ready = false;
        app.sh.goto = Some(View::Game);
        app.sh.call("play", "instance:play", json!({"id": id}));
    }
    let items: Vec<(&str, String, bool)> = vec![
        ("gem", "Appearance and group…".into(), false),
        ("copy", "Duplicate…".into(), false),
        ("folder", "Open game folder".into(), false),
        ("wrench", "Verify and repair files".into(), false),
        ("trash", "Delete instance".into(), true),
    ];
    if let Some(i) = popup_menu(ui.ctx(), ui.id().with("inst_more"), Rect::from_min_size(pos2(ar.left(), ar.center().y), vec2(44.0, 20.0)), &items) {
        match i {
            0 => app.views.pending_menu = Some((1, id.clone())),
            1 => app.views.pending_menu = Some((2, id.clone())),
            2 => app.sh.call("noop", "instance:folder", json!({"id": id})),
            3 => app.sh.call("repair", "instance:repair", json!({"id": id})),
            _ => app.views.confirm_delete = Some(id.clone()),
        }
    }
}

fn tabs(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id");
    let rows = app.views.inst.mods.get(id).cloned().unwrap_or_default();
    let cnt = |k: &str| rows.iter().filter(|r| s(r, "kind") == k).count();
    let tabs = [("mod", "Mods", cnt("mod")), ("shader", "Shaders", cnt("shader")), ("resourcepack", "Resource packs", cnt("resourcepack")), ("screens", "Screenshots", 0), ("snapshots", "Snapshots", 0), ("settings", "Settings", 0)];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (k, label, c) in tabs {
            let on = app.views.inst.tab == k;
            let text_ = if c > 0 { format!("{label}  {c}") } else { label.to_string() };
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&text_).into_owned(), bold(14.0), if on { Color32::WHITE } else { MUTED });
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 32.0, 38.0), Sense::click());
            if on {
                gradient_rrect(ui.painter(), r, 10.0, 135.0, &[(0.0, rgba(0x7a, 0x5c, 0xff, 0.45)), (1.0, rgba(0x4d, 0xe3, 0xd0, 0.25))]);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, 10u8, white(0.06));
            }
            let col = if on { Color32::WHITE } else if resp.hovered() { TEXT } else { MUTED };
            ui.painter().galley(pos2(r.left() + 16.0, r.center().y - g.size().y / 2.0), g, col);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                app.views.inst.tab = k.to_string();
                app.views.inst.filter.clear();
                app.views.inst.sel.clear();
                if k == "snapshots" && !app.views.inst.snaps.contains_key(id) {
                    app.sh.call(&format!("ins_snaps:{id}"), "snapshot:list", json!({"id": id}));
                }
                if k == "screens" && !app.views.inst.shots.contains_key(id) {
                    app.sh.call(&format!("ins_shots:{id}"), "screens:list", json!({"id": id}));
                }
                if k == "settings" {
                    app.views.inst.settings = None;
                }
            }
        }
    });
}

fn content(app: &mut GlassApp, ui: &mut Ui, inst: &Value, kind: &str) {
    let id = s(inst, "id").to_string();
    let all: Vec<Value> = app.views.inst.mods.get(&id).map(|v| v.iter().filter(|r| s(r, "kind") == kind).cloned().collect()).unwrap_or_default();
    let (word, sub, add_label) = match kind {
        "mod" => ("mods", "mods", "Add mods"),
        "shader" => ("shaders", "shaders", "Add shaders"),
        _ => ("resource packs", "resourcepacks", "Add resource packs"),
    };
    let mut browse = false;
    if kind == "mod" {
        super::pack_updates::ensure_banner(app, &id);
        super::pack_updates::banner(app, ui, &id);
    }
    ui.horizontal(|ui| {
        let w = ui.available_width() - if kind == "mod" && !all.is_empty() { 440.0 } else { 330.0 };
        if !all.is_empty() {
            field_ex(ui, &mut app.views.inst.filter, "Filter list…", w, false, Some("search"));
        } else {
            ui.add_space(w);
        }
        if kind == "mod" && !all.is_empty() && btn("Updates").icon("arrow-up").show(ui).clicked() {
            super::pack_updates::open_mods(app, inst);
        }
        if btn("Folder").icon("folder").show(ui).clicked() {
            app.sh.call("noop", "instance:folder", json!({"id": id, "sub": sub}));
        }
        if btn(add_label).icon("plus").primary().show(ui).clicked() {
            browse = true;
        }
    });
    if browse {
        app.views.disc.kind = kind.to_string();
        app.views.disc.key.clear();
        app.sh.goto = Some(View::Discover);
    }
    ui.add_space(12.0);
    if kind == "mod" && inst.get("loader").map(|l| !l.is_object()).unwrap_or(true) {
        panel(ui, 16.0, |ui| text_wrap(ui, "This instance has no loader (vanilla Minecraft), so mods will not work in it. Create a new instance with Fabric, Quilt, Forge or NeoForge.", 13.5, MUTED));
        ui.add_space(10.0);
    }
    if all.is_empty() {
        panel(ui, 30.0, |ui| {
            ui.vertical_centered(|ui| {
                h2(ui, &format!("No {word} yet"), 18.0);
                text(ui, "You can search for them on CurseForge or Modrinth – the launcher picks versions that match this instance.", 13.5, MUTED);
            });
        });
        return;
    }
    let q = app.views.inst.filter.to_lowercase();
    let vis: Vec<&Value> = all.iter().filter(|r| q.is_empty() || format!("{} {}", s(r, "name"), s(r, "fileName")).to_lowercase().contains(&q)).collect();
    let off = all.iter().filter(|r| !b(r, "enabled")).count();
    text(ui, format!("{} {}{}", all.len(), word, if off > 0 { format!(", disabled: {off}") } else { String::new() }), 12.5, FAINT);
    ui.add_space(8.0);
    let sel_n = app.views.inst.sel.len();
    if sel_n > 0 {
        let mut act: Option<&str> = None;
        ui.horizontal(|ui| {
            text_bold(ui, format!("Selected: {sel_n}"), 13.5, TEXT);
            if btn("Enable").small().show(ui).clicked() {
                act = Some("enable");
            }
            if btn("Disable").small().show(ui).clicked() {
                act = Some("disable");
            }
            if btn("Delete").small().danger().show(ui).clicked() {
                act = Some("remove");
            }
            if btn("Deselect").small().ghost().show(ui).clicked() {
                app.views.inst.sel.clear();
            }
        });
        if let Some(a) = act {
            let items: Vec<Value> = app.views.inst.sel.iter().map(|k| { let (f, n) = k.split_once('/').unwrap_or(("", k)); json!({"folder": f, "fileName": n}) }).collect();
            app.views.inst.sel.clear();
            app.sh.call("ins_reload", "mods:bulk", json!({"id": id, "action": a, "items": items}));
        }
        ui.add_space(8.0);
    }
    for r in vis {
        let key = format!("{}/{}", s(r, "folder"), s(r, "fileName"));
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
        glass(ui.painter(), rect, 12.0);
        let enabled = b(r, "enabled");
        let mut picked = app.views.inst.sel.contains(&key);
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(rect.left() + 12.0, rect.center().y - 11.0), vec2(24.0, 22.0))));
        if checkbox(&mut cui, &mut picked).changed() {
            if picked {
                app.views.inst.sel.insert(key.clone());
            } else {
                app.views.inst.sel.remove(&key);
            }
        }
        let lr = Rect::from_min_size(pos2(rect.left() + 46.0, rect.center().y - 20.0), vec2(40.0, 40.0));
        let hue = hue_of(s(r, "name"));
        gradient_rrect(ui.painter(), lr, 10.0, 135.0, &[(0.0, hsl(hue, 60.0, 45.0, if enabled { 1.0 } else { 0.4 })), (1.0, hsl(hue + 40.0, 60.0, 35.0, if enabled { 1.0 } else { 0.4 }))]);
        ui.painter().text(lr.center(), egui::Align2::CENTER_CENTER, s(r, "name").chars().next().unwrap_or('?').to_uppercase().to_string(), heading(16.0), Color32::WHITE);
        if !s(r, "icon").is_empty() {
            app.sh.image(ui, s(r, "icon"), lr, 10.0, false);
        }
        let tx = lr.right() + 12.0;
        let col = if enabled { TEXT } else { FAINT };
        let clip = Rect::from_min_max(pos2(tx, rect.top()), pos2(rect.right() - 330.0, rect.bottom()));
        let pp = ui.painter().with_clip_rect(clip);
        let g = pp.layout_no_wrap(s(r, "name").to_string(), bold(14.0), col);
        pp.galley(pos2(tx, rect.top() + 12.0), g, col);
        let sub_t = [s(r, "version"), s(r, "fileName")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        let g = pp.layout_no_wrap(sub_t, bold(12.0), FAINT);
        pp.galley(pos2(tx, rect.top() + 34.0), g, FAINT);
        let mut rr = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.right() - 330.0, rect.top()), pos2(rect.right() - 12.0, rect.bottom()))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        rr.spacing_mut().item_spacing.x = 8.0;
        if btn("").icon("trash").ghost().small().show(&mut rr).clicked() {
            if b(r, "tracked") {
                app.sh.call("ins_reload", "mods:remove", json!({"id": id, "folder": s(r, "folder"), "fileName": s(r, "fileName")}));
            } else {
                app.views.inst.confirm = Some(("rm".into(), key.clone(), s(r, "fileName").into()));
            }
        }
        let mut en = enabled;
        if switch(&mut rr, &mut en).changed() {
            app.sh.call("ins_reload", "mods:toggle", json!({"id": id, "folder": s(r, "folder"), "fileName": s(r, "fileName"), "enabled": en}));
        }
        if n(r, "size") > 0 {
            chip(&mut rr, &fmt_bytes(n(r, "size") as f64), ChipKind::Plain);
        }
        if b(r, "missing") {
            chip(&mut rr, "file missing", ChipKind::Warn);
        }
        if b(r, "dep") {
            chip(&mut rr, "dependency", ChipKind::Plain);
        }
        if !s(r, "source").is_empty() {
            chip(&mut rr, if s(r, "source") == "modrinth" { "Modrinth" } else { "CurseForge" }, ChipKind::Plain);
        }
        ui.add_space(6.0);
    }
}

fn confirm(app: &mut GlassApp, ctx: &egui::Context) {
    let Some((kind, key, label)) = app.views.inst.confirm.clone() else { return };
    let id = app.views.inst.id.clone();
    let mut act = 0;
    let closed = modal(ctx, "m_inst_confirm", 480.0, |ui| {
        match kind.as_str() {
            "rm" => {
                h2(ui, "Delete file?", 20.0);
                text_wrap(ui, format!("“{label}” was added manually – once deleted it cannot be restored automatically."), 13.5, MUTED);
            }
            "restore" => {
                h2(ui, "Restore this snapshot?", 20.0);
                text_wrap(ui, "Mods, configuration and options will go back to that state. The current state is saved as a snapshot first.", 13.5, MUTED);
            }
            _ => {}
        }
        ui.horizontal(|ui| {
            let danger = kind == "rm";
            let b_ = btn(if kind == "rm" { "Delete" } else { "Restore" });
            if (if danger { b_.danger() } else { b_.primary() }).show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        if kind == "rm" {
            let (f, n_) = key.split_once('/').unwrap_or(("", &key));
            app.sh.call("ins_reload", "mods:remove", json!({"id": id, "folder": f, "fileName": n_}));
        } else {
            app.sh.call("ins_reload", "snapshot:restore", json!({"id": id, "snapshot": key}));
        }
    }
    if act != 0 || closed {
        app.views.inst.confirm = None;
    }
}

fn snapshots(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id").to_string();
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Instance snapshots", "A snapshot is a copy of the mods, configuration, shaders and game options (without worlds – those are in Saves). The launcher takes one by itself before updates.");
        ui.horizontal(|ui| {
            field(ui, &mut app.views.inst.snap_reason, "E.g. “Works with shaders”", ui.available_width() - 250.0);
            if btn("Take a snapshot now").icon("plus").primary().show(ui).clicked() {
                let reason = std::mem::take(&mut app.views.inst.snap_reason);
                app.sh.call("ins_reload", "snapshot:create", json!({"id": id, "reason": reason}));
            }
        });
    });
    ui.add_space(12.0);
    let Some(list) = app.views.inst.snaps.get(&id).cloned() else {
        text(ui, "Loading snapshots…", 13.5, MUTED);
        return;
    };
    if list.is_empty() {
        panel(ui, 26.0, |ui| {
            ui.vertical_centered(|ui| {
                h2(ui, "No snapshots", 18.0);
                text(ui, "They will appear here automatically at the first update.", 13.5, MUTED);
            });
        });
        return;
    }
    for sn in list {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
        glass(ui.painter(), rect, 12.0);
        let ib = Rect::from_min_size(pos2(rect.left() + 14.0, rect.center().y - 19.0), vec2(38.0, 38.0));
        ui.painter().rect_filled(ib, 10u8, white(0.06));
        paint_icon(ui, Rect::from_center_size(ib.center(), vec2(20.0, 20.0)), "history", DIAMOND);
        let title = if s(&sn, "reason").is_empty() { "Snapshot" } else { s(&sn, "reason") };
        let g = ui.painter().layout_no_wrap(title.to_string(), bold(14.0), TEXT);
        ui.painter().galley(pos2(ib.right() + 12.0, rect.top() + 11.0), g, TEXT);
        let when = chrono::DateTime::from_timestamp_millis(n(&sn, "created")).map(|d| d.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
        let g = ui.painter().layout_no_wrap(format!("{when} · {} mods · {}", n(&sn, "mods"), fmt_bytes(n(&sn, "size") as f64)), bold(12.0), FAINT);
        ui.painter().galley(pos2(ib.right() + 12.0, rect.top() + 34.0), g, FAINT);
        let mut rr = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.right() - 260.0, rect.top()), pos2(rect.right() - 12.0, rect.bottom()))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        if btn("").icon("trash").ghost().small().show(&mut rr).clicked() {
            app.sh.call("ins_reload", "snapshot:delete", json!({"id": id, "snapshot": s(&sn, "id")}));
        }
        if btn("Restore").enabled(app.sh.running.is_none()).show(&mut rr).clicked() {
            app.views.inst.confirm = Some(("restore".into(), s(&sn, "id").into(), String::new()));
        }
        if b(&sn, "manual") {
            chip(&mut rr, "manual", ChipKind::Plain);
        }
        ui.add_space(6.0);
    }
}

fn screens(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id").to_string();
    let list = app.views.inst.shots.get(&id).cloned();
    ui.horizontal(|ui| {
        if btn("Folder").icon("folder").show(ui).clicked() {
            app.sh.call("noop", "instance:folder", json!({"id": id, "sub": "screenshots"}));
        }
    });
    ui.add_space(10.0);
    match list {
        None => {
            text(ui, "Loading…", 13.5, MUTED);
        }
        Some(l) if l.is_empty() => {
            panel(ui, 26.0, |ui| {
                ui.vertical_centered(|ui| {
                    h2(ui, "No screenshots", 18.0);
                    text(ui, "Press F2 in the game – screenshots appear here.", 13.5, MUTED);
                });
            });
        }
        Some(l) => {
            let avail = ui.available_width();
            let cols = ((avail + 12.0) / 232.0).floor().max(1.0) as usize;
            let cw = (avail - 12.0 * (cols as f32 - 1.0)) / cols as f32;
            let ch = cw * 0.58;
            let mut open: Option<String> = None;
            for row in l.iter().take(200).collect::<Vec<_>>().chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for sc in row {
                        let name = s(sc, "name").to_string();
                        let (rect, resp) = ui.allocate_exact_size(vec2(cw, ch + 26.0), Sense::click());
                        let img = Rect::from_min_size(rect.min, vec2(cw, ch));
                        ui.painter().rect_filled(img, 10u8, white(0.05));
                        let tk = format!("{id}|{name}");
                        match app.views.inst.thumbs.get(&tk) {
                            Some(Some(b)) => {
                                let src = egui::ImageSource::Bytes { uri: format!("bytes://shot/{tk}").into(), bytes: egui::load::Bytes::Shared(b.clone()) };
                                egui::Image::new(src).corner_radius(10).fit_to_exact_size(img.size()).paint_at(ui, img);
                            }
                            Some(None) => {
                                paint_icon(ui, Rect::from_center_size(img.center(), vec2(24.0, 24.0)), "image", FAINT);
                            }
                            None => {
                                app.views.inst.thumbs.insert(tk.clone(), None);
                                app.sh.call(&format!("ins_thumb:{tk}"), "screens:thumb", json!({"id": id, "name": name}));
                            }
                        }
                        let when = sc["mtime"].as_i64().unwrap_or(0);
                        let g = ui.painter().layout_no_wrap(chrono::DateTime::from_timestamp_millis(when).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default(), bold(12.0), MUTED);
                        ui.painter().galley(pos2(rect.left() + 2.0, img.bottom() + 6.0), g, MUTED);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            open = Some(name);
                        }
                    }
                });
                ui.add_space(8.0);
            }
            if let Some(n) = open {
                app.sh.call("noop", "screens:open", json!({"id": id, "name": n}));
            }
        }
    }
}

fn load_settings(inst: &Value) -> InstSettings {
    InstSettings {
        id: s(inst, "id").into(),
        name: s(inst, "name").into(),
        ram: inst.get("ram").and_then(|x| x.as_f64()).unwrap_or(0.0),
        args: s(inst, "javaArgs").into(),
        w: if n(inst, "width") > 0 { n(inst, "width").to_string() } else { String::new() },
        h: if n(inst, "height") > 0 { n(inst, "height").to_string() } else { String::new() },
        fs: b(inst, "fullscreen"),
        java: s(inst, "javaPath").into(),
        env: s(inst, "env").into(),
        pre: s(inst, "preLaunch").into(),
        post: s(inst, "postExit").into(),
        dirty: false,
    }
}

fn settings(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id").to_string();
    if app.views.inst.settings.as_ref().map(|x| x.id != id).unwrap_or(true) {
        let mut st = load_settings(inst);
        if st.ram <= 0.0 {
            st.ram = app.sh.config["ram"].as_f64().unwrap_or(4096.0);
        }
        app.views.inst.settings = Some(st);
    }
    let mut st = app.views.inst.settings.clone().unwrap();
    let max = (app.sh.total_ram as f64).clamp(2048.0, 32768.0);
    let mut save = false;
    let w = (ui.available_width()).min(760.0);
    ui.allocate_ui(vec2(w, 10.0), |ui| {
        panel(ui, 22.0, |ui| {
            panel_head(ui, "Instance settings", "");
            ui.horizontal_wrapped(|ui| {
                chip(ui, &format!("Minecraft {}", s(inst, "mcVersion")), ChipKind::Accent);
                chip(ui, &loader_label(inst), ChipKind::Plain);
                chip(ui, &format!("Java {}", n(inst, "javaMajor")), ChipKind::Plain);
            });
            let mut d = false;
            lbl(ui, "Name");
            d |= field(ui, &mut st.name, "Instance name", 0.0).changed();
            ui.horizontal(|ui| {
                text_bold(ui, "RAM", 14.0, TEXT);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(fmt_gb(st.ram.min(max))).font(heading(20.0)).color(DIAMOND));
                });
            });
            let mut r = st.ram.min(max);
            if slider(ui, &mut r, 1024.0, max, 512.0, 0.0) {
                st.ram = r;
                d = true;
            }
            lbl(ui, "Additional Java arguments");
            d |= field(ui, &mut st.args, "Empty = global settings", 0.0).changed();
            lbl(ui, "Game window resolution");
            ui.horizontal(|ui| {
                d |= field(ui, &mut st.w, "width", 110.0).changed();
                text(ui, "×", 14.0, MUTED);
                d |= field(ui, &mut st.h, "height", 110.0).changed();
                d |= checkbox(ui, &mut st.fs).changed();
                text(ui, "Fullscreen", 13.5, TEXT);
            });
            lbl(ui, "Custom Java (optional)");
            d |= field(ui, &mut st.java, "Default: the launcher’s bundled Java", 0.0).changed();
            text_wrap(ui, format!("Empty = the launcher uses its own Java {} downloaded to the data folder.", n(inst, "javaMajor")), 12.5, FAINT);
            lbl(ui, "Environment variables (NAME=value, one per line)");
            d |= field(ui, &mut st.env, "e.g. __GL_THREADED_OPTIMIZATIONS=0", 0.0).changed();
            lbl(ui, "Command before the game starts (max 60 s)");
            d |= field(ui, &mut st.pre, "", 0.0).changed();
            lbl(ui, "Command after the game closes (max 120 s)");
            d |= field(ui, &mut st.post, "", 0.0).changed();
            if d {
                st.dirty = true;
            }
            ui.horizontal(|ui| {
                if btn("Save changes").primary().enabled(st.dirty).show(ui).clicked() {
                    save = true;
                }
                if st.dirty {
                    text(ui, "Unsaved changes", 12.5, FAINT);
                }
            });
        });
        ui.add_space(16.0);
        panel(ui, 22.0, |ui| {
            panel_head(ui, "Tools", "The check compares all Minecraft, Java, loader and mod files with the originals and downloads whatever is missing. It also runs automatically before every launch.");
            ui.horizontal_wrapped(|ui| {
                if btn("Verify and repair files").icon("wrench").show(ui).clicked() {
                    app.sh.call("repair", "instance:repair", json!({"id": id}));
                }
                if btn("Open game folder").icon("folder").show(ui).clicked() {
                    app.sh.call("noop", "instance:folder", json!({"id": id}));
                }
                if btn("Appearance and group").icon("gem").show(ui).clicked() {
                    app.views.pending_menu = Some((1, id.clone()));
                }
                if btn("Duplicate").icon("copy").show(ui).clicked() {
                    app.views.pending_menu = Some((2, id.clone()));
                }
                if btn("Delete instance").icon("trash").danger().show(ui).clicked() {
                    app.views.confirm_delete = Some(id.clone());
                }
            });
        });
    });
    if save {
        let num = |x: &str| x.trim().parse::<u64>().unwrap_or(0);
        let patch = json!({"name": st.name, "ram": st.ram as u64, "javaArgs": st.args, "width": num(&st.w), "height": num(&st.h), "fullscreen": st.fs, "javaPath": st.java, "env": st.env, "preLaunch": st.pre, "postExit": st.post});
        app.sh.call("noop", "instance:update", json!({"id": id, "patch": patch}));
        st.dirty = false;
        app.sh.toast("Saved.", "ok");
    }
    app.views.inst.settings = Some(st);
}
