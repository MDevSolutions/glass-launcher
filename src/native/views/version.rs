//! Changing the Minecraft / loader version of an instance (the picker is shared with "New instance") and the choice
//! between two versions of a world when the automatic cloud finds a conflict.
use egui::{vec2, Sense};
use serde_json::{json, Value};

use super::super::i18n::tr;
use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, View};
use super::common::*;

#[derive(Default)]
pub struct VersionState {
    /// Waiting for `version:plan`: id, target.
    asked: Option<(String, Value)>,
    plan: Option<Plan>,
    /// Conflicts found before starting a game: (what to start, worlds).
    conflict: Option<(Value, Vec<Value>)>,
    /// Downloads still running after "take the cloud version".
    waiting: usize,
}

struct Plan {
    id: String,
    target: Value,
    items: Vec<Value>,
    disable: bool,
}

pub fn label(t: &Value) -> String {
    let l = &t["loader"];
    if l.is_object() {
        format!("{} · {}", s(t, "mc"), loader_label(&json!({"loader": l})))
    } else {
        format!("{} · Vanilla", s(t, "mc"))
    }
}

pub fn ask(app: &mut GlassApp, id: &str, target: Value) {
    let mut arg = target.clone();
    arg["id"] = json!(id);
    app.views.ver.asked = Some((id.to_string(), target));
    app.sh.call("vc_plan", "version:plan", arg);
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("Error").to_string();
    match key {
        "vc_plan" => {
            let Some((id, target)) = app.views.ver.asked.take() else { return };
            if ok {
                app.views.ver.plan = Some(Plan { id, target, items: v["data"].as_array().cloned().unwrap_or_default(), disable: true });
            } else {
                app.sh.toast(err, "error");
            }
        }
        "vc_pull" => {
            let w = app.views.ver.waiting.saturating_sub(1);
            app.views.ver.waiting = w;
            if !ok {
                app.views.ver.conflict = None;
                app.sh.toast(err.replace("LOCAL_CHANGES: ", ""), "error");
            } else if w == 0 {
                if let Some((what, _)) = app.views.ver.conflict.take() {
                    start(app, what);
                }
            }
        }
        k if k.starts_with("vc_apply:") => {
            let id = k[9..].to_string();
            if !ok {
                app.sh.toast(err, "error");
                return;
            }
            let d = &v["data"];
            app.sh.toast(format!("The version is changed. Files updated: {}.", n(d, "updated")), "ok");
            let off = d["disabled"].as_array().map(|a| a.len()).unwrap_or(0);
            if off > 0 {
                app.sh.toast(format!("Switched off, because there is no version for them: {off}."), "warn");
            }
            super::safety::offer_missing(app, &id, &d["failures"]);
            super::instance::load_mods(app, &id);
            app.views.inst.snaps.remove(&id);
            super::worlds::stale(app);
        }
        _ => {}
    }
}

fn start(app: &mut GlassApp, mut what: Value) {
    what["cloud"] = json!(false);
    super::play(app, what);
}

/// `instance:play` answered with conflicts instead of starting the game.
pub fn conflict(app: &mut GlassApp, worlds: &Value) {
    app.sh.launching = None;
    app.sh.goto = Some(View::Library);
    app.views.ver.conflict = Some((app.views.last_play.clone(), worlds.as_array().cloned().unwrap_or_default()));
}

pub fn show(app: &mut GlassApp, ctx: &egui::Context) {
    if std::env::var("GLASS_MODAL").as_deref() == Ok("plan") && app.views.ver.plan.is_none() && app.sh.loaded {
        let it = |n: &str, s: &str, t: &str| json!({"name": n, "state": s, "to": t, "fileName": "x.jar", "folder": "mods"});
        app.views.ver.plan = Some(Plan { id: "fab".into(), target: json!({"mc": "1.21.8", "loader": {"type": "fabric", "version": "0.17.2"}}), items: vec![it("Sodium", "update", "0.7.0"), it("Lithium", "ok", ""), it("Old Mod", "none", ""), it("my-own.jar", "unknown", "")], disable: true });
    }
    if std::env::var("GLASS_MODAL").as_deref() == Ok("conflict") && app.sh.loaded && app.views.ver.conflict.is_none() {
        let now = chrono::Utc::now().timestamp_millis();
        app.views.ver.conflict = Some((json!({"id": "fab"}), vec![json!({"key": "a/Home", "name": "Home", "local": now - 7_200_000, "remote": now - 3_600_000, "device": "LAPTOP"})]));
    }
    plan(app, ctx);
    conflict_dialog(app, ctx);
}

fn plan(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut p) = app.views.ver.plan.take() else { return };
    let name = app.sh.instances.iter().find(|i| s(i, "id") == p.id).map(|i| s(i, "name").to_string()).unwrap_or_default();
    let of = |st: &str| p.items.iter().filter(|i| s(i, "state") == st).cloned().collect::<Vec<_>>();
    let (upd, ok, none, unk) = (of("update"), of("ok"), of("none"), of("unknown"));
    let mut act = 0;
    let closed = modal(ctx, "m_vc_plan", 680.0, |ui| {
        h2(ui, &format!("{name} → {}", label(&p.target)), 23.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            chip(ui, &format!("work as they are: {}", ok.len()), ChipKind::Ok);
            chip(ui, &format!("will be updated: {}", upd.len()), ChipKind::Diamond);
            if !none.is_empty() {
                chip(ui, &format!("no version: {}", none.len()), ChipKind::Warn);
            }
            if !unk.is_empty() {
                chip(ui, &format!("unknown: {}", unk.len()), ChipKind::Plain);
            }
        });
        egui::ScrollArea::vertical().id_salt("vc").max_height(300.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (title, list, col) in [("There is no version for the new Minecraft or loader", &none, EMBER), ("The launcher cannot check these (added by hand)", &unk, FAINT), ("Will be updated", &upd, DIAMOND)] {
                if list.is_empty() {
                    continue;
                }
                clbl(ui, title);
                for i in list {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 34.0), Sense::hover());
                    sink(ui.painter(), r, 8.0, FIELD_BG);
                    ui.painter().circle_filled(egui::pos2(r.left() + 16.0, r.center().y), 3.5, col);
                    let g = one_line(ui.painter(), s(i, "name"), bold(13.5), TEXT, r.width() * 0.55);
                    ui.painter().galley(egui::pos2(r.left() + 30.0, r.center().y - g.size().y / 2.0), g, TEXT);
                    if !s(i, "to").is_empty() {
                        let g = one_line(ui.painter(), s(i, "to"), body(12.5), MUTED, r.width() * 0.32);
                        ui.painter().galley(egui::pos2(r.right() - 14.0 - g.size().x, r.center().y - g.size().y / 2.0), g, MUTED);
                    }
                }
            }
        });
        if !none.is_empty() {
            check_row(ui, &mut p.disable, "Switch off mods that have no version (otherwise the game will probably not start)");
        }
        notice_box(ui, "info", "A snapshot and copies of all worlds are made first. A world opened in a newer Minecraft cannot go back to an older one – then you restore its copy from the Worlds tab.", false);
        modal_foot(ui, |ui| {
            if btn("Change version").icon("refresh").primary().show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        let mut arg = p.target.clone();
        arg["id"] = json!(p.id);
        arg["disable"] = json!(p.disable);
        app.sh.call(&format!("vc_apply:{}", p.id), "version:apply", arg);
    } else if act == 0 && !closed {
        app.views.ver.plan = Some(p);
    }
}

fn conflict_dialog(app: &mut GlassApp, ctx: &egui::Context) {
    if app.views.ver.waiting > 0 {
        return;
    }
    let Some((what, worlds)) = app.views.ver.conflict.clone() else { return };
    let pl = app.sh.lang_pl();
    let mut act = 0;
    let closed = modal(ctx, "m_conflict", 640.0, |ui| {
        h2(ui, "Which save do you want to play?", 24.0);
        text_wrap(ui, "These worlds changed both on this computer and in the cloud since the last sync. Whatever you choose, the other version is not lost: it stays among the copies or in the cloud history.", 14.0, MUTED);
        for w in &worlds {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::hover());
            sink(ui.painter(), r, 10.0, FIELD_BG);
            let g = one_line(ui.painter(), s(w, "name"), bold(15.0), TEXT, r.width() - 32.0);
            ui.painter().galley(egui::pos2(r.left() + 16.0, r.top() + 10.0), g, TEXT);
            let when = |k: &str| if n(w, k) > 0 { super::saves::fmt_when(n(w, k) as f64, pl) } else { "?".into() };
            let dev = if s(w, "device").is_empty() { String::new() } else { format!(" ({})", s(w, "device")) };
            let line = format!("{}: {}   ·   {}: {}{dev}", tr("this computer"), when("local"), tr("cloud"), when("remote"));
            let g = one_line(ui.painter(), &line, body(13.0), MUTED, r.width() - 32.0);
            ui.painter().galley(egui::pos2(r.left() + 16.0, r.top() + 36.0), g, MUTED);
        }
        modal_foot(ui, |ui| {
            if btn("From the cloud").icon("cloud-down").primary().show(ui).clicked() {
                act = 1;
            }
            if btn("From this computer").icon("play").show(ui).clicked() {
                act = 2;
            }
            if btn("Do not play").ghost().show(ui).clicked() {
                act = 3;
            }
        });
    });
    match act {
        1 => {
            app.views.ver.waiting = worlds.len();
            for w in &worlds {
                app.sh.call("vc_pull", "sync:pull", json!({"key": s(w, "key"), "instId": s(&what, "id"), "confirmOverwrite": true}));
            }
        }
        2 => {
            app.views.ver.conflict = None;
            start(app, what);
        }
        3 => app.views.ver.conflict = None,
        _ if closed => app.views.ver.conflict = None,
        _ => {}
    }
}

