//! Mod updates and modpack updates (check, choose, preview changes, apply).
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use egui::{vec2, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, ToastAct, View};
use super::common::*;

#[derive(Default)]
pub struct ModUpd {
    pub id: String,
    pub name: String,
    pub mc: String,
    pub list: Option<Vec<Value>>,
    pub err: String,
    pub sel: HashSet<String>,
}

#[derive(Default)]
pub struct PackUpd {
    pub id: String,
    pub info: Value,
    pub version: String,
    pub busy: bool,
    pub diff: Option<Value>,
    pub overwrite: bool,
    pub err: String,
}

#[derive(Default)]
pub struct PuState {
    pub mods: Option<ModUpd>,
    pub pack: Option<PackUpd>,
    pub banner: HashMap<String, Value>,
    /// When the page of an instance last asked about its pack.
    pub asked: HashMap<String, Instant>,
    focused: bool,
}

pub fn open_mods(app: &mut GlassApp, inst: &Value) {
    let id = s(inst, "id").to_string();
    app.views.pu.mods = Some(ModUpd { id: id.clone(), name: s(inst, "name").into(), mc: s(inst, "mcVersion").into(), ..Default::default() });
    app.sh.call("pu_mods", "update:checkMods", json!({"id": id}));
}

pub fn open_pack(app: &mut GlassApp, id: &str) {
    app.views.pu.pack = Some(PackUpd { id: id.into(), busy: true, ..Default::default() });
    app.sh.call("pu_chk", "update:checkPack", json!({"id": id, "fresh": true}));
}

/// Called when an instance page is shown: asks whether a newer pack version exists, again after some time.
/// (Packs are also checked in the background, see `watch.rs`.)
pub fn ensure_banner(app: &mut GlassApp, id: &str) {
    if app.views.pu.asked.get(id).is_none_or(|t| t.elapsed() >= crate::watch::GAP) {
        app.views.pu.asked.insert(id.into(), Instant::now());
        app.sh.call(&format!("pu_bn:{id}"), "update:checkPack", json!({"id": id}));
    }
}

/// News from the background check.
pub fn on_event(app: &mut GlassApp, name: &str, p: &Value) {
    if name == "pack:state" {
        let (id, info) = (s(p, "id").to_string(), p["info"].clone());
        if s(p, "kind") == "friend" {
            super::friends::set_news(app, &id, info);
        } else {
            app.views.pu.banner.insert(id, info);
        }
        return;
    }
    let list = p.as_array().cloned().unwrap_or_default();
    let (text, act) = match list.as_slice() {
        [] => return,
        [x] if s(x, "kind") == "friend" => (format!("{} has a new version of “{}”.", s(x, "label"), s(x, "name")), ("Open".to_string(), ToastAct::Go(View::Instance(s(x, "id").into())))),
        [x] => (format!("A new version of “{}” is available: {}.", s(x, "name"), s(x, "label")), ("See changes".to_string(), ToastAct::Pack(s(x, "id").into()))),
        l => (format!("New versions are waiting for {} modpacks.", l.len()), ("Library".to_string(), ToastAct::Go(View::Library))),
    };
    app.sh.toast_act(text, "info", Some(act));
    // the player may be in another window: the message waits for them
    if let Some(t) = app.sh.toasts.last_mut() {
        t.hold = true;
    }
}

pub fn banner(app: &mut GlassApp, ui: &mut Ui, id: &str) {
    let Some(info) = app.views.pu.banner.get(id).cloned() else { return };
    if !b(&info, "available") {
        return;
    }
    let (cur, latest) = (s(&info, "current").to_string(), s(&info["latest"], "name").to_string());
    let mut go = false;
    panel(ui, 16.0, |ui| {
        ui.horizontal(|ui| {
            paint_icon(ui, egui::Rect::from_min_size(ui.cursor().min, vec2(22.0, 22.0)), "arrow-up", DIAMOND);
            ui.add_space(30.0);
            ui.vertical(|ui| {
                text_bold(ui, "A new modpack version is available", 14.5, TEXT);
                text_wrap(ui, format!("{} → {}. You will see what changes before we touch anything – and a snapshot is taken before updating so you can roll back.", if cur.is_empty() { "Current version" } else { &cur }, latest), 12.5, MUTED);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if btn("See changes").primary().show(ui).clicked() {
                    go = true;
                }
            });
        });
    });
    ui.add_space(10.0);
    if go {
        open_pack(app, id);
    }
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("").to_string();
    let mut parts = key.splitn(2, ':');
    let kind = parts.next().unwrap_or("");
    let id = parts.next().unwrap_or("").to_string();
    let pu = &mut app.views.pu;
    match kind {
        "pu_bn" => {
            if ok {
                pu.banner.insert(id, v["data"].clone());
            }
        }
        "pu_mods" => {
            if let Some(m) = pu.mods.as_mut() {
                if ok {
                    let l = v["data"].as_array().cloned().unwrap_or_default();
                    m.sel = l.iter().map(|u| s(u, "fileName").to_string()).collect();
                    m.list = Some(l);
                } else {
                    m.err = err;
                    m.list = Some(vec![]);
                }
            }
        }
        "pu_modsdo" => {
            if ok {
                let n = v["data"]["updated"].as_array().map(|a| a.len()).unwrap_or(0);
                let f = v["data"]["failures"].as_array().map(|a| a.len()).unwrap_or(0);
                app.sh.toast(if n > 0 { format!("Updated {n} mod(s).") } else { "Nothing was updated.".into() }, if f > 0 { "warn" } else { "ok" });
                let cur = app.views.inst.id.clone();
                super::safety::offer_missing(app, &cur, &v["data"]["failures"]);
                app.sh.call(&format!("ins_mods:{cur}"), "mods:list", json!({"id": cur}));
            } else {
                app.sh.toast(err, "error");
            }
        }
        "pu_chk" => {
            if let Some(p) = pu.pack.as_mut() {
                p.busy = false;
                if ok && b(&v["data"], "supported") {
                    p.version = s(&v["data"]["latest"], "id").to_string();
                    p.info = v["data"].clone();
                } else if ok {
                    pu.pack = None;
                    app.sh.toast("This instance does not come from a modpack that can be updated.", "warn");
                } else {
                    pu.pack = None;
                    app.sh.toast(err, "error");
                }
            }
        }
        "pu_prev" => {
            if let Some(p) = pu.pack.as_mut() {
                p.busy = false;
                if ok {
                    p.diff = Some(v["data"].clone());
                } else {
                    p.err = err;
                }
            }
        }
        "pu_apply" => {
            let pid = pu.pack.take().map(|p| p.id).unwrap_or_default();
            pu.banner.remove(&pid);
            pu.asked.remove(&pid);
            if ok {
                app.sh.toast(format!("Modpack updated to {}.", s(&v["data"], "versionName")), "ok");
                super::safety::offer_missing(app, &pid, &v["data"]["failures"]);
                let cur = app.views.inst.id.clone();
                app.sh.call(&format!("ins_mods:{cur}"), "mods:list", json!({"id": cur}));
            } else {
                app.sh.toast(err, "error");
            }
        }
        _ => {}
    }
}

pub fn show(app: &mut GlassApp, ctx: &egui::Context) {
    // back in the launcher: a good moment to look for new versions
    let focused = ctx.input(|i| i.focused);
    if focused && !app.views.pu.focused {
        app.sh.call("noop", "update:packs", Value::Null);
    }
    app.views.pu.focused = focused;
    mods_dialog(app, ctx);
    pack_dialog(app, ctx);
}

fn mods_dialog(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut m) = app.views.pu.mods.take() else { return };
    let mut run: Option<Vec<String>> = None;
    let mut close = false;
    let closed = modal(ctx, "m_modupd", 760.0, |ui| {
        h2(ui, "Mod updates", 24.0);
        match &m.list {
            None => {
                text(ui, "Checking for newer mod versions…", 13.5, MUTED);
            }
            Some(l) if l.is_empty() => {
                if m.err.is_empty() {
                    text_bold(ui, "Everything is up to date", 15.0, TEXT);
                    text_wrap(ui, format!("The mods in “{}” are at the latest versions matching Minecraft {}.", m.name, m.mc), 13.0, MUTED);
                } else {
                    text_wrap(ui, m.err.clone(), 13.0, EMBER);
                }
            }
            Some(l) => {
                text_wrap(ui, format!("Updates available: {}. Versions are matched to Minecraft {}. A snapshot is taken before the change.", l.len(), m.mc), 13.0, MUTED);
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    for u in l {
                        let fname = s(u, "fileName").to_string();
                        let mut on = m.sel.contains(&fname);
                        ui.horizontal(|ui| {
                            if checkbox(ui, &mut on).changed() {
                                if on { m.sel.insert(fname.clone()); } else { m.sel.remove(&fname); }
                            }
                            ui.vertical(|ui| {
                                text_bold(ui, s(u, "name").to_string(), 14.0, TEXT);
                                text(ui, format!("{} → {}", s(u, "current"), s(u, "latest")), 12.5, MUTED);
                            });
                            if s(u, "release") != "Release" && !s(u, "release").is_empty() {
                                chip(ui, s(u, "release"), ChipKind::Plain);
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if m.list.as_ref().map(|l| !l.is_empty()).unwrap_or(false) {
                if btn(&format!("Update ({})", m.sel.len())).icon("arrow-up").primary().show(ui).clicked() && !m.sel.is_empty() {
                    run = Some(m.sel.iter().cloned().collect());
                }
            }
            if btn("Close").ghost().show(ui).clicked() {
                close = true;
            }
        });
    });
    if let Some(only) = run {
        app.sh.call("pu_modsdo", "update:mods", json!({"id": m.id, "only": only}));
    } else if !closed && !close {
        app.views.pu.mods = Some(m);
    }
}

fn diff_list(ui: &mut Ui, title: &str, items: &Value) {
    let Some(a) = items.as_array().filter(|a| !a.is_empty()) else { return };
    egui::CollapsingHeader::new(egui::RichText::new(format!("{} ({})", crate::native::i18n::tr(title), a.len())).color(TEXT).strong()).default_open(a.len() <= 12).show(ui, |ui| {
        for x in a.iter().take(60) {
            let ver = match (x["from"].as_str(), x["to"].as_str()) {
                (Some(f), Some(t)) => format!("{f} → {t}"),
                (_, Some(t)) => t.to_string(),
                (Some(f), _) => f.to_string(),
                _ => String::new(),
            };
            ui.horizontal(|ui| {
                text(ui, s(x, "name").to_string(), 13.0, TEXT);
                text(ui, ver, 12.0, FAINT);
            });
        }
        if a.len() > 60 {
            text(ui, format!("…and {} more", a.len() - 60), 12.0, FAINT);
        }
    });
}

fn pack_dialog(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut p) = app.views.pu.pack.take() else { return };
    enum Act { None, Preview, Apply, Cancel, Back }
    let mut act = Act::None;
    let closed = modal(ctx, "m_packupd", 760.0, |ui| {
        h2(ui, "Modpack update", 24.0);
        if p.busy && p.info.is_null() {
            text(ui, "Checking available versions…", 13.5, MUTED);
        } else if p.busy {
            text(ui, "Downloading the new modpack version and comparing mods…", 13.5, MUTED);
            if btn("Cancel").ghost().show(ui).clicked() {
                act = Act::Cancel;
            }
        } else if let Some(d) = &p.diff {
            ui.horizontal(|ui| {
                for (k, l) in [("added", "new"), ("updated", "updated"), ("removed", "removed")] {
                    ui.vertical(|ui| {
                        text_bold(ui, d[k].as_array().map(|a| a.len()).unwrap_or(0).to_string(), 20.0, TEXT);
                        text(ui, l, 12.0, FAINT);
                    });
                    ui.add_space(24.0);
                }
                ui.vertical(|ui| {
                    text_bold(ui, d["keptUser"].as_u64().unwrap_or(0).to_string(), 20.0, TEXT);
                    text(ui, "yours kept", 12.0, FAINT);
                });
            });
            if s(d, "mcFrom") != s(d, "mcTo") || s(d, "loaderFrom") != s(d, "loaderTo") {
                text_wrap(ui, format!("This version changes Minecraft ({} → {}) and/or the loader ({} → {}). Worlds from other versions may not open.", s(d, "mcFrom"), s(d, "mcTo"), s(d, "loaderFrom"), s(d, "loaderTo")), 12.5, EMBER);
            }
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                diff_list(ui, "New", &d["added"]);
                diff_list(ui, "Updated", &d["updated"]);
                diff_list(ui, "Removed from the pack", &d["removed"]);
            });
            let nf = d["failures"].as_array().map(|a| a.len()).unwrap_or(0);
            if nf > 0 {
                text_wrap(ui, format!("{nf} file(s) from the new version will have to be downloaded manually."), 12.5, EMBER);
            }
            ui.horizontal(|ui| {
                checkbox(ui, &mut p.overwrite);
                text(ui, "Also overwrite my config changes with the settings from the new version", 12.5, TEXT);
            });
            text_wrap(ui, "Your own mods, worlds and game options stay. Before the change the launcher takes a snapshot you can restore with one click.", 12.5, FAINT);
            ui.horizontal(|ui| {
                if btn("Update modpack").icon("arrow-up").primary().show(ui).clicked() {
                    act = Act::Apply;
                }
                if btn("Back").ghost().show(ui).clicked() {
                    act = Act::Back;
                }
            });
        } else {
            text(ui, format!("Current version: {}", if s(&p.info, "current").is_empty() { "—" } else { s(&p.info, "current") }), 13.5, TEXT);
            let cur = s(&p.info, "currentId").to_string();
            let items: Vec<(String, String)> = p.info["versions"].as_array().map(|a| a.iter().map(|v| (s(v, "id").to_string(), format!("{}{}", s(v, "name"), if s(v, "id") == cur { " (current)" } else { "" }))).collect()).unwrap_or_default();
            let its: Vec<(&str, String)> = items.iter().map(|(i, n)| (i.as_str(), n.clone())).collect();
            text(ui, "Update to", 12.5, MUTED);
            dropdown(ui, "pu_ver_dd", &its, &mut p.version, 440.0);
            text_wrap(ui, "We first show the list of changes – nothing is changed until you confirm.", 12.5, FAINT);
            if !p.err.is_empty() {
                text_wrap(ui, p.err.clone(), 12.5, EMBER);
            }
            ui.horizontal(|ui| {
                if btn("Check changes").primary().show(ui).clicked() && !p.version.is_empty() && p.version != cur {
                    act = Act::Preview;
                }
                if btn("Cancel").ghost().show(ui).clicked() {
                    act = Act::Cancel;
                }
            });
        }
    });
    match act {
        Act::Preview => {
            p.busy = true;
            p.err.clear();
            app.sh.call("pu_prev", "update:pack", json!({"id": p.id, "versionId": p.version, "apply": false}));
            app.views.pu.pack = Some(p);
        }
        Act::Apply => {
            app.sh.call("pu_apply", "update:pack", json!({"id": p.id, "versionId": p.version, "apply": true, "overwriteConfig": p.overwrite}));
            p.busy = true;
            app.views.pu.pack = Some(p);
        }
        Act::Back => {
            p.diff = None;
            app.views.pu.pack = Some(p);
        }
        Act::Cancel => {
            if p.busy {
                app.sh.call("noop", "task:cancel", json!({}));
            }
        }
        Act::None => {
            if !closed {
                app.views.pu.pack = Some(p);
            }
        }
    }
}
