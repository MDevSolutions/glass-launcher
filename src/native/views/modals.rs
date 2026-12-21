//! Dialogs: new instance, delete, duplicate, appearance.
use std::collections::HashMap;

use egui::Ui;
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, View};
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
            if let Some(c) = m.create.as_mut() {
                if c.mc.is_empty() {
                    c.mc = list.iter().find(|x| s(x, "type") == "release").map(|x| s(x, "id").to_string()).unwrap_or_default();
                }
            }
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
    if app.views.open_create && app.views.modals.create.is_none() {
        app.views.open_create = false;
        app.views.modals.create = Some(Create { loader: "fabric".into(), ..Default::default() });
        if app.views.modals.mc_list.is_none() && !app.views.modals.mc_loading {
            app.views.modals.mc_loading = true;
            app.views.modals.mc_error = false;
            app.sh.call("mod_mc", "meta:mcVersions", json!({}));
        }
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
    let closed = modal(ctx, "m_create", 640.0, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                h2(ui, "New instance", 21.0);
                text_wrap(ui, "An empty instance with the Minecraft version you choose and an optional loader. You can add mods and packs afterwards.", 13.5, MUTED);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if btn("").icon("x").ghost().small().show(ui).clicked() {
                    close = true;
                }
            });
        });
        if loading || (list.is_none() && !error) {
            text(ui, "Loading the Minecraft version list…", 13.5, MUTED);
            return;
        }
        let Some(list) = list else {
            text_wrap(ui, "Could not load the Minecraft version list. Check your connection (Settings → Data and diagnostics → Connection test).", 13.5, Color32Danger::c());
            return;
        };
        let avail_for = |t: &str, mc: &str| -> Option<bool> { lmap.get(&format!("{t}|{mc}")).map(|l| !l.is_empty()) };
        if !c.loader.is_empty() && avail_for(&c.loader, &c.mc) == Some(false) {
            c.loader.clear();
        }
        lbl(ui, "1. Minecraft version");
        let vers: Vec<&Value> = list.iter().filter(|v| s(v, "type") == "release" || (c.snap && s(v, "type") == "snapshot")).collect();
        let items: Vec<(&str, String)> = vers.iter().enumerate().map(|(i, v)| (s(v, "id"), if i == 0 && s(v, "type") == "release" { format!("{}   · latest version", s(v, "id")) } else if s(v, "type") == "snapshot" { format!("{}   · snapshot", s(v, "id")) } else { s(v, "id").to_string() })).collect();
        ui.horizontal(|ui| {
            if dropdown(ui, "cr_mc", &items, &mut c.mc, ui.available_width() - 180.0) {
                c.lver.clear();
            }
            checkbox(ui, &mut c.snap);
            text(ui, "Show snapshots", 13.5, MUTED);
        });
        ask = Some(c.mc.clone());
        let mc_now = c.mc.clone();
        let avail = |t: &str| avail_for(t, &mc_now);
        lbl(ui, "2. Mod loader");
        ui.horizontal_wrapped(|ui| {
            for (id, label, hint) in LOADERS {
                let off = !id.is_empty() && avail(id) == Some(false);
                let mut v = c.loader.clone();
                let items = [(id, label.to_string())];
                let _ = (&items, &mut v);
                let on = c.loader == id;
                let r = ui.add_enabled_ui(!off, |ui| btn(label).min_width(110.0).show(ui)).inner;
                if on {
                    let rr = r.rect;
                    ui.painter().rect_stroke(rr, 10u8, egui::Stroke::new(1.5, DIAMOND), egui::StrokeKind::Outside);
                }
                if r.on_hover_text(if off { format!("{label} does not support Minecraft {}", c.mc) } else { hint.to_string() }).clicked() {
                    c.loader = id.to_string();
                    c.lver.clear();
                }
            }
        });
        let hint = LOADERS.iter().find(|l| l.0 == c.loader).map(|l| l.2).unwrap_or("");
        text(ui, hint, 12.5, FAINT);
        if !c.loader.is_empty() {
            let lv = lmap.get(&format!("{}|{}", c.loader, c.mc)).cloned().unwrap_or_default();
            if c.lver.is_empty() || !lv.iter().any(|l| s(l, "version") == c.lver) {
                c.lver = default_lver(&lv);
            }
            lbl(ui, &format!("{} version", LOADERS.iter().find(|l| l.0 == c.loader).map(|l| l.1).unwrap_or("")));
            let it: Vec<(&str, String)> = lv.iter().map(|l| (s(l, "version"), format!("{}{}", s(l, "version"), if b(l, "recommended") { "   · recommended" } else if !b(l, "stable") { "   · beta version" } else { "" }))).collect();
            dropdown(ui, "cr_lv", &it, &mut c.lver, 0.0);
        }
        if !c.touched {
            let ln = LOADERS.iter().find(|l| l.0 == c.loader).map(|l| l.1).unwrap_or("");
            c.name = format!("Minecraft {} {}", c.mc, if c.loader.is_empty() { "" } else { ln }).trim().to_string();
        }
        lbl(ui, "3. Instance name");
        if field(ui, &mut c.name, "Instance name", 0.0).changed() {
            c.touched = true;
        }
        ui.horizontal(|ui| {
            if btn("Create instance").icon("plus").primary().big().enabled(!c.name.trim().is_empty() && !c.mc.is_empty()).show(ui).clicked() {
                submit = Some(json!({"name": c.name.trim(), "mc": c.mc, "loader": if c.loader.is_empty() { Value::Null } else { json!({"type": c.loader, "version": c.lver}) }}));
            }
            if btn("Cancel").show(ui).clicked() {
                close = true;
            }
        });
    });
    if let Some(mc) = ask {
        if !mc.is_empty() {
            ask_loaders(app, &mc);
        }
    }
    if let Some(arg) = submit {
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
    let mut act = 0;
    let closed = modal(ctx, "m_delete", 480.0, |ui| {
        h2(ui, "Delete instance?", 20.0);
        text_wrap(ui, format!("“{name}” will be deleted together with its mods, configuration and worlds. This cannot be undone."), 13.5, MUTED);
        ui.horizontal(|ui| {
            if btn("Delete").icon("trash").danger().show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        app.sh.call("mod_ok", "instance:delete", json!({"id": id}));
    }
    if act != 0 || closed {
        app.views.confirm_delete = None;
    }
}

fn dup(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut d) = app.views.modals.dup.take() else { return };
    let mut act = 0;
    let closed = modal(ctx, "m_dup", 520.0, |ui| {
        h2(ui, "Duplicate instance", 20.0);
        text_wrap(ui, "The copy gets the same mods, configuration and game options – good for testing new mods without risk to the original. Logs and screenshots are not copied.", 13.5, MUTED);
        lbl(ui, "Copy name");
        field(ui, &mut d.name, "Copy name", 0.0);
        ui.horizontal(|ui| {
            checkbox(ui, &mut d.saves);
            text(ui, "Also copy worlds (takes more space)", 13.5, TEXT);
        });
        ui.horizontal(|ui| {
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
    let mut act = 0;
    let closed = modal(ctx, "m_look", 520.0, |ui| {
        h2(ui, "Appearance and group", 20.0);
        lbl(ui, "Color");
        let mut hue = l.hue;
        if slider(ui, &mut hue, 0.0, 359.0, 1.0, 0.0) {
            l.hue = hue;
            l.custom = true;
        }
        lbl(ui, "Icon (emoji) when the pack has none of its own");
        field(ui, &mut l.emoji, "—", 120.0);
        lbl(ui, "Group (organizes the library)");
        field(ui, &mut l.group, "e.g. Survival, With friends", 0.0);
        ui.horizontal(|ui| {
            if btn("Save").primary().show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").show(ui).clicked() {
                act = 2;
            }
            if btn("Default color").ghost().show(ui).clicked() {
                l.custom = false;
                l.hue = hue_of(&l.id) as f64;
            }
        });
    });
    if act == 1 {
        let patch = json!({"accent": if l.custom { json!(l.hue as u32) } else { Value::Null }, "emoji": l.emoji, "group": l.group});
        app.sh.call("noop", "instance:update", json!({"id": l.id, "patch": patch}));
        app.sh.toast("Appearance saved.", "ok");
    }
    if act == 0 && !closed {
        app.views.modals.look = Some(l);
    }
}

#[allow(dead_code)]
fn unused(_: &mut Ui) {}
