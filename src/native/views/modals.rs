//! Dialogs: new instance, delete, duplicate, appearance.
use std::collections::HashMap;

use egui::{pos2, vec2, Color32, Rect, Sense};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{hsl, GlassApp, View};
use super::common::*;

#[derive(Default)]
pub struct ModalState {
    pub create: Option<Create>,
    pub dup: Option<Dup>,
    pub look: Option<Look>,
    pub mc_list: Option<Vec<Value>>,
    pub mc_loading: bool,
    pub mc_error: bool,
    pub loaders: HashMap<String, Vec<Value>>,
    pub loaders_asked: std::collections::HashSet<String>,
}

#[derive(Default)]
pub struct Create {
    pub name: String,
    pub touched: bool,
    /// Changing the version of this instance instead of creating a new one.
    pub target: String,
    pub mc: String,
    pub snap: bool,
    pub loader: String,
    pub lver: String,
}

pub struct Dup {
    pub id: String,
    pub name: String,
    pub saves: bool,
}

pub struct Look {
    pub id: String,
    pub name: String,
    pub hue: f64,
    pub custom: bool,
    pub emoji: String,
    pub group: String,
}

const LOADERS: [(&str, &str, &str); 5] = [
    ("", "Vanilla", "Plain Minecraft, no mods."),
    ("fabric", "Fabric", "Lightweight and quickly updated – best for new versions."),
    ("quilt", "Quilt", "A Fabric fork; also runs most Fabric mods."),
    ("forge", "Forge", "The classic loader with the largest library of older mods."),
    ("neoforge", "NeoForge", "Forge’s successor for newer versions (1.20.1+)."),
];

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let m = &mut app.views.modals;
    if key == "mod_mc" {
        m.mc_loading = false;
        if ok {
            let list = v["data"].as_array().cloned().unwrap_or_default();
            m.mc_list = Some(list);
        } else {
            m.mc_error = true;
        }
    } else if let Some(k) = key.strip_prefix("mod_lv:") {
        m.loaders.insert(k.to_string(), if ok { v["data"].as_array().cloned().unwrap_or_default() } else { vec![] });
    } else if key == "mod_create" {
        if ok {
            let inst = &v["data"]["instance"];
            app.sh.toast(format!("Done! “{}” is ready – add mods or start playing right away.", s(inst, "name")), "ok");
            app.sh.goto = Some(View::Library);
        } else {
            app.sh.toast(v["error"].as_str().unwrap_or("Error").to_string(), "error");
        }
    } else if key == "mod_dup" {
        if ok {
            app.sh.toast(format!("Created “{}”.", s(&v["data"]["instance"], "name")), "ok");
        } else {
            app.sh.toast(v["error"].as_str().unwrap_or("Error").to_string(), "error");
        }
    } else if key == "mod_ok" {
        if ok {
            app.sh.toast(v["data"].as_str().unwrap_or("Done.").to_string(), "ok");
        } else {
            app.sh.toast(v["error"].as_str().unwrap_or("Error").to_string(), "error");
        }
    }
}

/// The version picker for an existing instance.
pub fn open_change(app: &mut GlassApp, id: &str) {
    let Some(i) = app.sh.instances.iter().find(|i| s(i, "id") == id).cloned() else { return };
    let l = &i["loader"];
    app.views.modals.create = Some(Create { target: id.into(), name: s(&i, "name").into(), touched: true, mc: s(&i, "mcVersion").into(), loader: s(l, "type").into(), lver: s(l, "version").into(), ..Default::default() });
    app.views.modals.mc_error = false;
    ask_mc_list(app);
}

/// Loads the list of Minecraft versions once.
pub fn ask_mc_list(app: &mut GlassApp) {
    let m = &mut app.views.modals;
    if m.mc_list.is_none() && !m.mc_loading && !m.mc_error {
        m.mc_loading = true;
        app.sh.call("mod_mc", "meta:mcVersions", json!({}));
    }
}

fn ask_loaders(app: &mut GlassApp, mc: &str) {
    for t in ["fabric", "quilt", "forge", "neoforge"] {
        let k = format!("{t}|{mc}");
        if app.views.modals.loaders_asked.insert(k.clone()) {
            app.sh.call(&format!("mod_lv:{k}"), "meta:loaders", json!({"type": t, "mc": mc}));
        }
    }
}

fn default_lver(list: &[Value]) -> String {
    list.iter().find(|l| b(l, "recommended")).or_else(|| list.first()).map(|l| s(l, "version").to_string()).unwrap_or_default()
}

/// Draws every dialog that is currently open (call once per frame from `views::show`).
pub fn show(app: &mut GlassApp, ctx: &egui::Context) {
    // open requests from the views
    if std::env::var("GLASS_MODAL").as_deref() == Ok("create") && !app.views.modals.mc_loading && app.views.modals.mc_list.is_none() {
        app.views.open_create = true;
    }
    if let Ok(m) = std::env::var("GLASS_MODAL") {
        // screenshot hook: open a modal for the first instance
        let first = app.sh.instances.iter().find(|i| s(i, "id") == "moja").or(app.sh.instances.first()).map(|i| s(i, "id").to_string());
        if let Some(fid) = first {
            if !app.views.modal_env_done {
                match m.as_str() {
                    "delete" => app.views.confirm_delete = Some(fid),
                    "dup" => app.views.pending_menu = Some((2, fid)),
                    "look" => app.views.pending_menu = Some((1, fid)),
                    "export" => app.views.pending_menu = Some((6, fid)),
                    "import" => app.views.open_import = true,
                    "crash" => {
                        if let Some(v) = std::env::var("GLASS_CRASH").ok().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                            app.views.extra.crash = Some(v);
                        }
                    }
                    _ => {}
                }
                app.views.modal_env_done = m != "create";
            }
        }
    }
    if app.views.open_create && app.views.modals.create.is_none() {
        app.views.open_create = false;
        app.views.modals.create = Some(Create { loader: "fabric".into(), ..Default::default() });
        app.views.modals.mc_error = false;
        ask_mc_list(app);
    }
    if let Some((i, id)) = app.views.pending_menu.take() {
        let inst = app.sh.instances.iter().find(|x| s(x, "id") == id).cloned();
        if let Some(inst) = inst {
            match i {
                1 => {
                    app.views.modals.look = Some(Look {
                        id,
                        name: s(&inst, "name").into(),
                        hue: accent_of(&inst) as f64,
                        custom: inst.get("accent").map(|a| !a.is_null()).unwrap_or(false),
                        emoji: s(&inst, "emoji").into(),
                        group: s(&inst, "group").into(),
                    })
                }
                2 => app.views.modals.dup = Some(Dup { id, name: format!("{} (copy)", s(&inst, "name")), saves: false }),
                6 => super::extra_modals::open_export(app, &s(&inst, "id").to_string()),
                5 => {
                    app.views.inst = Default::default();
                    app.views.inst.id = s(&inst, "id").to_string();
                    app.views.inst.tab = "snapshots".into();
                    app.sh.call(&format!("ins_snaps:{}", s(&inst, "id")), "snapshot:list", json!({"id": s(&inst, "id")}));
                    app.sh.call(&format!("ins_mods:{}", s(&inst, "id")), "mods:list", json!({"id": s(&inst, "id")}));
                    app.sh.goto = Some(View::Instance(s(&inst, "id").to_string()));
                }
                _ => {}
            }
        }
    }
    create(app, ctx);
    delete(app, ctx);
    dup(app, ctx);
    look(app, ctx);
}

fn create(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut c) = app.views.modals.create.take() else { return };
    let mut close = false;
    let mut submit: Option<Value> = None;
    let mut ask: Option<String> = None;
    let list = app.views.modals.mc_list.clone();
    let loading = app.views.modals.mc_loading;
    let error = app.views.modals.mc_error;
    let lmap = app.views.modals.loaders.clone();
    let closed = modal(ctx, "m_create", 760.0, |ui| {
        // `.detail-head`: h2 26px / lh 1.15, hint 13px with 4px margin, 40px close button on the right
        let head = ui.available_width();
        let top = ui.cursor().top();
        let left = ui.cursor().left();
        {
            let g = ui.painter().layout_no_wrap(super::super::i18n::tr(if c.target.is_empty() { "New instance" } else { "Change version" }).into_owned(), heading(26.0), TEXT);
            ui.painter().galley(pos2(left, top + (29.9 - g.size().y) / 2.0), g, TEXT);
            let hint = if c.target.is_empty() { "An empty instance with the Minecraft version you choose and an optional loader. You can add mods later with one click." } else { "First the launcher checks which mods support the version you choose. Nothing changes until you confirm the list." };
            let mut job = egui::text::LayoutJob::single_section(super::super::i18n::tr(hint).into_owned(), egui::TextFormat { font_id: body(13.0), color: MUTED, line_height: Some(19.5), ..Default::default() });
            job.wrap.max_width = head - 58.0 + 4.0;
            let g = ui.painter().layout_job(job);
            let hh = g.size().y;
            ui.painter().galley(pos2(left, top + 29.9 + 4.0), g, MUTED);
            let xr = Rect::from_min_size(pos2(left + head - 40.0, top), vec2(40.0, 40.0));
            let r = ui.interact(xr, ui.id().with("cr_x"), Sense::click());
            if r.hovered() {
                ui.painter().rect_filled(xr, 8u8, white(0.07));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_icon(ui, Rect::from_center_size(xr.center(), vec2(18.0, 18.0)), "x", if r.hovered() { Color32::WHITE } else { MUTED });
            if r.clicked() {
                close = true;
            }
            let total = (29.9 + 4.0 + hh).max(40.0);
            ui.allocate_exact_size(vec2(head, total), Sense::hover());
        }
        ui.spacing_mut().item_spacing.y = 22.0;
        ui.add_space(0.5);
        if loading || (list.is_none() && !error) {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                text(ui, "Loading the Minecraft version list…", 13.0, FAINT);
            });
            return;
        }
        let Some(list) = list else {
            notice_box(ui, "alert", "Could not load the Minecraft version list. Check your connection (Settings → Connection test).", true);
            return;
        };
        // here and not when the list arrives: it is loaded once, so it is usually there before the dialog opens
        if c.mc.is_empty() {
            c.mc = list.iter().find(|x| s(x, "type") == "release").map(|x| s(x, "id").to_string()).unwrap_or_default();
        }
        let avail_for = |t: &str, mc: &str| -> Option<bool> { lmap.get(&format!("{t}|{mc}")).map(|l| !l.is_empty()) };
        if !c.loader.is_empty() && avail_for(&c.loader, &c.mc) == Some(false) {
            c.loader.clear();
        }
        let vers: Vec<&Value> = list.iter().filter(|v| s(v, "type") == "release" || (c.snap && s(v, "type") == "snapshot")).collect();
        let items: Vec<(&str, String)> = vers.iter().enumerate().map(|(i, v)| (s(v, "id"), format!("{}\t{}", s(v, "id"), if i == 0 && s(v, "type") == "release" { "latest version" } else if s(v, "type") == "snapshot" { "snapshot" } else { "" }))).collect();
        // 1. version + snapshots toggle
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            clbl(ui, "1. Minecraft version");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let w = ui.available_width() - 16.0 - 175.9;
                if dropdown(ui, "cr_mc", &items, &mut c.mc, w) {
                    c.lver.clear();
                }
                let (row, _) = ui.allocate_exact_size(vec2(175.9, 45.0), Sense::hover());
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
                child.spacing_mut().item_spacing.x = 12.0;
                switch(&mut child, &mut c.snap);
                text_bold(&mut child, "Show snapshots", 13.5, MUTED);
            });
        });
        ask = Some(c.mc.clone());
        let mc_now = c.mc.clone();
        let avail = |t: &str| avail_for(t, &mc_now);
        // 2. loader grid
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            clbl(ui, "2. Mod loader");
            let w = ui.available_width();
            let bw = (w - 40.0) / 5.0;
            let (grid, _) = ui.allocate_exact_size(vec2(w, 66.5), Sense::hover());
            for (k, (id, label, hint)) in LOADERS.iter().enumerate() {
                let off = !id.is_empty() && avail(id) == Some(false);
                let r = Rect::from_min_size(pos2(grid.left() + k as f32 * (bw + 10.0), grid.top()), vec2(bw, 66.5));
                let resp = ui.interact(r, ui.id().with(("lb", *id)), if off { Sense::hover() } else { Sense::click() });
                let on = c.loader == *id;
                let a = if off { 0.4 } else { 1.0 };
                let p = ui.painter();
                if on {
                    p.rect_filled(r, 8u8, Color32::from_rgb(0x12, 0x15, 0x2b));
                    p.rect_stroke(r, 8u8, egui::Stroke::new(1.0, rgba(77, 227, 208, 0.7)), egui::StrokeKind::Inside);
                } else {
                    gradient_rrect(p, r, 8.0, 160.0, &[(0.0, white(0.12 * a)), (1.0, white(0.05 * a))]);
                    p.rect_stroke(r, 8u8, egui::Stroke::new(1.0, if resp.hovered() && !off { rgba(154, 123, 255, 0.6) } else { white(0.10 * a) }), egui::StrokeKind::Inside);
                }
                let tc = if on { DIAMOND } else { TEXT.gamma_multiply(a) };
                let sub = if off { "unavailable for this version" } else if id.is_empty() { "no mods" } else { "" };
                let sg = (!sub.is_empty()).then(|| p.layout(super::super::i18n::tr(sub).into_owned(), bold(11.0), FAINT.gamma_multiply(a), bw - 14.0));
                // a note that needs two lines moves the name up
                let up = if sg.as_ref().is_some_and(|g| g.rows.len() > 1) { 7.0 } else { 0.0 };
                let g = p.layout_no_wrap(super::super::i18n::tr(label).into_owned(), heading(15.0), tc);
                p.galley(pos2(r.center().x - g.size().x / 2.0, r.top() + 15.0 - up + (18.0 - g.size().y) / 2.0), g, tc);
                if let Some(g) = sg {
                    let rows = g.rows.iter().map(|row| (row.text(), row.pos.y)).collect::<Vec<_>>();
                    let y = r.top() + if up > 0.0 { 28.0 } else { 35.0 + (16.5 - g.size().y) / 2.0 };
                    for (line, dy) in rows {
                        let lg = p.layout_no_wrap(line.trim().to_string(), bold(11.0), FAINT.gamma_multiply(a));
                        p.galley(pos2(r.center().x - lg.size().x / 2.0, y + dy), lg, FAINT);
                    }
                }
                if !off && resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let resp = if off { resp.on_hover_text(crate::native::i18n::tr(&format!("{label} does not support Minecraft {}", c.mc))) } else { resp.on_hover_text(crate::native::i18n::tr(hint)) };
                if !off && resp.clicked() {
                    c.loader = id.to_string();
                    c.lver.clear();
                }
            }
            ui.add_space(10.0);
            let hint = LOADERS.iter().find(|l| l.0 == c.loader).map(|l| l.2).unwrap_or("");
            let (hr, _) = ui.allocate_exact_size(vec2(w, 19.5), Sense::hover());
            let g = ui.painter().layout_no_wrap(super::super::i18n::tr(hint).into_owned(), body(13.0), MUTED);
            ui.painter().galley(pos2(hr.left() + 4.0, hr.top() + (19.5 - g.size().y) / 2.0), g, MUTED);
        });
        if !c.loader.is_empty() {
            let lv = lmap.get(&format!("{}|{}", c.loader, c.mc)).cloned().unwrap_or_default();
            if c.lver.is_empty() || !lv.iter().any(|l| s(l, "version") == c.lver) {
                c.lver = default_lver(&lv);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                clbl(ui, &format!("{} version", LOADERS.iter().find(|l| l.0 == c.loader).map(|l| l.1).unwrap_or("")));
                let it: Vec<(&str, String)> = lv.iter().map(|l| (s(l, "version"), format!("{}\t{}", s(l, "version"), if b(l, "recommended") { "recommended" } else if !b(l, "stable") { "beta version" } else { "" }))).collect();
                dropdown(ui, "cr_lv", &it, &mut c.lver, 0.0);
            });
        }
        if !c.touched {
            let ln = LOADERS.iter().find(|l| l.0 == c.loader).map(|l| l.1).unwrap_or("");
            c.name = format!("Minecraft {} {}", c.mc, if c.loader.is_empty() { "" } else { ln }).trim().to_string();
        }
        if c.target.is_empty() {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                clbl(ui, "3. Instance name");
                if field(ui, &mut c.name, "Instance name", 0.0).changed() {
                    c.touched = true;
                }
            });
        }
        modal_foot_h(ui, 53.3, |ui| {
            if !c.target.is_empty() {
                if btn("Check mods").icon("search").primary().big().enabled(!c.mc.is_empty() && (c.loader.is_empty() || !c.lver.is_empty())).show(ui).clicked() {
                    submit = Some(json!({"mc": c.mc, "loader": if c.loader.is_empty() { Value::Null } else { json!({"type": c.loader, "version": c.lver}) }}));
                }
            } else if btn("Create instance").icon("plus").primary().big().enabled(!c.name.trim().is_empty() && !c.mc.is_empty()).show(ui).clicked() {
                submit = Some(json!({"name": c.name.trim(), "mc": c.mc, "loader": if c.loader.is_empty() { Value::Null } else { json!({"type": c.loader, "version": c.lver}) }}));
            }
            if btn("Cancel").ghost().show(ui).clicked() {
                close = true;
            }
        });
    });
    if let Some(mc) = ask {
        if !mc.is_empty() {
            ask_loaders(app, &mc);
        }
    }
    if let Some(arg) = submit.clone().filter(|_| !c.target.is_empty()) {
        super::version::ask(app, &c.target, arg);
    } else if let Some(arg) = submit {
        app.sh.call("mod_create", "instance:create", arg);
        app.sh.goto = Some(View::Library);
    } else if !(closed || close) {
        app.views.modals.create = Some(c);
    }
}

struct Color32Danger;
impl Color32Danger {
    fn c() -> egui::Color32 {
        egui::Color32::from_rgb(0xff, 0x9f, 0xb0)
    }
}

fn delete(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(id) = app.views.confirm_delete.clone() else { return };
    let name = app.sh.instances.iter().find(|i| s(i, "id") == id).map(|i| s(i, "name").to_string()).unwrap_or_default();
    let body = format!("“{name}” goes to the trash with its worlds, mods and configuration. You can restore it for 30 days, then it is removed for good.");
    match ask_modal(ctx, "m_delete", "Delete this instance?", &[body], "Delete", true, Some("trash"), None, false) {
        Some(true) => {
            app.views.confirm_delete = None;
            app.sh.call("sf_del", "instance:delete", json!({"id": id}));
        }
        Some(false) => app.views.confirm_delete = None,
        None => {}
    }
}

fn dup(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut d) = app.views.modals.dup.take() else { return };
    let mut act = 0;
    let closed = modal(ctx, "m_dup", 520.0, |ui| {
        h2(ui, "Duplicate instance", 24.0);
        text_wrap(ui, "The copy gets the same mods, configuration and game options – good for testing new mods without risk to the original. Logs and screenshots are not copied.", 14.0, MUTED);
        lbl(ui, "Copy name");
        field(ui, &mut d.name, "Copy name", 0.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            checkbox(ui, &mut d.saves);
            text(ui, "Also copy worlds (takes more space)", 14.0, TEXT);
        });
        modal_foot(ui, |ui| {
            if btn("Duplicate").icon("copy").primary().show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").ghost().show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        app.sh.call("mod_dup", "instance:duplicate", json!({"id": d.id, "name": d.name, "saves": d.saves}));
    }
    if act == 0 && !closed {
        app.views.modals.dup = Some(d);
    }
}

fn look(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut l) = app.views.modals.look.take() else { return };
    let inst = app.sh.instances.iter().find(|i| s(i, "id") == l.id).cloned().unwrap_or(Value::Null);
    let mut act = 0;
    let mut reset = false;
    let closed = modal(ctx, "m_look", 520.0, |ui| {
        h2(ui, "Appearance and group", 24.0);
        // `.ap-prev`: a mini library tile (320px) with the chosen colour / emoji
        let (pr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 108.0), Sense::hover());
        let tile = Rect::from_center_size(pos2(pr.center().x, pr.top() + 8.0 + 48.0), vec2(320.0, 96.0));
        glass(ui.painter(), tile, 12.0);
        let hue = l.hue as f32;
        gradient_rrect(ui.painter(), tile, 12.0, 135.0, &[(0.0, hsl(hue, 70.0, 55.0, 0.24)), (0.55, hsl(hue, 70.0, 55.0, 0.04)), (1.0, Color32::TRANSPARENT)]);
        let mut shell = json!({"name": s(&inst, "name"), "logo": s(&inst, "logo"), "emoji": l.emoji});
        shell["accent"] = if l.custom { json!(l.hue) } else { Value::Null };
        let lr = Rect::from_min_size(pos2(tile.left() + 19.0, tile.top() + 19.0), vec2(58.0, 58.0));
        let hue_for_logo = if l.custom { hue } else { super::super::views::common::accent_of(&inst) };
        super::library::paint_logo_ex(app, ui, lr, &shell, hue_for_logo, 12.0, 3.0, 9.0, 30.0, 24.0);
        let tx = lr.right() + 14.0;
        let g = ui.painter().layout_no_wrap(s(&inst, "name").to_string(), heading(18.0), TEXT);
        ui.painter().galley(pos2(tx, tile.top() + 19.0 + 11.25 - g.size().y / 2.0 + 0.0), g, TEXT);
        let g = ui.painter().layout_no_wrap(format!("{} · {}", loader_label(&inst), s(&inst, "mcVersion")), bold(13.0), MUTED);
        ui.painter().galley(pos2(tx, tile.top() + 19.0 + 22.5 + 9.75 - g.size().y / 2.0), g, MUTED);
        // Color
        lbl(ui, "Color");
        let mut hv = l.hue;
        if slider_ex(ui, &mut hv, 0.0, 359.0, 1.0, 0.0, true) {
            l.hue = hv;
            l.custom = true;
        }
        ui.add_space(12.0 - 18.0 + 18.0 - 6.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Hue").into_owned(), bold(14.0), TEXT);
        ui.painter().galley(pos2(row.left(), row.top() + 4.0 + (21.0 - g.size().y) / 2.0), g, TEXT);
        let g = ui.painter().layout_no_wrap(format!("{}°", l.hue.round() as i64), heading(22.0), DIAMOND);
        ui.painter().galley(pos2(row.right() - g.size().x, row.center().y - g.size().y / 2.0), g, DIAMOND);
        // Emoji
        lbl(ui, "Icon (emoji) when the pack has none of its own");
        let w = ui.available_width();
        let (er, _) = ui.allocate_exact_size(vec2(w, 105.0), Sense::hover());
        let fr = Rect::from_min_size(er.min, vec2(64.0, 53.0));
        {
            let id = ui.id().with("emoji_in");
            let focused = ui.memory(|m| m.has_focus(id));
            sink(ui.painter(), fr, 8.0, FIELD_BG);
            if focused {
                ui.painter().rect_stroke(fr.expand(1.0), 9u8, egui::Stroke::new(2.0, rgba(154, 123, 255, 0.6)), egui::StrokeKind::Outside);
            }
            let shown_svg = paint_emoji(ui, fr.center(), 24.0, &l.emoji);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(fr.shrink2(vec2(8.0, 2.0))));
            let te = egui::TextEdit::singleline(&mut l.emoji).id(id).font(bold(20.0)).text_color(if shown_svg { Color32::TRANSPARENT } else { TEXT }).frame(egui::Frame::NONE).horizontal_align(egui::Align::Center).vertical_align(egui::Align::Center).char_limit(2).desired_width(fr.width() - 16.0);
            child.add_sized(fr.shrink2(vec2(8.0, 2.0)).size(), te);
        }
        let emojis = ["⛏️", "🗡️", "🏰", "🌲", "🚀", "🔮", "🧪", "🐉", "🎮", "🔥", "❄️", "🌸"];
        for (i, e) in emojis.iter().enumerate() {
            let (x, y) = if i < 7 { (er.left() + 76.0 + i as f32 * 52.0, er.top() + 6.5) } else { (er.left() + (i - 7) as f32 * 52.0, er.top() + 65.0) };
            let br = Rect::from_min_size(pos2(x, y), vec2(40.0, 40.0));
            let resp = ui.interact(br, ui.id().with(("emo", i)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(br, 8u8, white(0.08));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_emoji(ui, br.center(), 20.0, e);
            if resp.clicked() {
                l.emoji = e.to_string();
            }
        }
        lbl(ui, "Group (organizes the library)");
        field(ui, &mut l.group, "e.g. Survival, With friends", 0.0);
        modal_foot(ui, |ui| {
            if btn("Save").primary().show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").ghost().show(ui).clicked() {
                act = 2;
            }
            if btn("Default look").ghost().show(ui).clicked() {
                reset = true;
            }
        });
    });
    if reset {
        l.custom = false;
        l.hue = hue_of(&l.id) as f64;
        l.emoji.clear();
    }
    if act == 1 {
        let patch = json!({"accent": if l.custom { json!(l.hue as u32) } else { Value::Null }, "emoji": l.emoji, "group": l.group});
        app.sh.call("noop", "instance:update", json!({"id": l.id, "patch": patch}));
        app.sh.toast("Appearance saved.", "ok");
    }
    if act == 0 && !closed {
        app.views.modals.look = Some(l);
    }
}

