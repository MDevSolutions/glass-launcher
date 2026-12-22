//! Favourite servers: status preview and one-click join.
use egui::{pos2, vec2, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::GlassApp;
use super::common::*;
use super::page_head;

#[derive(Default)]
pub struct ServersState {
    pub started: bool,
    pub list: Vec<Value>,
    pub status: std::collections::HashMap<String, Value>,
    pub name: String,
    pub addr: String,
    pub inst: String,
    pub confirm_rm: Option<(String, String)>,
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    if key == "srv_list" {
        if ok {
            app.views.srv.list = v["data"].as_array().cloned().unwrap_or_default();
            if !app.views.srv.name.is_empty() || !app.views.srv.addr.is_empty() {
                // a server was just added
            }
        } else {
            app.sh.toast(v["error"].as_str().unwrap_or("Error").to_string(), "error");
        }
        ping_all(app);
    } else if key == "srv_imp" {
        if ok {
            let d = &v["data"];
            app.views.srv.list = d["list"].as_array().cloned().unwrap_or_default();
            let added = d["added"].as_i64().unwrap_or(0);
            if added > 0 {
                app.sh.toast(format!("Added {added} {}.", if added == 1 { "server" } else { "servers" }), "ok");
            } else {
                app.sh.toast("All servers from this instance are already on the list.".to_string(), "info");
            }
            ping_all(app);
        } else {
            app.sh.toast(v["error"].as_str().unwrap_or("Error").to_string(), "error");
        }
    } else if let Some(id) = key.strip_prefix("srv_ping:") {
        let val = if ok { v["data"].clone() } else { json!({"online": false, "error": v["error"]}) };
        app.views.srv.status.insert(id.to_string(), val);
    }
}

fn ping(app: &mut GlassApp, id: &str, addr: &str) {
    app.views.srv.status.insert(id.to_string(), json!({"loading": true}));
    app.sh.call(&format!("srv_ping:{id}"), "servers:ping", json!({"address": addr}));
}

fn ping_all(app: &mut GlassApp) {
    let list = app.views.srv.list.clone();
    for s_ in &list {
        ping(app, s(s_, "id"), s(s_, "address"));
    }
}

fn group(n: f64, pl: bool) -> String {
    let s = format!("{}", n.round() as i64);
    let sep = if pl { "\u{a0}" } else { "," };
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 && c != '-' {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    if !app.views.srv.started {
        app.views.srv.started = true;
        app.sh.call("srv_list", "servers:list", Value::Null);
    }
    let insts: Vec<(String, String)> = app.sh.instances.iter().map(|i| (s(i, "id").to_string(), format!("{} · {}", s(i, "name"), s(i, "mcVersion")))).collect();
    let mut imp: Option<String> = None;
    let imp_items: Vec<(&str, String, bool)> = app.sh.instances.iter().map(|i| ("cube", s(i, "name").to_string(), false)).collect();
    let imp_id = ui.id().with("srv_import_menu");
    let mut imp_anchor = Rect::NOTHING;
    page_head(ui, "Servers", "Favourite servers with a status preview and one-click join.", |ui| {
        let r = btn("Import from game").icon("download").show(ui);
        imp_anchor = r.rect;
        if r.clicked() {
            if imp_items.is_empty() {
                imp = Some(String::new());
            } else {
                menu_open(ui.ctx(), imp_id, true);
            }
        }
    });
    if let Some(i) = popup_menu(ui.ctx(), imp_id, imp_anchor, &imp_items) {
        imp = Some(s(&app.sh.instances[i], "id").to_string());
    }
    match imp {
        Some(id) if id.is_empty() => app.sh.toast("First create an instance.", "warn"),
        Some(id) => app.sh.call("srv_imp", "servers:importDat", json!({"id": id})),
        None => {}
    }
    let mut add = false;
    // `.srv-add`: panel (padding 22) with a grid 1fr 1.6fr 1fr auto, gap 12
    panel(ui, 24.0, |ui| {
        ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
        let add_w = {
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Add").into_owned(), bold(14.0), TEXT);
            g.size().x + 36.0 + 26.0
        };
        ui.horizontal(|ui| {
            let fr = (ui.available_width() - 36.0 - add_w) / 3.6;
            let st = &mut app.views.srv;
            field(ui, &mut st.name, "Name (optional)", fr);
            let r = field(ui, &mut st.addr, "Address, e.g. mc.example.com", fr * 1.6);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                add = true;
            }
            let mut items: Vec<(&str, String)> = vec![("", "Last played instance".to_string())];
            for (id, l) in &insts {
                items.push((id.as_str(), l.clone()));
            }
            dropdown(ui, "srv_inst", &items, &mut st.inst, fr);
            if btn("Add").icon("plus").primary().show(ui).clicked() {
                add = true;
            }
        });
    });
    if add {
        let st = &mut app.views.srv;
        let arg = json!({"name": st.name, "address": st.addr, "instance": st.inst});
        st.name.clear();
        st.addr.clear();
        app.sh.call("srv_list", "servers:save", arg);
    }
    ui.add_space(18.0 - ui.spacing().item_spacing.y);
    let list = app.views.srv.list.clone();
    if list.is_empty() {
        // `.empty.small`: margin 36 auto 0, padding 32 28, max-width 520, gap 10
        let w = 444.0_f32.min(ui.available_width());
        ui.add_space(36.0 - ui.spacing().item_spacing.y);
        let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), 267.0), Sense::hover());
        let rect = Rect::from_center_size(pos2(full.center().x, full.center().y), vec2(w, 267.0));
        glass(ui.painter(), rect, 12.0);
        let gem = Rect::from_center_size(pos2(rect.center().x, rect.top() + 33.0 + 36.0), vec2(72.0, 72.0));
        sink(ui.painter(), gem, 12.0, FIELD_BG);
        paint_icon(ui, Rect::from_center_size(gem.center(), vec2(34.0, 34.0)), "server", DIAMOND);
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("No favourite servers").into_owned(), heading(20.0), TEXT);
        ui.painter().galley(pos2(rect.center().x - g.size().x / 2.0, rect.top() + 33.0 + 72.0 + 16.0), g, TEXT);
        let msg = crate::native::i18n::tr("Add a server address above – you will see whether it is online and how many players there are, and “Join” launches the game and connects straight to the server.").into_owned();
        let mut job = egui::text::LayoutJob::single_section(msg, egui::text::TextFormat { font_id: body(14.0), color: MUTED, line_height: Some(21.0), ..Default::default() });
        job.wrap.max_width = 388.0;
        job.halign = egui::Align::Center;
        let g = ui.painter().layout_job(job);
        ui.painter().galley(pos2(rect.center().x, rect.top() + 161.0), g, MUTED);
        return;
    }
    let pl = app.sh.lang_pl();
    let blocked = app.sh.running.is_some() || app.sh.launching.is_some();
    ui.spacing_mut().item_spacing.y = 12.0;
    for srv in &list {
        let id = s(srv, "id").to_string();
        let st = app.views.srv.status.get(&id).cloned().unwrap_or(Value::Null);
        let online = b(&st, "online");
        let loading = b(&st, "loading");
        let has_motd = online && !s(&st, "motd").is_empty();
        let text_h: f32 = 25.5 + 2.0 + 18.75 + if has_motd { 2.0 + 18.75 } else { 0.0 };
        let h = 30.0 + 2.0 * 0.0 + text_h.max(46.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        glass(ui.painter(), rect, 12.0);
        let ib = Rect::from_min_size(pos2(rect.left() + 19.0, rect.center().y - 23.0), vec2(46.0, 46.0));
        ui.painter().rect_filled(ib, 10u8, white(0.05));
        ui.painter().rect_stroke(ib, 10u8, egui::Stroke::new(1.0, if online { rgba(94, 234, 160, 0.4) } else { white(0.1) }), egui::StrokeKind::Inside);
        paint_icon(ui, Rect::from_center_size(ib.center(), vec2(24.0, 24.0)), "server", if online { OK } else { FAINT });
        let inst_name = app.sh.instances.iter().find(|i| s(i, "id") == s(srv, "instance") && !s(srv, "instance").is_empty()).map(|i| s(i, "name").to_string());
        // right cluster
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.left() + 300.0, rect.top()), pos2(rect.right() - 19.0, rect.bottom()))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        bui.spacing_mut().item_spacing.x = 12.0;
        if btn("").icon("trash").ghost().show(&mut bui).clicked() {
            app.views.srv.confirm_rm = Some((id.clone(), s(srv, "name").to_string()));
        }
        if btn("").icon("refresh").ghost().show(&mut bui).clicked() {
            ping(app, &id, s(srv, "address"));
        }
        if cfg!(windows) && btn("").icon("external").ghost().show(&mut bui).on_hover_text(crate::native::i18n::tr("Create desktop shortcut")).clicked() {
            let inst = if s(srv, "instance").is_empty() { app.sh.instances.iter().max_by_key(|i| n(i, "lastPlayed")).map(|i| s(i, "id").to_string()) } else { Some(s(srv, "instance").to_string()) };
            match inst {
                Some(i) => app.sh.call("sf_shortcut", "shortcut:create", json!({"id": i, "join": s(srv, "address"), "name": s(srv, "name")})),
                None => app.sh.toast("First create an instance for me to launch.", "warn"),
            }
        }
        let mut b_ = btn("Join").icon("play").enabled(!blocked);
        if !(st.get("online").is_some() && !online && !loading) {
            b_ = b_.primary();
        }
        if b_.show(&mut bui).clicked() {
            let inst = if s(srv, "instance").is_empty() {
                app.sh.instances.iter().max_by_key(|i| n(i, "lastPlayed")).map(|i| s(i, "id").to_string())
            } else {
                Some(s(srv, "instance").to_string())
            };
            match inst {
                Some(i) => {
                    app.sh.launching = Some(i.clone());
                    app.views.game_ready = false;
                    app.sh.goto = Some(crate::native::View::Game);
                    app.sh.call("play", "instance:play", json!({"id": i, "join": s(srv, "address")}));
                }
                None => app.sh.toast("First create an instance for me to launch.", "warn"),
            }
        }
        bui.add_space(4.0);
        bui.spacing_mut().item_spacing.x = 6.0;
        let right_edge;
        if loading {
            right_edge = chip(&mut bui, "checking…", ChipKind::Plain).rect.left();
        } else if online {
            if !s(&st, "version").is_empty() {
                chip(&mut bui, s(&st, "version"), ChipKind::Plain);
            }
            right_edge = chip(&mut bui, &format!("{}/{} players · {} ms", group(n(&st, "players") as f64, pl), group(n(&st, "max") as f64, pl), n(&st, "pingMs")), ChipKind::Ok).rect.left();
        } else {
            right_edge = chip(&mut bui, "offline", ChipKind::Warn).rect.left();
        }
        // text, clipped before the chips
        let tx = ib.right() + 16.0;
        let clip = Rect::from_min_max(pos2(tx, rect.top()), pos2(right_edge - 16.0, rect.bottom()));
        let pp = ui.painter().with_clip_rect(clip);
        let top = rect.center().y - text_h / 2.0;
        let g = pp.layout_no_wrap(s(srv, "name").to_string(), heading(17.0), TEXT);
        pp.galley(pos2(tx, top + (25.5 - g.size().y) / 2.0), g, TEXT);
        let addr = format!("{}{}", s(srv, "address"), inst_name.map(|n| format!(" · {n}")).unwrap_or_default());
        let g = pp.layout_no_wrap(addr, body(12.5), MUTED);
        pp.galley(pos2(tx, top + 27.5 + (18.75 - g.size().y) / 2.0), g, MUTED);
        if has_motd {
            let g = pp.layout_no_wrap(s(&st, "motd").to_string(), body(12.5), FAINT);
            pp.galley(pos2(tx, top + 48.25 + (18.75 - g.size().y) / 2.0), g, FAINT);
        }
    }
    if let Some((id, name)) = app.views.srv.confirm_rm.clone() {
        let mut act = 0;
        let closed = modal(ui.ctx(), "m_srv_rm", 520.0, |ui| {
            h2(ui, &format!("Remove “{name}”?"), 24.0);
            text_wrap(ui, "The server is only removed from this list. Nothing changes on the server itself.".to_string(), 13.5, MUTED);
            ui.horizontal(|ui| {
                if btn("Remove").icon("trash").danger().show(ui).clicked() {
                    act = 1;
                }
                if btn("Cancel").ghost().show(ui).clicked() {
                    act = 2;
                }
            });
        });
        if act == 1 {
            app.sh.call("srv_list", "servers:remove", json!({"id": id}));
        }
        if act != 0 || closed {
            app.views.srv.confirm_rm = None;
        }
    }
}
