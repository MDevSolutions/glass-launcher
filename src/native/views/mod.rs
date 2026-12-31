//! One module per screen. `show` dispatches on the current view.
use std::collections::HashSet;

use egui::{pos2, vec2, Rect, Ui};
use serde_json::Value;

use super::theme::*;
use super::{GlassApp, View};

mod common;
mod console;
mod discover;
mod extra_modals;
mod instance;
mod friends;
mod game;
mod hosted;
mod library;
mod modals;
mod pack_updates;
mod placeholder;
mod saves;
pub mod safety;
mod servers;
pub mod settings;
mod version;
mod welcome;
mod worlds;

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
    pub modal_env_done: bool,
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
    pub repos: settings::Repos,
    pub storage: Option<Value>,
    pub loc: Option<String>,
    pub loc_asked: bool,
    pub mv: Option<(String, bool)>,
    pub diag_busy: bool,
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
    pub safe: safety::Safety,
    pub wl: worlds::WorldsState,
    pub ver: version::VersionState,
    pub wel: welcome::Welcome,
    pub fr: friends::Friends,
    pub host: hosted::HostedState,
    /// Argument of the last `instance:play` (repeated after a cloud conflict is settled).
    pub last_play: Value,
}

impl ViewState {
    pub fn on_event(&mut self, name: &str, payload: Value) {
        if name.starts_with("hosted") {
            self.host.on_event(name, &payload);
        }
    }
    pub fn on_enter(&mut self, _v: &View) {}
    /// A game started or ended: the world list is read again.
    pub fn world_changed(&mut self) {
        self.wl.stale();
    }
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
    safety::show(app, ui.ctx());
    version::show(app, ui.ctx());
    welcome::show(app, ui.ctx());
    friends::show(app, ui.ctx());
    hosted::show(app, ui.ctx());
    game::dock(app, ui.ctx());
}

/// Preview of a pack from a `glass://pack/…` link.
pub fn open_pack_link(app: &mut GlassApp, user: &str, slug: &str) {
    friends::open_preview(app, &crate::share::link(user, slug));
}

/// Starts a game (`arg` as for `instance:play`) and opens the game screen. Every "Play" button goes through here, so a
/// cloud conflict knows what to start once the player has decided.
pub fn play(app: &mut GlassApp, arg: Value) {
    app.sh.launching = arg["id"].as_str().map(String::from);
    app.views.game_ready = false;
    app.views.last_play = arg.clone();
    app.sh.goto = Some(View::Game);
    app.sh.call("play", "instance:play", arg);
}

pub fn page_head(ui: &mut Ui, title: &str, sub: &str, right: impl FnOnce(&mut Ui)) {
    // Same box model as the web UI: margin 10 / h1 34px * 1.1 / p 14px * 1.5 (max-width 56ch, 6px gap) / margin 24.
    let sp = ui.spacing().item_spacing.y;
    ui.add_space(10.0);
    let title_h = 34.0 * 1.1;
    let sub_galley = (!sub.is_empty()).then(|| {
        let mut job = egui::text::LayoutJob::single_section(
            super::i18n::tr(sub).into_owned(),
            egui::text::TextFormat { font_id: body(14.0), color: MUTED, line_height: Some(21.0), ..Default::default() },
        );
        job.wrap.max_width = 490.8;
        ui.painter().layout_job(job)
    });
    let sub_h = sub_galley.as_ref().map(|g| 6.0 + g.size().y).unwrap_or(0.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), title_h + sub_h), egui::Sense::hover());
    let g = ui.painter().layout_no_wrap(super::i18n::tr(title).into_owned(), heading(34.0), TEXT);
    ui.painter().galley(pos2(rect.left(), rect.top() + (title_h - g.size().y) / 2.0), g, TEXT);
    if let Some(g) = sub_galley {
        ui.painter().galley(pos2(rect.left(), rect.top() + title_h + 6.0), g, MUTED);
    }
    let mut r = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::BOTTOM)));
    r.spacing_mut().item_spacing.x = 10.0;
    right(&mut r);
    ui.add_space(24.0 - sp);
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
            "diag" => {
                app.views.diag_busy = false;
                if ok {
                    let f = v["data"]["failed"].as_u64().unwrap_or(0);
                    if f > 0 {
                        app.sh.toast(format!("Test finished: failed attempts: {f}. Details in the Console."), "warn");
                    } else {
                        app.sh.toast("All connections work.", "ok");
                    }
                } else {
                    app.sh.toast(err, "error");
                }
            }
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
            k if k.starts_with("repo_") => settings::repo_on_reply(app, k, &v),
            k if k.starts_with("loc_") => settings::loc_on_reply(app, k, &v),
            k if k.starts_with("pu_") => pack_updates::on_reply(app, k, &v),
            k if k.starts_with("xm_") => extra_modals::on_reply(app, k, &v),
            "play" => {
                if v["data"]["conflicts"].is_array() {
                    version::conflict(app, &v["data"]["conflicts"]);
                } else if !ok {
                    // the game did not start: without this every "Play" button would stay blocked
                    app.sh.launching = None;
                    if !err.is_empty() {
                        app.sh.toast(err, "error");
                    }
                }
            }
            k if k.starts_with("sf_") => safety::on_reply(app, k, &v),
            k if k.starts_with("wl_") => worlds::on_reply(app, k, &v),
            k if k.starts_with("vc_") => version::on_reply(app, k, &v),
            k if k.starts_with("wel_") => welcome::on_reply(app, k, &v),
            k if k.starts_with("fr_") => friends::on_reply(app, k, &v),
            k if k.starts_with("hs_") => hosted::on_reply(app, k, &v),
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

pub fn pack_event(app: &mut GlassApp, name: &str, p: &Value) {
    pack_updates::on_event(app, name, p);
}

pub fn open_pack_update(app: &mut GlassApp, id: &str) {
    app.sh.goto = Some(View::Instance(id.into()));
    pack_updates::open_pack(app, id);
}

pub fn extra_on_event(app: &mut GlassApp, name: &str, p: Value) {
    extra_modals::on_event(app, name, p);
}
pub use settings::path_box;
