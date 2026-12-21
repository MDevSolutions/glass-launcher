use egui::Ui;

use super::super::{theme::*, widgets::*, GlassApp, View};
use super::page_head;

pub fn show(_app: &mut GlassApp, ui: &mut Ui, v: &View) {
    let title = match v {
        View::Discover => "Discover",
        View::Saves => "Saves",
        View::Servers => "Servers",
        View::Console => "Console",
        View::Settings => "Settings",
        View::Game => "Game",
        View::Instance(_) => "Instance",
        View::Library => "Library",
    };
    page_head(ui, title, "", |_| {});
    text(ui, "This screen is being ported to the native interface.", 14.0, MUTED);
}
