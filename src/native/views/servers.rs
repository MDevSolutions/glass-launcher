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

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    if !app.views.srv.started {
        app.views.srv.started = true;
        app.sh.call("srv_list", "servers:list", Value::Null);
    }
    page_head(ui, "Servers", "Favourite servers with a status preview and one-click join.", |_| {});
    let insts: Vec<(String, String)> = app.sh.instances.iter().map(|i| (s(i, "id").to_string(), format!("{} · {}", s(i, "name"), s(i, "mcVersion")))).collect();
    let mut add = false;
    panel(ui, 22.0, |ui| {
        ui.horizontal(|ui| {
            let w = ui.available_width();
            let st = &mut app.views.srv;
            field(ui, &mut st.name, "Name (optional)", w * 0.2);
            let r = field(ui, &mut st.addr, "Address, e.g. mc.example.com", w * 0.34);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                add = true;
            }
            let mut items: Vec<(&str, String)> = vec![("", "Last played instance".to_string())];
            for (id, l) in &insts {
                items.push((id.as_str(), l.clone()));
            }
            dropdown(ui, "srv_inst", &items, &mut st.inst, w * 0.27);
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
    let list = app.views.srv.list.clone();
    if list.is_empty() {
        panel(ui, 30.0, |ui| {
            ui.vertical_centered(|ui| {
                h2(ui, "No favourite servers", 18.0);
                text(ui, "Add a server address above – you will see whether it is online and how many players are on it.", 13.5, MUTED);
            });
        });
        return;
    }
    let blocked = app.sh.running.is_some() || app.sh.launching.is_some();
    for srv in &list {
        let id = s(srv, "id").to_string();
        let st = app.views.srv.status.get(&id).cloned().unwrap_or(Value::Null);
        let online = b(&st, "online");
        let loading = b(&st, "loading");
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 78.0), Sense::hover());
        glass(ui.painter(), rect, 14.0);
        let ib = Rect::from_min_size(pos2(rect.left() + 16.0, rect.center().y - 22.0), vec2(44.0, 44.0));
        ui.painter().rect_filled(ib, 12u8, if online { rgba(0x4d, 0xe3, 0xd0, 0.14) } else { white(0.05) });
        paint_icon(ui, Rect::from_center_size(ib.center(), vec2(22.0, 22.0)), "server", if online { DIAMOND } else { FAINT });
        let inst_name = app.sh.instances.iter().find(|i| s(i, "id") == s(srv, "instance")).map(|i| s(i, "name").to_string());
        let g = ui.painter().layout_no_wrap(s(srv, "name").to_string(), bold(15.0), TEXT);
        ui.painter().galley(pos2(ib.right() + 14.0, rect.top() + 13.0), g, TEXT);
        let addr = format!("{}{}", s(srv, "address"), inst_name.map(|n| format!(" · {n}")).unwrap_or_default());
        let g = ui.painter().layout_no_wrap(addr, egui::FontId::new(12.5, egui::FontFamily::Monospace), MUTED);
        ui.painter().galley(pos2(ib.right() + 14.0, rect.top() + 36.0), g, MUTED);
        if online && !s(&st, "motd").is_empty() {
            let m: String = s(&st, "motd").chars().take(70).collect();
            let g = ui.painter().layout_no_wrap(m, bold(12.0), FAINT);
            ui.painter().galley(pos2(ib.right() + 14.0, rect.top() + 55.0), g, FAINT);
        }
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.left() + 300.0, rect.top()), pos2(rect.right() - 14.0, rect.bottom()))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        bui.spacing_mut().item_spacing.x = 8.0;
        if btn("").icon("trash").ghost().small().show(&mut bui).clicked() {
            app.sh.call("srv_list", "servers:remove", json!({"id": id}));
        }
        if btn("").icon("refresh").ghost().small().show(&mut bui).clicked() {
            ping(app, &id, s(srv, "address"));
        }
        let mut b_ = btn("Join").icon("play").small().enabled(!blocked);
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
        if loading {
            chip(&mut bui, "checking…", ChipKind::Plain);
        } else if online {
            if !s(&st, "version").is_empty() {
                chip(&mut bui, s(&st, "version"), ChipKind::Plain);
            }
            chip(&mut bui, &format!("{}/{} players · {} ms", n(&st, "players"), n(&st, "max"), n(&st, "pingMs")), ChipKind::Diamond);
        } else {
            chip(&mut bui, "offline", ChipKind::Plain);
        }
        ui.add_space(6.0);
    }
}
