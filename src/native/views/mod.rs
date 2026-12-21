//! One module per screen. `show` dispatches on the current view.
use std::collections::HashSet;

use egui::{pos2, vec2, Rect, Ui};
use serde_json::Value;

use super::theme::*;
use super::widgets::*;
use super::{GlassApp, View};

mod common;
mod library;
mod placeholder;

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
}

impl ViewState {
    pub fn on_event(&mut self, _name: &str, _payload: Value) {}
    pub fn on_enter(&mut self, _v: &View) {}
}

pub fn show(app: &mut GlassApp, ui: &mut Ui, main: Rect) {
    let _ = main;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        match app.view.clone() {
            View::Library => library::show(app, ui),
            other => placeholder::show(app, ui, &other),
        }
        ui.add_space(130.0);
    });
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
