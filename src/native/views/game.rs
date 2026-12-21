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

const PHASES: [(&str, &[(&str, f64)]); 6] = [
    ("Preparing:", &[("Java", 0.075), ("Loader", 0.28), ("Minecraft files", 0.75), ("Mods", 0.94), ("Signing in", 1.0)]),
    ("Verifying files", &[("Java", 0.08), ("Loader", 0.3), ("Minecraft files", 0.8), ("Mods", 1.0)]),
    ("Installing:", &[("Downloading the pack", 0.075), ("Java and Minecraft", 0.6), ("Mods", 0.95), ("Configuration", 1.0)]),
    ("Uploading saves", &[("Scanning", 0.1), ("Uploading files", 0.8), ("Commit", 1.0)]),
    ("Downloading save", &[("Connecting", 0.05), ("Downloading files", 0.9), ("Saving", 1.0)]),
    ("Checking saves", &[("Connecting to GitHub", 0.1), ("Comparing worlds", 1.0)]),
];

fn paint_clipped(ui: &Ui, pos: egui::Pos2, max_w: f32, s: &str, font: egui::FontId, col: Color32) -> egui::Vec2 {
    let mut job = egui::text::LayoutJob::single_section(super::super::i18n::tr(s).into_owned(), egui::TextFormat::simple(font, col));
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = ui.painter().layout_job(job);
    let sz = g.size();
    ui.painter().galley(pos, g, col);
    sz
}

/// Bottom dock (`#taskbar`): running task with steps / elapsed time, or a "game running" strip.
pub fn dock(app: &mut GlassApp, ctx: &egui::Context) {
    let in_game = app.view == View::Game;
    let task = app.sh.task.clone();
    let mode_task = task.is_some() && !(in_game && app.sh.launching.is_some());
    let mode_game = !mode_task && app.sh.running.is_some() && !in_game;
    if !mode_task && !mode_game {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("dock_h"), 0.0f32));
        return;
    }
    let screen = ctx.content_rect();
    let compact_id = egui::Id::new("dock_compact");
    let compact: bool = ctx.data(|d| d.get_temp(compact_id)).unwrap_or(std::env::var_os("GLASS_DOCK_EXPANDED").is_none());
    let queue: Vec<Value> = app.sh.queue.iter().cloned().collect();
    ctx.request_repaint_after(std::time::Duration::from_millis(250));

    // task data
    let title = task.as_ref().map(|t| s(t, "title").to_string()).unwrap_or_default();
    let pct = task.as_ref().map(|t| t["pct"].as_f64().unwrap_or(0.0)).unwrap_or(0.0).clamp(0.0, 1.0);
    let steps: &[(&str, f64)] = PHASES.iter().find(|(k, _)| title.starts_with(k)).map(|(_, v)| *v).unwrap_or(&[]);
    let idx = if steps.is_empty() { 0 } else { steps.iter().position(|x| pct < x.1).unwrap_or(steps.len() - 1) };
    let t0_id = egui::Id::new("dock_t0");
    let t0: std::time::Instant = {
        let cur: Option<(String, std::time::Instant)> = ctx.data(|d| d.get_temp(t0_id));
        match cur {
            Some((k, i)) if k == title => i,
            _ => {
                let n = std::time::Instant::now();
                ctx.data_mut(|d| d.insert_temp(t0_id, (title.clone(), n)));
                n
            }
        }
    };

    let w = 720.0f32.min(screen.width() - 130.0);
    let (padx, pady) = if mode_game || compact { (16.0, 12.0) } else { (16.0, 16.0) };
    let _ = padx;
    let ph = if mode_task { 19.5 } else { 0.0 };
    let mut h = if mode_game {
        1.0 + 12.0 + 35.5 + 12.0 + 1.0
    } else if compact {
        151.0
    } else {
        // 17 + head 18 + 12 + phase 19.5 + 12 + steps 4 + 6 + names 17.3 + 12 + row 35.5 + 8 + meta 18 + 17
        let base = if steps.is_empty() { 17.0 + 18.0 + 12.0 + ph + 12.0 + 35.5 + 8.0 + 18.0 + 17.0 } else { 196.3 };
        base + if queue.is_empty() { 0.0 } else { 15.0 + 12.0 + 17.0 + queue.len() as f32 * 26.0 + (queue.len() as f32 - 1.0) * 6.0 }
    };
    let _ = pady;
    h = h.round();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("dock_h"), h + 12.0));
    let pos = pos2(screen.left() + 104.0, screen.bottom() - 18.0 - h);
    let mut cancel = false;
    let mut toggle = false;
    let mut goto_game = false;
    let mut stop_game = false;
    let mut unqueue: Option<String> = None;
    egui::Area::new(egui::Id::new("dock")).order(egui::Order::Middle).fixed_pos(pos).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        ui.painter().rect_filled(rect, 14u8, Color32::from_rgba_unmultiplied(0x14, 0x17, 0x2e, 238));
        glass(ui.painter(), rect, 14.0);
        let ix = rect.left() + if mode_game || compact { 17.0 } else { 21.0 };
        let iw = w - if mode_game || compact { 34.0 } else { 42.0 };
        let ix = if mode_task && !compact { rect.left() + 21.0 } else { ix };
        let top = rect.top() + if mode_game || compact { 13.0 } else { 17.0 };
        if mode_game {
            let name = app.sh.instances.iter().find(|i| Some(s(i, "id")) == app.sh.running.as_deref()).map(|i| s(i, "name").to_string()).unwrap_or_else(|| s_opt(&app.sh.running));
            let row = Rect::from_min_size(pos2(ix, top), vec2(iw, 35.5));
            // buttons, right-aligned: Show, Stop game (the DOM order is Show then Stop)
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
            c.spacing_mut().item_spacing.x = 14.0;
            if btn("Stop game").icon("stop").danger().small().show(&mut c).clicked() {
                stop_game = true;
            }
            if btn("Show").icon("gamepad").small().show(&mut c).clicked() {
                goto_game = true;
            }
            let cy = row.center().y;
            ui.painter().add(egui::epaint::Shadow { offset: [0, 0], blur: 12, spread: 0, color: DIAMOND }.as_shape(Rect::from_center_size(pos2(ix + 5.0, cy), vec2(10.0, 10.0)), 5u8));
            ui.painter().circle_filled(pos2(ix + 5.0, cy), 5.0, DIAMOND);
            let avail = c.min_rect().left() - 14.0 - (ix + 20.0);
            let sz = paint_clipped(ui, pos2(ix + 20.0, cy - 9.5), avail, &format!("Game running: {name}"), heading(15.0), TEXT);
            let _ = sz;
            return;
        }
        // ---- task card
        let mut y = top;
        // head
        let head_w = iw - if true { 34.0 } else { 0.0 };
        paint_clipped(ui, pos2(ix, y), head_w, &title, heading(15.0), TEXT);
        // toggle (28x28, top/right 10)
        let tg = Rect::from_min_size(pos2(rect.right() - 10.0 - 28.0, rect.top() + 10.0), vec2(28.0, 28.0));
        let tr = ui.interact(tg, ui.id().with("dock_tg"), Sense::click());
        ui.painter().rect_filled(tg, 8u8, white(if tr.hovered() { 0.10 } else { 0.05 }));
        let ang = if compact { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
        let _ = ang;
        paint_icon(ui, Rect::from_center_size(tg.center(), vec2(16.0, 16.0)), if compact { "chevron-down" } else { "chevron-up" }, if tr.hovered() { Color32::WHITE } else { MUTED });
        if tr.clicked() {
            toggle = true;
        }
        if tr.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        y += 18.0 + 12.0;
        let label = task.as_ref().map(|t| s(t, "label").to_string()).unwrap_or_default();
        // phase line
        if compact {
            if steps.is_empty() {
                let l = if label.is_empty() { "Working…".to_string() } else { label.clone() };
                paint_clipped(ui, pos2(ix, y + 1.0), iw, &l, heading(13.0), TEXT);
            } else {
                let g = ui.painter().layout_no_wrap(super::super::i18n::tr(steps[idx].0).into_owned(), heading(13.0), TEXT);
                let gw = g.size().x;
                ui.painter().galley(pos2(ix, y + 2.0), g, TEXT);
                paint_clipped(ui, pos2(ix + gw + 10.0, y + 1.0), iw - gw - 10.0, &label, body(13.0), MUTED);
            }
        } else {
            let l = if steps.is_empty() { if label.is_empty() { "Working…".to_string() } else { label.clone() } } else { label.clone() };
            if steps.is_empty() {
                paint_clipped(ui, pos2(ix, y + 1.0), iw, &l, heading(13.0), TEXT);
            } else {
                paint_clipped(ui, pos2(ix, y + 1.0), iw, &l, body(13.0), MUTED);
            }
        }
        y += 19.5 + 12.0;
        if !compact && !steps.is_empty() {
            let n = steps.len() as f32;
            let sw = (iw - 6.0 * (n - 1.0)) / n;
            for (k, (name, _)) in steps.iter().enumerate() {
                let x = ix + k as f32 * (sw + 6.0);
                let sr = Rect::from_min_size(pos2(x, y), vec2(sw, 4.0));
                let col = if k < idx { Color32::from_rgb(0x2b, 0xbf, 0xae) } else if k == idx { rgba(77, 227, 208, 0.35) } else { white(0.10) };
                ui.painter().rect_filled(sr, 4u8, col);
                if k == idx {
                    let ph = (ui.input(|i| i.time) as f32 / 1.3).fract();
                    let c = ui.painter().with_clip_rect(sr);
                    let x0 = sr.left() + (ph * 2.0 - 1.0) * sw;
                    c.rect_filled(Rect::from_min_size(pos2(x0 + sw * 0.25, sr.top()), vec2(sw * 0.5, 4.0)), 2u8, white(0.35));
                }
                let ncol = if k < idx { Color32::from_rgb(0xa0, 0xa7, 0xcc) } else if k == idx { DIAMOND } else { FAINT };
                paint_clipped(ui, pos2(x, y + 10.0 - 0.0), sw, name, bold(11.5), ncol);
            }
            y += 4.0 + 6.0 + 17.3 + 12.0 - 0.0;
        }
        // bar row
        let row = Rect::from_min_size(pos2(ix, y), vec2(iw, 35.5));
        let cancellable = task.as_ref().map(|t| b(t, "cancellable")).unwrap_or(false);
        let btn_w = if cancellable { 69.9 } else { 0.0 };
        let gap = if cancellable { 14.0 } else { 0.0 };
        let bar_w = iw - btn_w - gap - 44.0 - 14.0;
        let br = Rect::from_min_size(pos2(ix, row.center().y - 6.0), vec2(bar_w, 12.0));
        {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(br));
            bar(&mut c, pct as f32, bar_w);
        }
        let pg = ui.painter().layout_no_wrap(format!("{}%", (pct * 100.0).round() as i64), heading(16.0), DIAMOND);
        ui.painter().galley(pos2(ix + bar_w + 14.0 + 44.0 - pg.size().x, row.center().y - pg.size().y / 2.0), pg, DIAMOND);
        if cancellable {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
            if btn("Cancel").small().show(&mut c).clicked() {
                cancel = true;
            }
        }
        y += 35.5 + if compact { 10.0 } else { 8.0 };
        // meta
        if !steps.is_empty() {
            paint_clipped(ui, pos2(ix, y + 1.0), iw / 2.0, &format!("Step {} of {}", idx + 1, steps.len()), bold(12.0), FAINT);
        }
        let t = task.as_ref().unwrap();
        let sp = t["speed"].as_f64().unwrap_or(0.0);
        let secs = t0.elapsed().as_secs();
        let mut meta = format!("Time: {}:{:02}", secs / 60, secs % 60);
        if sp > 0.0 {
            meta += &format!(" · ↓ {}", fmt_speed(sp));
        }
        let dl = t["downloaded"].as_f64().unwrap_or(0.0);
        if dl > 1048576.0 {
            meta += &format!(" · downloaded {}", super::settings::fmt_bytes(dl));
        }
        let mg = ui.painter().layout_no_wrap(meta, bold(12.0), if sp > 0.0 { DIAMOND } else { FAINT });
        let mc = if sp > 0.0 { DIAMOND } else { FAINT };
        ui.painter().galley(pos2(ix + iw - mg.size().x, y + 1.0), mg, mc);
        y += 18.0;
        // queue
        if !compact && !queue.is_empty() {
            y += 12.0 + 4.0;
            ui.painter().line_segment([pos2(ix, y), pos2(ix + iw, y)], egui::Stroke::new(1.0, white(0.10)));
            y += 1.0 + 10.0;
            let q = ui.painter().layout_no_wrap(format!("QUEUED ({})", queue.len()), bold(12.0), TEXT);
            ui.painter().galley(pos2(ix, y), q, TEXT);
            y += 17.0 + 6.0;
            for x in &queue {
                let rr = Rect::from_min_size(pos2(ix, y), vec2(iw, 26.0));
                paint_clipped(ui, pos2(ix, rr.center().y - 9.0), iw - 34.0, s(x, "title"), body(12.5), MUTED);
                let xr = Rect::from_min_size(pos2(rr.right() - 26.0, rr.top()), vec2(26.0, 26.0));
                let r = ui.interact(xr, ui.id().with(("q", s(x, "id"))), Sense::click());
                if r.hovered() {
                    ui.painter().rect_filled(xr, 8u8, white(0.08));
                }
                paint_icon(ui, Rect::from_center_size(xr.center(), vec2(14.0, 14.0)), "x", if r.hovered() { Color32::WHITE } else { MUTED });
                if r.clicked() {
                    unqueue = Some(s(x, "id").to_string());
                }
                y += 32.0;
            }
        }
    });
    if toggle {
        ctx.data_mut(|d| d.insert_temp(compact_id, !compact));
    }
    if cancel {
        app.sh.call("noop", "task:cancel", Value::Null);
    }
    if goto_game {
        app.sh.goto = Some(View::Game);
    }
    if stop_game {
        app.sh.call("noop", "instance:stop", Value::Null);
    }
    if let Some(id) = unqueue {
        app.sh.call("noop", "queue:cancel", json!({"id": id}));
    }
}

fn s_opt(o: &Option<String>) -> String {
    o.clone().unwrap_or_default()
}

fn fmt_speed(bps: f64) -> String {
    if bps >= 1048576.0 {
        format!("{:.1} MB/s", bps / 1048576.0)
    } else {
        format!("{} KB/s", ((bps / 1024.0).round() as i64).max(1))
    }
}
