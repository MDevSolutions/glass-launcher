//! One module per screen. `show` dispatches on the current view.
use std::collections::HashSet;

use egui::{pos2, vec2, Rect, Ui};
use serde_json::Value;

use super::theme::*;
use super::widgets::*;
use super::{GlassApp, View};

mod common;
mod console;
mod discover;
mod extra_modals;
mod instance;
mod game;
mod library;
mod modals;
mod pack_updates;
mod placeholder;
mod saves;
mod servers;
pub mod settings;

pub use common::*;

#[derive(Default)]
pub struct ViewState {
    pub game_ready: bool,
    pub settings_tab: String,
    pub lib_q: String,
    pub lib_sort: String,
    pub lib_collapsed: HashSet<String>,
    pub open_create: bool,
    pub open_import: bool,
    pub confirm_delete: Option<String>,
    pub pending_menu: Option<(usize, String)>,
    pub log_level: String,
    pub log_q: String,
    pub log_wrap: bool,
    pub cfg_pending: serde_json::Map<String, Value>,
    pub cfg_last: Option<std::time::Instant>,
    pub new_nick: String,
    pub acct_err: String,
    pub cf_key: String,
    pub cf_key_loaded: bool,
    pub cf_show: bool,
    pub storage: Option<Value>,
    pub upd_msg: String,
    pub sv: saves::SavesState,
    pub srv: servers::ServersState,
    pub disc: discover::DiscState,
    pub modals: modals::ModalState,
    pub inst: instance::InstState,
    pub extra: extra_modals::Extra,
    pub pu: pack_updates::PuState,
    pub ms: Option<saves::GhFlow>,
    pub game_since: Option<std::time::Instant>,
}

impl ViewState {
    pub fn on_event(&mut self, _name: &str, _payload: Value) {}
    pub fn on_enter(&mut self, _v: &View) {}
}

pub fn show(app: &mut GlassApp, ui: &mut Ui, main: Rect) {
    let _ = main;
    settings::flush_cfg(app, false);
    dispatch_replies(app);
    saves::tick(app, ui.ctx());
    settings::ms_tick(app, ui.ctx());
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        match app.view.clone() {
            View::Library => library::show(app, ui),
            View::Console => console::show(app, ui),
            View::Settings => settings::show(app, ui),
            View::Saves => saves::show(app, ui),
            View::Servers => servers::show(app, ui),
            View::Discover => discover::show(app, ui),
            View::Instance(id) => instance::show(app, ui, &id),
            View::Game => game::show(app, ui),
            other => placeholder::show(app, ui, &other),
        }
        ui.add_space(130.0);
    });
    modals::show(app, ui.ctx());
    extra_modals::show(app, ui.ctx());
    pack_updates::show(app, ui.ctx());
    game::dock(app, ui.ctx());
}

pub fn page_head(ui: &mut Ui, title: &str, sub: &str, right: impl FnOnce(&mut Ui)) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            h1(ui, title);
            if !sub.is_empty() {
                ui.add_space(-2.0);
                text(ui, sub, 14.0, MUTED);
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::BOTTOM), right);
    });
    ui.add_space(24.0);
}

#[allow(dead_code)]
fn _unused(_: egui::Pos2, _: egui::Vec2) {
    let _ = (pos2(0.0, 0.0), vec2(0.0, 0.0));
}

/// Routes replies of one-off backend calls to the view that asked for them.
fn dispatch_replies(app: &mut GlassApp) {
    while let Some((key, v)) = app.sh.replies.pop_front() {
        let ok = v["ok"].as_bool() == Some(true);
        let err = v["error"].as_str().unwrap_or("").to_string();
        match key.as_str() {
            "acct" => {
                if ok {
                    if v["data"].get("account").is_some() {
                        app.sh.config = v["data"].clone();
                    }
                } else {
                    app.views.acct_err = err;
                }
            }
            "storage" => app.views.storage = ok.then(|| v["data"].clone()),
            "upd" => {
                if ok && v["data"]["available"].as_bool() == Some(true) {
                    extra_modals::open_update(app, v["data"].clone());
                }
                app.views.upd_msg = if !ok {
                    err
                } else if v["data"]["available"].as_bool() == Some(true) {
                    format!("Version {} is available.", v["data"]["latest"].as_str().unwrap_or("?"))
                } else {
                    format!("You have the latest version ({}).", v["data"]["current"].as_str().unwrap_or("?"))
                };
            }
            k if k.starts_with("ms_") => settings::ms_on_reply(app, k, &v),
            k if k.starts_with("pu_") => pack_updates::on_reply(app, k, &v),
            k if k.starts_with("xm_") => extra_modals::on_reply(app, k, &v),
            k if k.starts_with("ins_") => instance::on_reply(app, k, &v),
            k if k.starts_with("mod_") => modals::on_reply(app, k, &v),
            k if k.starts_with("disc_") => discover::on_reply(app, k, &v),
            k if k.starts_with("srv_") => servers::on_reply(app, k, &v),
            k if k.starts_with("sv_") || k.starts_with("gh_") => saves::on_reply(app, k, &v),
            _ => {
                if !ok && key != "noop" && !err.is_empty() {
                    app.sh.toast(err, "error");
                }
            }
        }
    }
}

pub fn extra_on_event(app: &mut GlassApp, name: &str, p: Value) {
    extra_modals::on_event(app, name, p);
}
pub use settings::path_box;
