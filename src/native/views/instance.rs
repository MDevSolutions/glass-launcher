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
    pub info: Option<(Value, Option<Value>, String)>, // (row, card, error)
    pub snap_modal: bool,
    pub shots_shown: usize,
    pub ram_hint: Option<Value>,
    pub snap_req: std::collections::HashSet<String>,
    pub shot_req: std::collections::HashSet<String>,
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
        "ins_ram" => {
            if ok {
                app.views.inst.ram_hint = Some(v["data"].clone());
            }
        }
        "ins_java" => {
            if ok {
                if let (Some(p), Some(st)) = (v["data"].as_str(), app.views.inst.settings.as_mut()) {
                    st.java = p.to_string();
                    st.dirty = true;
                }
            }
        }
        "ins_info" => {
            if let Some(i) = app.views.inst.info.as_mut() {
                if ok {
                    i.1 = Some(v["data"].clone());
                } else {
                    i.2 = v["error"].as_str().unwrap_or("network error").to_string();
                }
            }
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
            app.views.inst.snap_req.remove(&cur);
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
    let tab_now = app.views.inst.tab.clone();
    if tab_now == "snapshots" && !app.views.inst.snaps.contains_key(id) && !app.views.inst.snap_req.contains(id) {
        app.views.inst.snap_req.insert(id.to_string());
        app.sh.call(&format!("ins_snaps:{id}"), "snapshot:list", json!({"id": id}));
    }
    if tab_now == "screens" && !app.views.inst.shots.contains_key(id) && !app.views.inst.shot_req.contains(id) {
        app.views.inst.shot_req.insert(id.to_string());
        app.sh.call(&format!("ins_shots:{id}"), "screens:list", json!({"id": id}));
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    // `.back`: margin 6 0 12, padding 6 10 6 2, icon 18 + gap 6
    ui.add_space(6.0);
    {
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Library").into_owned(), bold(14.0), MUTED);
        let (r, resp) = ui.allocate_exact_size(vec2(2.0 + 18.0 + 6.0 + g.size().x + 10.0, 33.0), Sense::click());
        let col = if resp.hovered() { Color32::WHITE } else { MUTED };
        paint_icon(ui, Rect::from_center_size(pos2(r.left() + 2.0 + 9.0, r.center().y), vec2(18.0, 18.0)), "back", col);
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Library").into_owned(), bold(14.0), col);
        ui.painter().galley(pos2(r.left() + 26.0, r.center().y - g.size().y / 2.0), g, col);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.sh.goto = Some(View::Library);
        }
    }
    ui.add_space(12.0);
    head(app, ui, &inst);
    ui.add_space(12.0);
    tabs(app, ui, &inst);
    ui.add_space(26.0);
    ui.spacing_mut().item_spacing.y = 8.0;
    match app.views.inst.tab.clone().as_str() {
        "settings" => settings(app, ui, &inst),
        "snapshots" => snapshots(app, ui, &inst),
        "screens" => screens(app, ui, &inst),
        k => content(app, ui, &inst, k),
    }
    confirm(app, ui.ctx());
    mod_info(app, ui.ctx());
}

fn head(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id").to_string();
    // `.inst-head`: padding 16 22, logo 76, gap 18, h1 28px, chips, played line
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 127.9), Sense::hover());
    let hue = accent_of(inst);
    glass(ui.painter(), rect, 12.0);
    {
        let clip = ui.painter().with_clip_rect(rect.shrink(1.0));
        super::super::theme::ellipse_wash(&clip, pos2(rect.left() + 1.0, rect.top() + 1.0), 520.0 * 0.7, 200.0 * 0.7, hsl(hue, 70.0, 45.0, 0.32));
    }
    let lr = Rect::from_min_size(pos2(rect.left() + 23.0, rect.top() + 26.0), vec2(76.0, 76.0));
    super::library::paint_logo_ex(app, ui, lr, inst, hue, 11.0, 5.0, 8.0, 34.0, 30.0);
    let x = lr.right() + 18.0;
    let ty = rect.top() + 17.0;
    let g = ui.painter().layout_no_wrap(s(inst, "name").to_string(), heading(28.0), TEXT);
    ui.painter().galley(pos2(x, ty + (32.2 - g.size().y) / 2.0), g, TEXT);
    let mut cr = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, ty + 40.2), vec2(rect.width() - 360.0, 26.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    cr.spacing_mut().item_spacing.x = 6.0;
    if !s(inst, "group").is_empty() {
        chip(&mut cr, s(inst, "group"), ChipKind::Diamond);
    }
    chip(&mut cr, s(inst, "mcVersion"), ChipKind::Accent);
    chip(&mut cr, &loader_label(inst), if inst.get("loader").map(|l| l.is_object()).unwrap_or(false) { ChipKind::Diamond } else { ChipKind::Plain });
    chip(&mut cr, origin_label(s(inst, "origin")), ChipKind::Plain);
    if !s(inst, "packVersion").is_empty() && s(inst, "origin") != "custom" {
        chip(&mut cr, s(inst, "packVersion"), ChipKind::Plain);
    }
    let played = n(inst, "playSeconds");
    let line = format!("{}{}", rel_time(n(inst, "lastPlayed")), if played > 0 { format!(" · {} played in total", fmt_play(played)) } else { String::new() });
    let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&line).into_owned(), bold(12.5), FAINT);
    ui.painter().galley(pos2(x, ty + 75.2 + (18.8 - g.size().y) / 2.0), g, FAINT);
    let running = app.sh.running.as_deref() == Some(id.as_str());
    let busy = app.sh.running.is_some() || app.sh.launching.is_some();
    let ar = Rect::from_min_max(pos2(rect.right() - 23.0 - 220.0, rect.top()), pos2(rect.right() - 23.0, rect.bottom()));
    let mut ch = ui.new_child(egui::UiBuilder::new().max_rect(ar).layout(egui::Layout::right_to_left(egui::Align::Center)));
    ch.spacing_mut().item_spacing.x = 12.0;
    let more = btn("").icon("more").show(&mut ch);
    if more.clicked() {
        menu_open(ui.ctx(), ui.id().with("inst_more"), true);
    }
    if running {
        if btn("Stop game").icon("stop").danger().big().show(&mut ch).clicked() {
            app.sh.call("noop", "instance:stop", Value::Null);
        }
    } else if btn("Play").icon("play").primary().big().enabled(!busy).show(&mut ch).clicked() {
        app.sh.launching = Some(id.clone());
        app.views.game_ready = false;
        app.sh.goto = Some(View::Game);
        app.sh.call("play", "instance:play", json!({"id": id}));
    }
    let items: Vec<(&str, String, bool)> = vec![
        ("sliders", "Instance settings".into(), false),
        ("gem", "Appearance and group…".into(), false),
        ("copy", "Duplicate…".into(), false),
        ("folder", "Open game folder".into(), false),
        ("wrench", "Verify and repair files".into(), false),
        ("history", "Snapshots and rollback".into(), false),
        ("arrow-up", "Export instance…".into(), false),
        ("trash", "Delete instance".into(), true),
    ];
    if let Some(i) = popup_menu(ui.ctx(), ui.id().with("inst_more"), more.rect, &items) {
        match i {
            0 => app.views.inst.tab = "settings".into(),
            3 => app.sh.call("noop", "instance:folder", json!({"id": id})),
            4 => app.sh.call("repair", "instance:repair", json!({"id": id})),
            5 => {
                app.views.inst.tab = "snapshots".into();
            }
            7 => app.views.confirm_delete = Some(id.clone()),
            _ => app.views.pending_menu = Some((i, id.clone())),
        }
    }
}

fn tabs(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id");
    let rows = app.views.inst.mods.get(id).cloned().unwrap_or_default();
    let cnt = |k: &str| rows.iter().filter(|r| s(r, "kind") == k).count();
    let tabs = [("mod", "Mods", cnt("mod")), ("shader", "Shaders", cnt("shader")), ("resourcepack", "Resource packs", cnt("resourcepack")), ("screens", "Screenshots", 0), ("snapshots", "Snapshots", 0), ("settings", "Settings", 0)];
    // `.tabs`: padding 6, gap 6; `.tab`: padding 10 20, h41, radius 7; counter badge `i`
    let mut widths = vec![];
    for (_, label, c) in &tabs {
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(label).into_owned(), bold(14.0), TEXT);
        let mut w = g.size().x + 40.0;
        if *c > 0 {
            let bg = ui.painter().layout_no_wrap(c.to_string(), bold(11.5), TEXT);
            w += 8.0 + bg.size().x + 16.0;
        }
        widths.push(w);
    }
    let total = widths.iter().sum::<f32>() + 6.0 * (tabs.len() as f32 - 1.0) + 12.0;
    let (bar, _) = ui.allocate_exact_size(vec2(total, 53.0), Sense::hover());
    sink(ui.painter(), bar, 9.0, rgba(10, 12, 28, 0.5));
    let mut x = bar.left() + 6.0;
    for ((k, label, c), w) in tabs.iter().zip(widths) {
        let r = Rect::from_min_size(pos2(x, bar.top() + 6.0), vec2(w, 41.0));
        x += w + 6.0;
        let resp = ui.interact(r, ui.id().with(("itab", *k)), Sense::click());
        let on = app.views.inst.tab == *k;
        if on {
            raise(ui.painter(), r, 7.0, true);
            gradient_rrect(ui.painter(), r, 7.0, 145.0, &[(0.0, Color32::from_rgb(0x23, 0x28, 0x52)), (1.0, Color32::from_rgb(0x1a, 0x1e, 0x3d))]);
        }
        let col = if on || resp.hovered() { Color32::WHITE } else { MUTED };
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(label).into_owned(), bold(14.0), col);
        let gw = g.size().x;
        ui.painter().galley(pos2(r.left() + 20.0, r.center().y - g.size().y / 2.0), g, col);
        if *c > 0 {
            let bg = ui.painter().layout_no_wrap(c.to_string(), bold(11.5), TEXT);
            let br = Rect::from_min_size(pos2(r.left() + 20.0 + gw + 8.0, r.center().y - 9.6), vec2(bg.size().x + 16.0, 19.2));
            ui.painter().rect_filled(br, 10u8, if on { rgba(154, 123, 255, 0.3) } else { white(0.09) });
            ui.painter().galley(pos2(br.left() + 8.0, br.center().y - bg.size().y / 2.0), bg, TEXT);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.views.inst.tab = k.to_string();
            app.views.inst.filter.clear();
            app.views.inst.sel.clear();
            if *k == "snapshots" && !app.views.inst.snaps.contains_key(id) {
                app.sh.call(&format!("ins_snaps:{id}"), "snapshot:list", json!({"id": id}));
            }
            if *k == "screens" && !app.views.inst.shots.contains_key(id) {
                app.sh.call(&format!("ins_shots:{id}"), "screens:list", json!({"id": id}));
            }
            if *k == "settings" {
                app.views.inst.settings = None;
            }
        }
    }
}

fn content(app: &mut GlassApp, ui: &mut Ui, inst: &Value, kind: &str) {
    let id = s(inst, "id").to_string();
    let pl = app.sh.lang_pl();
    let all: Vec<Value> = app.views.inst.mods.get(&id).map(|v| v.iter().filter(|r| s(r, "kind") == kind).cloned().collect()).unwrap_or_default();
    let (word, sub, add_label, w1, wn) = match kind {
        "mod" => ("mods", "mods", "Add mods", "mod", "mods"),
        "shader" => ("shaders", "shaders", "Add shaders", "shader", "shaders"),
        _ => ("resource packs", "resourcepacks", "Add resource packs", "resource pack", "resource packs"),
    };
    let _ = word;
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut browse = false;
    if kind == "mod" {
        super::pack_updates::ensure_banner(app, &id);
        super::pack_updates::banner(app, ui, &id);
    }
    // `.toolbar`: gap 12, field grows, buttons 43
    {
        let w = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(w, 45.0), Sense::hover());
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
        r.spacing_mut().item_spacing.x = 12.0;
        if btn(add_label).icon("plus").primary().show(&mut r).clicked() {
            browse = true;
        }
        if btn("Folder").icon("folder").show(&mut r).clicked() {
            app.sh.call("noop", "instance:folder", json!({"id": id, "sub": sub}));
        }
        if kind == "mod" && !all.is_empty() && btn("Updates").icon("arrow-up").show(&mut r).clicked() {
            super::pack_updates::open_mods(app, inst);
        }
        if !all.is_empty() {
            let fw = r.available_width();
            let mut l = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(row.min, vec2(fw, 45.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            field_ex(&mut l, &mut app.views.inst.filter, "Filter list…", fw, false, Some("search"));
        }
    }
    if browse {
        app.views.disc.kind = kind.to_string();
        app.views.disc.key.clear();
        app.sh.goto = Some(View::Discover);
    }
    let mut gap: f32 = 16.0;
    if kind == "mod" && inst.get("loader").map(|l| !l.is_object()).unwrap_or(true) {
        ui.add_space(18.0);
        notice_box(ui, "alert", "This instance has no loader (vanilla Minecraft), so mods will not work in it. Create a new instance with Fabric, Quilt, Forge or NeoForge.", false);
        gap = 0.0;
    }
    let unk = if kind == "mod" { all.iter().filter(|r| !b(r, "tracked")).count() } else { 0 };
    if unk > 0 {
        ui.add_space(18.0);
        let (a, b_) = if unk == 1 { ("file was", "it") } else { ("files were", "they") };
        notice_box(ui, "info", &format!("{unk} {a} added manually – the launcher does not know where {b_} came from, so it will not check for updates or corruption. Only download mods from trusted sources (CurseForge, Modrinth), because a .jar file has full access to your computer."), false);
        gap = 0.0;
    }
    if kind == "shader" {
        ui.add_space(12.0);
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Shaders require the Iris mod (Fabric/Quilt) or Oculus (Forge) – add it in the Mods tab.").into_owned(), body(13.0), FAINT);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 19.5), Sense::hover());
        ui.painter().galley(pos2(r.left() + 6.0, r.center().y - g.size().y / 2.0), g, FAINT);
        gap = 0.0;
    }
    if all.is_empty() {
        ui.add_space(34.0);
        let (title, icon) = match kind { "mod" => ("No mods yet", "cube"), "shader" => ("No shaders", "gem"), _ => ("No resource packs", "gem") };
        if empty_small(ui, false, icon, title, "You can search for them on CurseForge or Modrinth – the launcher picks versions that match this instance and adds required dependencies.", Some(("compass", "Browse"))) {
            app.views.disc.kind = kind.to_string();
            app.views.disc.key.clear();
            app.sh.goto = Some(View::Discover);
        }
        return;
    }
    let q = app.views.inst.filter.to_lowercase();
    let vis: Vec<Value> = all.iter().filter(|r| q.is_empty() || format!("{} {}", s(r, "name"), s(r, "fileName")).to_lowercase().contains(&q)).cloned().collect();
    let off = all.iter().filter(|r| !b(r, "enabled")).count();
    // `.list-head`
    ui.add_space(if unk > 0 { 4.0 } else { gap });
    let label = format!("{} {}{}", all.len(), if all.len() == 1 { w1 } else { wn }, if off > 0 { format!(", disabled: {off}") } else { String::new() });
    let label = crate::native::i18n::tr(&label).into_owned();
    let (lh, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    if all.len() > 1 {
        let mut all_on = !vis.is_empty() && vis.iter().all(|r| app.views.inst.sel.contains(&format!("{}/{}", s(r, "folder"), s(r, "fileName"))));
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(lh.left() + 6.0, lh.center().y - 9.0), vec2(20.0, 18.0))));
        if checkbox(&mut cui, &mut all_on).changed() {
            for r in &vis {
                let k = format!("{}/{}", s(r, "folder"), s(r, "fileName"));
                if all_on { app.views.inst.sel.insert(k); } else { app.views.inst.sel.remove(&k); }
            }
        }
        let g = ui.painter().layout_no_wrap(label, body(13.0), MUTED);
        ui.painter().galley(pos2(lh.left() + 6.0 + 18.0 + 13.0, lh.center().y - g.size().y / 2.0), g, MUTED);
    } else {
        let g = ui.painter().layout_no_wrap(label, bold(14.0), MUTED);
        ui.painter().galley(pos2(lh.left() + 4.0, lh.center().y - g.size().y / 2.0), g, MUTED);
    }
    ui.add_space(8.0);
    let sel_n = app.views.inst.sel.len();
    if sel_n > 0 {
        let mut act: Option<&str> = None;
        let (br, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
        ui.painter().rect_filled(br, 14u8, rgba(23, 26, 51, 0.92));
        ui.painter().rect_stroke(br, 14u8, egui::Stroke::new(1.0, rgba(154, 123, 255, 0.4)), egui::StrokeKind::Inside);
        let mut bi = ui.new_child(egui::UiBuilder::new().max_rect(br.shrink2(vec2(15.0, 10.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        bi.spacing_mut().item_spacing.x = 8.0;
        text_bold(&mut bi, format!("Selected: {sel_n}"), 14.0, TEXT);
        if btn("Enable").small().show(&mut bi).clicked() {
            act = Some("enable");
        }
        if btn("Disable").small().show(&mut bi).clicked() {
            act = Some("disable");
        }
        if btn("Delete").icon("trash").small().danger().show(&mut bi).clicked() {
            act = Some("remove");
        }
        if btn("Deselect").small().ghost().show(&mut bi).clicked() {
            app.views.inst.sel.clear();
        }
        if let Some(a) = act {
            let items: Vec<Value> = app.views.inst.sel.iter().map(|k| { let (f, n) = k.split_once('/').unwrap_or(("", k)); json!({"folder": f, "fileName": n}) }).collect();
            app.views.inst.sel.clear();
            app.sh.call("ins_reload", "mods:bulk", json!({"id": id, "action": a, "items": items}));
        }
        ui.add_space(10.0);
    }
    if vis.is_empty() {
        ui.add_space(10.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 19.5), Sense::hover());
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Nothing matches the filter.").into_owned(), body(13.0), FAINT);
        ui.painter().galley(pos2(r.left() + 6.0, r.center().y - g.size().y / 2.0), g, FAINT);
    }
    for (ri, r) in vis.iter().enumerate() {
        if ri > 0 {
            ui.add_space(10.0);
        }
        let key = format!("{}/{}", s(r, "folder"), s(r, "fileName"));
        let enabled = b(r, "enabled");
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::hover());
        let hov = ui.rect_contains_pointer(rect);
        ui.painter().rect_filled(rect, 9u8, rgba(22, 25, 49, 0.55));
        ui.painter().rect_stroke(rect, 9u8, egui::Stroke::new(1.0, if hov { rgba(154, 123, 255, 0.35) } else { white(0.09) }), egui::StrokeKind::Inside);
        if !enabled {
            ui.set_opacity(0.55);
        }
        let cy = rect.center().y;
        let mut picked = app.views.inst.sel.contains(&key);
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(rect.left() + 15.0, cy - 9.0), vec2(18.0, 18.0))));
        if checkbox(&mut cui, &mut picked).changed() {
            if picked {
                app.views.inst.sel.insert(key.clone());
            } else {
                app.views.inst.sel.remove(&key);
            }
        }
        // `.mrow .logo`: 46px, padding 3, radius 7
        let lr = Rect::from_min_size(pos2(rect.left() + 49.0, cy - 23.0), vec2(46.0, 46.0));
        let mut as_inst = json!({"name": s(r, "name"), "logo": s(r, "icon")});
        as_inst["accent"] = Value::Null;
        super::library::paint_logo_ex(app, ui, lr, &as_inst, 0.0, 7.0, 3.0, 7.0, 18.0, 18.0);
        let tx = lr.right() + 14.0;
        // right cluster (right to left): trash, switch, site, info, chips
        let mut rr = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.left() + 300.0, rect.top()), pos2(rect.right() - 15.0, rect.bottom()))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        rr.spacing_mut().item_spacing.x = 14.0;
        if icon_btn(&mut rr, "trash", 36.0).on_hover_text(crate::native::i18n::tr("Delete")).clicked() {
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
        if !s(r, "url").is_empty() && icon_btn(&mut rr, "external", 36.0).on_hover_text(crate::native::i18n::tr("Open project page")).clicked() {
            app.sh.call("noop", "shell:external", json!({"url": s(r, "url")}));
        }
        if b(r, "tracked") && !s(r, "projectId").is_empty() && icon_btn(&mut rr, "info", 36.0).on_hover_text(crate::native::i18n::tr("Details")).clicked() {
            app.views.inst.info = Some((r.clone(), None, String::new()));
            app.sh.call("ins_info", "mods:info", json!({"source": s(r, "source"), "kind": s(r, "kind"), "projectId": s(r, "projectId")}));
        }
        rr.spacing_mut().item_spacing.x = 6.0;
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
        let right = rr.min_rect().left();
        let clip = Rect::from_min_max(pos2(tx, rect.top()), pos2(right - 14.0, rect.bottom()));
        let pp = ui.painter().with_clip_rect(clip);
        let col = TEXT;
        let g = pp.layout_no_wrap(s(r, "name").to_string(), heading(15.0), col);
        pp.galley(pos2(tx, rect.top() + 15.7 + (18.0 - g.size().y) / 2.0), g, col);
        let sub_t = [s(r, "version"), s(r, "fileName")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        let g = pp.layout_no_wrap(sub_t, body(12.5), FAINT);
        pp.galley(pos2(tx, rect.top() + 33.7 + (18.8 - g.size().y) / 2.0), g, FAINT);
        if !enabled {
            ui.set_opacity(1.0);
        }
    }
    let _ = pl;
}

fn mod_info(app: &mut GlassApp, ctx: &egui::Context) {
    let Some((r, card, err)) = app.views.inst.info.clone() else { return };
    let pl = app.sh.lang_pl();
    let mut ext = false;
    let mut close = false;
    let closed = modal(ctx, "m_mod_info", 520.0, |ui| {
        ui.horizontal(|ui| {
            let (lr, _) = ui.allocate_exact_size(vec2(58.0, 58.0), Sense::hover());
            let mut shell = json!({"name": s(&r, "name"), "logo": s(&r, "icon")});
            shell["accent"] = Value::Null;
            super::library::paint_logo_ex(app, ui, lr, &shell, 0.0, 8.0, 4.0, 7.0, 22.0, 22.0);
            ui.vertical(|ui| {
                h2(ui, s(&r, "name"), 24.0);
                let sub = [s(&r, "version").to_string(), if s(&r, "source") == "modrinth" { "Modrinth".into() } else { "CurseForge".into() }, fmt_bytes(n(&r, "size") as f64)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
                text(ui, sub, 13.0, FAINT);
            });
        });
        match &card {
            Some(c) => {
                text_wrap(ui, if s(c, "summary").is_empty() { "No description.".to_string() } else { s(c, "summary").to_string() }, 14.0, TEXT);
                ui.horizontal(|ui| {
                    if !s(c, "author").is_empty() {
                        chip(ui, &format!("Author: {}", s(c, "author")), ChipKind::Plain);
                    }
                    if n(c, "downloads") > 0 {
                        chip(ui, &format!("{} downloads", super::discover::compact(n(c, "downloads"), pl)), ChipKind::Plain);
                    }
                });
                text_wrap(ui, "The description comes from the project author and is in its original language.".to_string(), 13.0, FAINT);
            }
            None if !err.is_empty() => {
                text_wrap(ui, format!("Could not fetch the description: {err}"), 13.0, FAINT);
            }
            None => {
                text(ui, "Fetching description…", 14.0, MUTED);
            }
        }
        ui.horizontal(|ui| {
            if !s(&r, "url").is_empty() && btn("Project page").icon("external").show(ui).clicked() {
                ext = true;
            }
            if btn("Close").ghost().show(ui).clicked() {
                close = true;
            }
        });
    });
    if ext {
        app.sh.call("noop", "shell:external", json!({"url": s(&r, "url")}));
    }
    if close || closed {
        app.views.inst.info = None;
    }
}

fn confirm(app: &mut GlassApp, ctx: &egui::Context) {
    let Some((kind, key, label)) = app.views.inst.confirm.clone() else { return };
    let id = app.views.inst.id.clone();
    let mut act = 0;
    let closed = modal(ctx, "m_inst_confirm", 520.0, |ui| {
        match kind.as_str() {
            "rm" => {
                h2(ui, "Delete file?", 24.0);
                text_wrap(ui, format!("“{label}” was added manually – once deleted it cannot be restored automatically."), 13.5, MUTED);
            }
            "restore" => {
                h2(ui, "Restore this snapshot?", 24.0);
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
    let pl = app.sh.lang_pl();
    ui.spacing_mut().item_spacing.y = 16.0;
    let Some(list) = app.views.inst.snaps.get(&id).cloned() else {
        text(ui, "Loading snapshots…", 14.0, MUTED);
        return;
    };
    let mut new_snap = false;
    panel(ui, 24.0, |ui| {
        h2(ui, "Instance snapshots", 21.0);
        ui.add_space(-6.0);
        text_wrap(ui, "A snapshot is a copy of the mods, configuration, shaders and game options (without worlds – those are in Saves). The launcher takes one by itself before a modpack update, a mod update and every restore, so you can always go back to a state where everything worked.", 13.5, MUTED);
        ui.add_space(2.0);
        if btn("Take a snapshot now").icon("plus").primary().enabled(app.sh.running.is_none()).show(ui).clicked() {
            new_snap = true;
        }
    });
    if new_snap {
        app.views.inst.snap_reason.clear();
        app.views.inst.snap_modal = true;
    }
    if list.is_empty() {
        empty_small(ui, false, "history", "No snapshots", "They will appear here automatically at the first update.", None);
    } else {
        ui.spacing_mut().item_spacing.y = 10.0;
        for sn in list {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::hover());
            let hov = ui.rect_contains_pointer(rect);
            ui.painter().rect_filled(rect, 9u8, rgba(22, 25, 49, 0.55));
            ui.painter().rect_stroke(rect, 9u8, egui::Stroke::new(1.0, if hov { rgba(154, 123, 255, 0.35) } else { white(0.09) }), egui::StrokeKind::Inside);
            let cy = rect.center().y;
            let ib = Rect::from_min_size(pos2(rect.left() + 11.0, cy - 23.0), vec2(46.0, 46.0));
            sink(ui.painter(), ib, 7.0, Color32::from_rgb(0x12, 0x15, 0x2b));
            paint_icon(ui, Rect::from_center_size(ib.center(), vec2(22.0, 22.0)), "history", AMETHYST);
            let tx = ib.right() + 14.0;
            let mut rr = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.left() + 300.0, rect.top()), pos2(rect.right() - 15.0, rect.bottom()))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            rr.spacing_mut().item_spacing.x = 14.0;
            if icon_btn(&mut rr, "trash", 36.0).on_hover_text(crate::native::i18n::tr("Delete snapshot")).clicked() {
                app.sh.call("ins_reload", "snapshot:delete", json!({"id": id, "snapshot": s(&sn, "id")}));
            }
            if btn("Restore").icon("refresh").enabled(app.sh.running.is_none()).show(&mut rr).clicked() {
                app.views.inst.confirm = Some(("restore".into(), s(&sn, "id").into(), String::new()));
            }
            if b(&sn, "manual") {
                chip(&mut rr, "manual", ChipKind::Plain);
            }
            let right = rr.min_rect().left();
            let pp = ui.painter().with_clip_rect(Rect::from_min_max(pos2(tx, rect.top()), pos2(right - 14.0, rect.bottom())));
            let title = if s(&sn, "reason").is_empty() { "Snapshot" } else { s(&sn, "reason") };
            let g = pp.layout_no_wrap(crate::native::i18n::tr(title).into_owned(), heading(15.0), TEXT);
            pp.galley(pos2(tx, rect.top() + 15.7 + (18.0 - g.size().y) / 2.0), g, TEXT);
            let mods = n(&sn, "mods");
            let line = format!("{} · {} {} · {}{}", super::saves::fmt_when(n(&sn, "created") as f64, pl), mods, if mods == 1 { "mod" } else { "mods" }, fmt_bytes(n(&sn, "size") as f64), if s(&sn, "packVersion").is_empty() { String::new() } else { format!(" · {}", s(&sn, "packVersion")) });
            let g = pp.layout_no_wrap(crate::native::i18n::tr(&line).into_owned(), body(12.5), FAINT);
            pp.galley(pos2(tx, rect.top() + 33.7 + (18.8 - g.size().y) / 2.0), g, FAINT);
        }
    }
    // "New snapshot" modal
    if app.views.inst.snap_modal {
        let mut save = false;
        let mut cancel = false;
        let mut reason = std::mem::take(&mut app.views.inst.snap_reason);
        let closed = modal(ui.ctx(), "m_snap_new", 520.0, |ui| {
            h2(ui, "New snapshot", 24.0);
            text_wrap(ui, "Add a short description so you know what you are returning to (optional).".to_string(), 14.0, MUTED);
            field(ui, &mut reason, "E.g. “Works with shaders”", ui.available_width());
            ui.horizontal(|ui| {
                if btn("Save snapshot").primary().show(ui).clicked() {
                    save = true;
                }
                if btn("Cancel").ghost().show(ui).clicked() {
                    cancel = true;
                }
            });
        });
        app.views.inst.snap_reason = reason.clone();
        if save {
            app.sh.call("ins_reload", "snapshot:create", json!({"id": id, "reason": reason}));
        }
        if save || cancel || closed {
            app.views.inst.snap_modal = false;
        }
    }
}

fn screens(app: &mut GlassApp, ui: &mut Ui, inst: &Value) {
    let id = s(inst, "id").to_string();
    let pl = app.sh.lang_pl();
    let list = app.views.inst.shots.get(&id).cloned();
    ui.spacing_mut().item_spacing.y = 0.0;
    // toolbar: count on the left, folder button on the right
    let count = list.as_ref().map(|l| l.len()).unwrap_or(0);
    {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 43.0), Sense::hover());
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
        if btn("Screenshots folder").icon("folder").show(&mut r).clicked() {
            app.sh.call("noop", "screens:folder", json!({"id": id}));
        }
        if count > 0 {
            let txt = format!("{} {}", count, if count == 1 { "screenshot" } else { "screenshots" });
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&txt).into_owned(), bold(14.0), MUTED);
            ui.painter().galley(pos2(row.left() + 4.0, row.center().y - g.size().y / 2.0), g, MUTED);
        }
    }
    ui.add_space(16.0);
    match list {
        None => {
            text(ui, "Loading screenshots…", 14.0, MUTED);
        }
        Some(l) if l.is_empty() => {
            empty_small(ui, false, "image", "No screenshots", "Take them in the game with the F2 key – they appear here, and clicking opens the full image.", None);
        }
        Some(l) => {
            let avail = ui.available_width();
            // `repeat(auto-fill, minmax(220px, 1fr))`, gap 16, aspect 16/9
            let cols = ((avail + 16.0) / (220.0 + 16.0)).floor().max(1.0) as usize;
            let cw = (avail - 16.0 * (cols as f32 - 1.0)) / cols as f32;
            let ch = cw * 9.0 / 16.0;
            let shown = app.views.inst.shots_shown.max(24).min(l.len());
            let mut open: Option<String> = None;
            let rows: Vec<&[Value]> = l[..shown].chunks(cols).collect();
            for (ri, row) in rows.iter().enumerate() {
                let (rrect, _) = ui.allocate_exact_size(vec2(avail, ch), Sense::hover());
                for (ci, sc) in row.iter().enumerate() {
                    let name = s(sc, "name").to_string();
                    let rect = Rect::from_min_size(pos2(rrect.left() + ci as f32 * (cw + 16.0), rrect.top()), vec2(cw, ch));
                    let resp = ui.interact(rect, ui.id().with(("shot", &name)), Sense::click());
                    let lift = if resp.hovered() { -3.0 } else { 0.0 };
                    let rect = rect.translate(vec2(0.0, lift));
                    raise(ui.painter(), rect, 14.0, true);
                    gradient_rrect(ui.painter(), rect, 14.0, 145.0, &[(0.0, Color32::from_rgb(0x12, 0x15, 0x2b)), (1.0, Color32::from_rgb(0x1a, 0x1e, 0x3b))]);
                    let tk = format!("{id}|{name}");
                    let inner = rect.shrink(1.0);
                    match app.views.inst.thumbs.get(&tk) {
                        Some(Some(b)) => {
                            let src = egui::ImageSource::Bytes { uri: format!("bytes://shot/{tk}").into(), bytes: egui::load::Bytes::Shared(b.clone()) };
                            egui::Image::new(src).corner_radius(13).fit_to_exact_size(inner.size()).paint_at(ui, inner);
                        }
                        Some(None) => {
                            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Cannot display").into_owned(), body(12.0), MUTED);
                            ui.painter().galley(inner.center() - g.size() / 2.0, g, MUTED);
                        }
                        None => {
                            app.views.inst.thumbs.insert(tk.clone(), None);
                            app.sh.call(&format!("ins_thumb:{tk}"), "screens:thumb", json!({"id": id, "name": name}));
                        }
                    }
                    ui.painter().rect_stroke(rect, 14u8, egui::Stroke::new(1.0, if resp.hovered() { rgba(154, 123, 255, 0.55) } else { white(0.09) }), egui::StrokeKind::Inside);
                    // label: gradient(transparent -> rgba(5,6,16,.85)), 44.3px high
                    let lab = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 44.3), inner.right_bottom());
                    gradient_rrect(&ui.painter().with_clip_rect(lab), lab, 13.0, 180.0, &[(0.0, rgba(5, 6, 16, 0.0)), (1.0, rgba(5, 6, 16, 0.85))]);
                    let g = ui.painter().layout_no_wrap(super::saves::fmt_when(n(sc, "mtime") as f64, pl), body(11.5), Color32::WHITE);
                    ui.painter().galley(pos2(lab.left() + 10.0, lab.bottom() - 7.0 - g.size().y), g, Color32::WHITE);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open = Some(name);
                    }
                }
                if ri + 1 < rows.len() {
                    ui.add_space(16.0);
                }
            }
            if shown < l.len() {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    if btn(&format!("Show more ({})", l.len() - shown)).show(ui).clicked() {
                        app.views.inst.shots_shown = shown + 24;
                    }
                });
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
    let pl = app.sh.lang_pl();
    if app.views.inst.settings.as_ref().map(|x| x.id != id).unwrap_or(true) {
        let mut st = load_settings(inst);
        if st.ram <= 0.0 {
            st.ram = app.sh.config["ram"].as_f64().unwrap_or(4096.0);
        }
        app.views.inst.settings = Some(st);
        app.views.inst.ram_hint = None;
        app.sh.call(&format!("ins_ram:{id}"), "ram:recommend", json!({"id": id}));
    }
    let mut st = app.views.inst.settings.clone().unwrap();
    let max = (app.sh.total_ram as f64).clamp(2048.0, 32768.0);
    let hint = app.views.inst.ram_hint.clone();
    let mut save = false;
    let mut apply_ram: Option<f64> = None;
    let mut pick_java = false;
    let total_w = ui.available_width();
    // `.settings.narrow`: two columns (auto-fit, min 380), gap 22
    let two = total_w >= 2.0 * 380.0 + 22.0;
    let col_w = if two { (total_w - 22.0) / 2.0 } else { total_w };
    let top = ui.cursor().top();
    let left = ui.max_rect().left();
    let rect_l = Rect::from_min_size(pos2(left, top), vec2(col_w, 10000.0));
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(rect_l).layout(egui::Layout::top_down(egui::Align::Min)));
    lui.set_clip_rect(ui.clip_rect());
    lui.spacing_mut().item_spacing.y = 18.0;
    let mut bar_nat_top = 0.0;
    panel(&mut lui, 24.0, |ui| {
        ui.spacing_mut().item_spacing.y = 18.0;
        h2(ui, "Instance settings", 21.0);
        // `.kv`: grid 110px 1fr, gap 6 14, 13.5px
        let rows: Vec<(&str, String)> = vec![
            ("Minecraft", s(inst, "mcVersion").to_string()),
            ("Loader", loader_label(inst)),
            ("Java", n(inst, "javaMajor").to_string()),
            ("Origin", origin_label(s(inst, "origin")).to_string()),
            ("Play time", fmt_play(n(inst, "playSeconds"))),
        ];
        let (kr, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows.len() as f32 * 20.3 + (rows.len() as f32 - 1.0) * 6.0), Sense::hover());
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = kr.top() + i as f32 * 26.3;
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(k).into_owned(), body(13.5), MUTED);
            ui.painter().galley(pos2(kr.left(), y + (20.3 - g.size().y) / 2.0), g, MUTED);
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(v).into_owned(), bold(13.5), TEXT);
            ui.painter().galley(pos2(kr.left() + 124.0, y + (20.3 - g.size().y) / 2.0), g, TEXT);
        }
        let mut d = false;
        ui.spacing_mut().item_spacing.y = 0.0;
        lbl(ui, "Name");
        d |= field(ui, &mut st.name, "Instance name", 0.0).changed();
        ui.add_space(18.0);
        // `.rangebox`
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("RAM").into_owned(), bold(14.0), TEXT);
        ui.painter().galley(pos2(row.left(), row.top() + 4.0 + (21.0 - g.size().y) / 2.0), g, TEXT);
        let g = ui.painter().layout_no_wrap(fmt_gb(st.ram.min(max)), heading(22.0), DIAMOND);
        ui.painter().galley(pos2(row.right() - g.size().x, row.center().y - g.size().y / 2.0), g, DIAMOND);
        ui.add_space(14.0);
        let mut r = st.ram.min(max);
        if slider(ui, &mut r, 1024.0, max, 512.0, 0.0) {
            st.ram = r;
            d = true;
        }
        ui.add_space(14.0 + 10.0);
        if let Some(h) = &hint {
            let mb = n(h, "mb") as f64;
            let mods = n(h, "mods");
            let text_s = if mods > 0 { format!("For {mods} {} and {} of system memory we recommend {}.", if mods == 1 { "mod" } else { "mods" }, fmt_gb(n(h, "totalMb") as f64), fmt_gb(mb)) } else { format!("For vanilla we recommend {}.", fmt_gb(mb)) };
            let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 29.0), Sense::hover());
            paint_icon(ui, Rect::from_center_size(pos2(hr.left() + 8.0, hr.center().y), vec2(16.0, 16.0)), "info", DIAMOND);
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&text_s).into_owned(), body(13.0), MUTED);
            let tw = g.size().x;
            ui.painter().galley(pos2(hr.left() + 26.0, hr.center().y - g.size().y / 2.0), g, MUTED);
            if (st.ram - mb).abs() > 0.5 {
                let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(hr.left() + 26.0 + tw + 10.0, hr.top()), vec2(120.0, 29.0))));
                if btn("Apply").small().show(&mut bui).clicked() {
                    apply_ram = Some(mb);
                }
            } else {
                let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("This is the recommended amount").into_owned(), bold(13.0), OK);
                ui.painter().galley(pos2(hr.left() + 26.0 + tw + 10.0, hr.center().y - g.size().y / 2.0), g, OK);
            }
            ui.add_space(18.0);
        } else {
            ui.add_space(18.0);
        }
        lbl(ui, "Additional Java arguments");
        d |= field(ui, &mut st.args, "Empty = global settings", 0.0).changed();
        ui.add_space(18.0);
        lbl(ui, "Game window resolution");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            d |= field(ui, &mut st.w, "width", 110.0).changed();
            text(ui, "×", 14.0, MUTED);
            d |= field(ui, &mut st.h, "height", 110.0).changed();
            ui.add_space(10.0);
            d |= checkbox(ui, &mut st.fs).changed();
            ui.add_space(-4.0);
            text(ui, "Fullscreen", 13.0, TEXT);
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            text(ui, "Empty fields = Minecraft’s default window size.", 13.0, FAINT);
        });
        ui.add_space(18.0);
        lbl(ui, "Custom Java (optional)");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let w = ui.available_width() - 12.0 - 124.2;
            d |= field(ui, &mut st.java, "Default: the launcher’s bundled Java", w).changed();
            if btn("Choose…").icon("folder").show(ui).clicked() {
                pick_java = true;
            }
        });
        ui.add_space(12.0);
        ui.horizontal_top(|ui| {
            ui.add_space(6.0);
            let w = ui.available_width() - 6.0;
            let mut job = egui::text::LayoutJob::single_section(
                crate::native::i18n::tr(&format!("Empty = the launcher uses its own Java {} downloaded to the data folder. Point to a java.exe only if you know what you need.", n(inst, "javaMajor"))).into_owned(),
                egui::text::TextFormat { font_id: body(13.0), color: FAINT, line_height: Some(19.5), ..Default::default() },
            );
            job.wrap.max_width = w;
            let g = ui.painter().layout_job(job);
            let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            ui.painter().galley(r.min, g, FAINT);
        });
        ui.add_space(18.0);
        help_box(ui, "inst_adv", "Advanced: environment variables and commands", |ui| {
            ui.spacing_mut().item_spacing.y = 18.0;
            notice_box(ui, "alert", "Commands before launch and after the game closes run on your computer with your permissions. Only enter what you understand – never commands from someone you do not know. These fields are not carried over in exports or imported instances.", false);
            lbl(ui, "Environment variables (one per line: NAME=value)");
            d |= field_mono(ui, &mut st.env, "e.g. __GL_THREADED_OPTIMIZATIONS=0", 0.0, 71.0, true).changed();
            lbl(ui, "Command before the game starts (max 60 s, a failure aborts the launch)");
            d |= field_mono(ui, &mut st.pre, "", 0.0, 41.0, false).changed();
            lbl(ui, "Command after the game closes (max 120 s)");
            d |= field_mono(ui, &mut st.post, "", 0.0, 41.0, false).changed();
        });
        if d {
            st.dirty = true;
        }
        // `.savebar` placeholder (padding 24 0 2, margin-top 4, content 43)
        ui.add_space(4.0);
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 69.0), Sense::hover());
        bar_nat_top = bar.top();
        let _ = bar;
    });
    let left_bottom = lui.min_rect().bottom();
    // sticky save bar (position: sticky; bottom: 10px)
    {
        let nat = bar_nat_top;
        let clip_bottom = ui.clip_rect().bottom();
        let y = nat.min(clip_bottom - 10.0 - 69.0).max(top + 60.0);
        let bar = Rect::from_min_size(pos2(left + 25.0, y), vec2(col_w - 50.0, 69.0));
        let p = ui.painter().with_clip_rect(ui.clip_rect());
        if y < nat {
            // gradient(180deg, transparent, rgba(22,24,48,.98) 50%)
            let bg = Rect::from_min_size(pos2(left + 1.0, y), vec2(col_w - 2.0, 69.0));
            let mut mesh = egui::epaint::Mesh::default();
            let c0 = Color32::TRANSPARENT;
            let c1 = Color32::from_rgba_premultiplied(21, 24, 47, 250);
            for (pt, c) in [(bg.left_top(), c0), (bg.right_top(), c0), (pos2(bg.right(), bg.center().y), c1), (pos2(bg.left(), bg.center().y), c1), (bg.right_bottom(), c1), (bg.left_bottom(), c1)] {
                mesh.colored_vertex(pt, c);
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            mesh.add_triangle(3, 2, 4);
            mesh.add_triangle(3, 4, 5);
            p.add(egui::Shape::mesh(mesh));
        }
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(bar.left(), y + 24.0), vec2(bar.width(), 43.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        bui.spacing_mut().item_spacing.x = 14.0;
        if btn("Save changes").primary().enabled(st.dirty).show(&mut bui).clicked() {
            save = true;
        }
        if st.dirty {
            let g = bui.painter().layout_no_wrap(crate::native::i18n::tr("Unsaved changes").into_owned(), bold(13.0), Color32::from_rgb(0xff, 0xc0, 0x8f));
            let (r, _) = bui.allocate_exact_size(g.size(), Sense::hover());
            bui.painter().galley(r.min, g, Color32::from_rgb(0xff, 0xc0, 0x8f));
        }
    }
    let mut right_bottom = top;
    if two {
        let rect_r = Rect::from_min_size(pos2(left + col_w + 22.0, top), vec2(col_w, 10000.0));
        let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(rect_r).layout(egui::Layout::top_down(egui::Align::Min)));
        rui.set_clip_rect(ui.clip_rect());
        tools_panel(app, &mut rui, &id);
        right_bottom = rui.min_rect().bottom();
    } else {
        lui.add_space(22.0);
        tools_panel(app, &mut lui, &id);
    }
    let bottom = left_bottom.max(right_bottom).max(lui.min_rect().bottom());
    ui.allocate_rect(Rect::from_min_max(pos2(left, top), pos2(left + total_w, bottom)), Sense::hover());
    let _ = pl;
    if pick_java {
        app.sh.call("ins_java", "dialog:pick", json!({"kind": "exe"}));
    }
    if let Some(mb) = apply_ram {
        app.sh.call("ins_reload", "instance:update", json!({"id": id, "patch": {"ram": mb as u64}}));
        st.ram = mb;
        app.sh.toast(format!("Set {} of RAM.", fmt_gb(mb)), "ok");
    }
    if save {
        let num = |x: &str| x.trim().parse::<u64>().unwrap_or(0);
        let patch = json!({"name": st.name, "ram": st.ram as u64, "javaArgs": st.args, "width": num(&st.w), "height": num(&st.h), "fullscreen": st.fs, "javaPath": st.java, "env": st.env, "preLaunch": st.pre, "postExit": st.post});
        app.sh.call("noop", "instance:update", json!({"id": id, "patch": patch}));
        st.dirty = false;
        app.sh.toast("Saved.", "ok");
    }
    app.views.inst.settings = Some(st);
}

fn tools_panel(app: &mut GlassApp, ui: &mut Ui, id: &str) {
    panel(ui, 24.0, |ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 18.0);
        h2(ui, "Tools", 21.0);
        ui.add_space(-8.0);
        text_wrap(ui, "The check compares all Minecraft, Java, loader and mod files with the originals and downloads whatever is missing. It also runs automatically before every launch.", 13.5, MUTED);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
            if btn("Verify and repair files").icon("wrench").show(ui).clicked() {
                app.sh.call("repair", "instance:repair", json!({"id": id}));
            }
            if btn("Open game folder").icon("folder").show(ui).clicked() {
                app.sh.call("noop", "instance:folder", json!({"id": id}));
            }
            if btn("Export").icon("arrow-up").show(ui).clicked() {
                app.views.pending_menu = Some((6, id.to_string()));
            }
            if btn("Appearance and group").icon("gem").show(ui).clicked() {
                app.views.pending_menu = Some((1, id.to_string()));
            }
            if btn("Duplicate").icon("copy").show(ui).clicked() {
                app.views.pending_menu = Some((2, id.to_string()));
            }
            if btn("Delete instance").icon("trash").danger().show(ui).clicked() {
                app.views.confirm_delete = Some(id.to_string());
            }
        });
    });
}
