//! Game screen (launch progress, status, game output) and the bottom task dock.
use egui::{pos2, vec2, Color32, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{hsl, GlassApp, View};
use super::common::*;
use super::page_head;

fn elapsed(secs: u64) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
}

pub fn game_lines(app: &GlassApp) -> Vec<String> {
    app.sh.logs.iter().filter_map(|l| l.find("[game]").map(|i| l[i + 6..].trim_start().to_string())).collect()
}

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    let id = app.sh.running.clone().or(app.sh.launching.clone());
    let Some(id) = id else {
        app.sh.goto = Some(View::Library);
        return;
    };
    let Some(inst) = app.sh.instances.iter().find(|i| s(i, "id") == id).cloned() else {
        app.sh.goto = Some(View::Library);
        return;
    };
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    if app.sh.running.is_some() && app.views.game_since.is_none() {
        app.views.game_since = Some(std::time::Instant::now());
    }
    if app.sh.running.is_none() {
        app.views.game_since = None;
    }
    let running = app.sh.running.is_some();
    let ready = app.views.game_ready;
    let task = app.sh.task.clone();
    let stage = if task.is_some() { 0 } else if !running { 1 } else if ready { 3 } else { 2 };
    page_head(ui, "Game", "", |_| {});
    let hue = hue_of(&id);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 130.0), Sense::hover());
    glass(ui.painter(), rect, 16.0);
    glow(&ui.painter().with_clip_rect(rect), pos2(rect.left() + 80.0, rect.top()), 280.0, hsl(hue, 80.0, 55.0, 0.2));
    let lr = Rect::from_min_size(pos2(rect.left() + 24.0, rect.center().y - 40.0), vec2(80.0, 80.0));
    gradient_rrect(ui.painter(), lr, 18.0, 135.0, &[(0.0, hsl(hue, 70.0, 52.0, 1.0)), (1.0, hsl(hue + 40.0, 70.0, 38.0, 1.0))]);
    ui.painter().text(lr.center(), egui::Align2::CENTER_CENTER, s(&inst, "name").chars().next().unwrap_or('?').to_uppercase().to_string(), heading(34.0), Color32::WHITE);
    if !s(&inst, "logo").is_empty() {
        app.sh.image(ui, s(&inst, "logo"), lr, 18.0, false);
    }
    let x = lr.right() + 20.0;
    let (pill, ok) = match stage {
        3 => ("You are in the game", true),
        2 => ("Minecraft is loading…", false),
        1 => ("Starting Java…", false),
        _ => ("Checking and preparing files…", false),
    };
    let col = if ok { OK } else { DIAMOND };
    let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(pill).into_owned(), bold(12.5), col);
    let pr = Rect::from_min_size(pos2(x, rect.top() + 18.0), vec2(g.size().x + 34.0, 26.0));
    ui.painter().rect_filled(pr, 13u8, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 28));
    ui.painter().circle_filled(pos2(pr.left() + 13.0, pr.center().y), 4.0, col);
    ui.painter().galley(pos2(pr.left() + 24.0, pr.center().y - g.size().y / 2.0), g, col);
    let g = ui.painter().layout_no_wrap(s(&inst, "name").to_string(), heading(26.0), TEXT);
    ui.painter().galley(pos2(x, rect.top() + 50.0), g, TEXT);
    let mut cr = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, rect.bottom() - 38.0), vec2(rect.width() - 420.0, 26.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    chip(&mut cr, s(&inst, "mcVersion"), ChipKind::Accent);
    chip(&mut cr, &loader_label(&inst), ChipKind::Plain);
    let acc = s(&app.sh.config["account"], "name");
    chip(&mut cr, if acc.is_empty() { "Player" } else { acc }, ChipKind::Plain);
    // timer + actions
    let t = if running { elapsed(app.views.game_since.map(|i| i.elapsed().as_secs()).unwrap_or(0)) } else { crate::native::i18n::tr("Start").into_owned() };
    let g = ui.painter().layout_no_wrap(t, heading(24.0), TEXT);
    ui.painter().galley(pos2(rect.right() - 24.0 - g.size().x, rect.top() + 18.0), g, TEXT);
    let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(if running { "time since launch" } else { "preparing the game" }).into_owned(), bold(12.0), FAINT);
    ui.painter().galley(pos2(rect.right() - 24.0 - g.size().x, rect.top() + 48.0), g, FAINT);
    let mut ar = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(rect.right() - 420.0, rect.bottom() - 52.0), vec2(396.0, 40.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    if btn("Game folder").icon("folder").show(&mut ar).clicked() {
        app.sh.call("noop", "instance:folder", json!({"id": id}));
    }
    if btn("Full console").icon("console").show(&mut ar).clicked() {
        app.sh.goto = Some(View::Console);
    }
    if running || task.is_some() {
        if btn(if running { "Stop game" } else { "Cancel launch" }).icon("stop").danger().show(&mut ar).clicked() {
            if running {
                app.sh.call("noop", "instance:stop", Value::Null);
            } else {
                app.sh.call("noop", "task:cancel", Value::Null);
            }
        }
    }
    ui.add_space(18.0);
    let w = (ui.available_width() - 18.0) / 2.0;
    let top = ui.cursor().top();
    let left = ui.max_rect().left();
    let h = 380.0;
    // left card
    let lc = Rect::from_min_size(pos2(left, top), vec2(w, h));
    glass(ui.painter(), lc, 14.0);
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(lc.shrink(22.0)).layout(egui::Layout::top_down(egui::Align::Min)));
    lui.spacing_mut().item_spacing.y = 14.0;
    h2(&mut lui, "What is happening", 18.0);
    if let Some(t) = &task {
        text(&mut lui, s(t, "label").to_string(), 13.0, MUTED);
        bar(&mut lui, t["pct"].as_f64().unwrap_or(0.0) as f32, 0.0);
    }
    let defs = [
        ("File check", if stage > 0 { "Java, Minecraft, loader and mods are fine".to_string() } else { task.as_ref().map(|t| s(t, "label").to_string()).filter(|x| !x.is_empty()).unwrap_or("Verifying…".into()) }),
        ("Starting Java", if stage > 1 { "Game process started".into() } else if stage == 1 { "The game window will appear shortly".into() } else { String::new() }),
        ("Loading Minecraft", if stage == 2 { "Loading mods and resources – with large modpacks this can take several minutes".into() } else if stage > 2 { "Resources and mods loaded".into() } else { String::new() }),
        ("Game running", if stage == 3 { "Have fun! The Minecraft window is open".into() } else { "Waiting for the Minecraft window".into() }),
    ];
    for (n_, (t, sub)) in defs.iter().enumerate() {
        let done = n_ < stage || (stage == 3 && n_ == 3);
        let active = n_ == stage && !done;
        let (r, _) = lui.allocate_exact_size(vec2(lui.available_width(), 46.0), Sense::hover());
        let c = if done { OK } else if active { DIAMOND } else { FAINT };
        let dot = pos2(r.left() + 11.0, r.top() + 12.0);
        if done {
            ui_circle(&lui, dot, c, true);
            paint_icon(&lui, Rect::from_center_size(dot, vec2(12.0, 12.0)), "check", Color32::from_rgb(0x07, 0x0a, 0x14));
        } else {
            ui_circle(&lui, dot, c, active);
        }
        let g = lui.painter().layout_no_wrap(crate::native::i18n::tr(t).into_owned(), bold(14.0), if done || active { TEXT } else { MUTED });
        lui.painter().galley(pos2(r.left() + 32.0, r.top() + 2.0), g, TEXT);
        if !sub.is_empty() {
            let gg = lui.painter().layout(crate::native::i18n::tr(sub).into_owned(), bold(12.0), FAINT, r.width() - 36.0);
            lui.painter().galley(pos2(r.left() + 32.0, r.top() + 22.0), gg, FAINT);
        }
    }
    // right card: game output
    let rc = Rect::from_min_size(pos2(left + w + 18.0, top), vec2(w, h));
    glass(ui.painter(), rc, 14.0);
    let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(rc.shrink(22.0)).layout(egui::Layout::top_down(egui::Align::Min)));
    h2(&mut rui, "Game output", 18.0);
    rui.add_space(8.0);
    let lines = game_lines(app);
    let area = Rect::from_min_size(rui.cursor().min, vec2(rui.available_width(), rc.bottom() - 22.0 - rui.cursor().top()));
    sink(rui.painter(), area, 10.0, Color32::from_rgb(0x0a, 0x0c, 0x1a));
    let mut inner = rui.new_child(egui::UiBuilder::new().max_rect(area.shrink(10.0)));
    egui::ScrollArea::vertical().id_salt("game_out").stick_to_bottom(true).auto_shrink([false, false]).show_rows(&mut inner, 17.0, lines.len().max(1), |ui, range| {
        if lines.is_empty() {
            text(ui, "Game output will appear here.", 12.0, FAINT);
        }
        for i in range {
            if let Some(l) = lines.get(i) {
                let c = if l.contains("ERROR") || l.contains("Exception") { Color32::from_rgb(0xff, 0x9f, 0xb0) } else if l.contains("WARN") { EMBER } else { MUTED };
                ui.label(egui::RichText::new(l).font(egui::FontId::new(11.5, egui::FontFamily::Monospace)).color(c));
            }
        }
    });
    ui.allocate_rect(Rect::from_min_size(pos2(left, top), vec2(ui.available_width(), h + 20.0)), Sense::hover());
    if b(&app.sh.config, "githubConnected") {
        text_wrap(ui, "When you finish playing, open “Saves” and upload your worlds to the cloud so you can continue on another computer.", 13.0, MUTED);
    }
}

fn ui_circle(ui: &Ui, c: egui::Pos2, col: Color32, filled: bool) {
    if filled {
        ui.painter().circle_filled(c, 9.0, col);
    } else {
        ui.painter().circle_stroke(c, 8.0, egui::Stroke::new(2.0, col));
    }
}

/// Bottom dock: running task (with cancel) or a "game running" strip when away from the game screen.
pub fn dock(app: &mut GlassApp, ctx: &egui::Context) {
    let in_game = app.view == View::Game;
    let task = app.sh.task.clone();
    let mode_task = task.is_some() && !(in_game && app.sh.launching.is_some());
    let mode_game = !mode_task && app.sh.running.is_some() && !in_game;
    if !mode_task && !mode_game {
        return;
    }
    let screen = ctx.content_rect();
    let left = screen.left() + 106.0;
    let w = screen.right() - 26.0 - left;
    let h = if mode_task { 74.0 } else { 56.0 };
    let pos = pos2(left, screen.bottom() - 18.0 - h);
    let queue = app.sh.queue.len();
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
    egui::Area::new(egui::Id::new("dock")).order(egui::Order::Middle).fixed_pos(pos).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        ui.painter().rect_filled(rect.translate(vec2(0.0, 0.0)), 14u8, Color32::from_rgba_unmultiplied(0x12, 0x15, 0x2b, 245));
        glass(ui.painter(), rect, 14.0);
        let inner = rect.shrink2(vec2(20.0, 12.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
        if let Some(t) = task.as_ref().filter(|_| mode_task) {
            c.horizontal(|ui| {
                text_bold(ui, s(t, "title").to_string(), 14.0, TEXT);
                if queue > 0 {
                    text(ui, format!("  · {queue} queued"), 12.5, FAINT);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if b(t, "cancellable") && btn("Cancel").small().show(ui).clicked() {
                        app.sh.call("noop", "task:cancel", Value::Null);
                    }
                    text(ui, format!("{}%", (t["pct"].as_f64().unwrap_or(0.0) * 100.0).round()), 13.0, MUTED);
                    let sp = t["speed"].as_f64().unwrap_or(0.0);
                    if sp > 0.0 {
                        text(ui, format!("↓ {:.1} MB/s  ", sp / 1_048_576.0), 12.5, DIAMOND);
                    }
                });
            });
            let l = s(t, "label");
            if !l.is_empty() {
                text(&mut c, l.to_string(), 12.5, MUTED);
            }
            bar(&mut c, t["pct"].as_f64().unwrap_or(0.0) as f32, 0.0);
        } else {
            let name = app.sh.instances.iter().find(|i| Some(s(i, "id")) == app.sh.running.as_deref()).map(|i| s(i, "name").to_string()).unwrap_or_default();
            c.horizontal(|ui| {
                text_bold(ui, format!("● Game running: {name}"), 14.0, TEXT);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if btn("Stop game").icon("stop").danger().small().show(ui).clicked() {
                        app.sh.call("noop", "instance:stop", Value::Null);
                    }
                    if btn("Show").icon("gamepad").small().show(ui).clicked() {
                        app.sh.goto = Some(View::Game);
                    }
                });
            });
        }
    });
}
