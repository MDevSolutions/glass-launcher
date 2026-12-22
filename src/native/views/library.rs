//! Library: instance tiles, search, sorting, groups, empty state.
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{hsl, GlassApp, View};
use super::common::*;
use super::page_head;

const SORTS: [(&str, &str); 4] = [("recent", "Recently played"), ("name", "Name A–Z"), ("playtime", "Play time"), ("created", "Date created")];

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    if app.views.lib_sort.is_empty() {
        app.views.lib_sort = "recent".into();
    }
    let n = app.sh.instances.len() as i64;
    let sub = if n > 0 { format!("{} ready to play.", plural(n, "instance", "instances")) } else { "Your Minecraft instances in one place.".to_string() };
    let mut go_discover = false;
    let mut go_new = false;
    let mut go_import = false;
    page_head(ui, "Library", &sub, |ui| {
        if n > 0 {
            if btn("New instance").icon("plus").primary().show(ui).clicked() {
                go_new = true;
            }
            if btn("Find a modpack").icon("compass").show(ui).clicked() {
                go_discover = true;
            }
            if btn("Import").icon("download").show(ui).clicked() {
                go_import = true;
            }
        }
    });
    if n == 0 {
        empty_state(app, ui, &mut go_discover, &mut go_new, &mut go_import);
    } else {
        toolbar(app, ui);
        grid(app, ui);
    }
    if go_discover {
        app.sh.goto = Some(View::Discover);
    }
    if go_new {
        app.views.open_create = true;
    }
    if go_import {
        app.views.open_import = true;
    }
}


fn empty_state(app: &mut GlassApp, ui: &mut Ui, discover: &mut bool, create: &mut bool, import: &mut bool) {
    let _ = app;
    let w = 560.0f32.min(ui.available_width());
    let top = ui.cursor().top() + 60.0;
    let x = ui.max_rect().center().x - w / 2.0;
    let rect = Rect::from_min_size(pos2(x, top), vec2(w, 446.0));
    glass(ui.painter(), rect, 12.0);
    let c = rect.center_top();
    let gem = Rect::from_center_size(pos2(c.x, rect.top() + 44.0 + 48.0), vec2(96.0, 96.0));
    plate(ui.painter(), gem, 15.0, false);
    paint_icon(ui, Rect::from_center_size(gem.center(), vec2(46.0, 46.0)), "gem", DIAMOND);
    ui.painter().text(pos2(c.x, gem.bottom() + 36.0), egui::Align2::CENTER_CENTER, crate::native::i18n::tr("Let’s get playing"), heading(26.0), TEXT);
    let desc = "Pick a ready-made modpack from CurseForge or Modrinth, or build your own instance from scratch. The launcher downloads Minecraft, Java and everything else for you.";
    let mut job = egui::text::LayoutJob::simple(crate::native::i18n::tr(desc).into_owned(), body(14.0), MUTED, 420.0);
    job.halign = egui::Align::Center;
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(c.x, gem.bottom() + 62.0), g, MUTED);
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(rect.left() + 20.0, rect.bottom() - 146.0), vec2(w - 40.0, 118.0))).layout(egui::Layout::top_down(egui::Align::Center)));
    ui2.spacing_mut().item_spacing = vec2(12.0, 12.0);
    ui2.horizontal(|ui| {
        let bw = measure(ui, btn("Find a modpack").icon("compass").big());
        ui.add_space((w - 40.0 - bw) / 2.0);
        if btn("Find a modpack").icon("compass").primary().big().show(ui).clicked() {
            *discover = true;
        }
    });
    ui2.horizontal(|ui| {
        let both = measure(ui, btn("Create your own instance").icon("plus").big()) + ui.spacing().item_spacing.x + measure(ui, btn("Import").icon("download").big());
        ui.add_space((w - 40.0 - both) / 2.0);
        if btn("Create your own instance").icon("plus").big().show(ui).clicked() {
            *create = true;
        }
        if btn("Import").icon("download").big().show(ui).clicked() {
            *import = true;
        }
    });
    ui.allocate_rect(rect, Sense::hover());
}

fn toolbar(app: &mut GlassApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        field_ex(ui, &mut app.views.lib_q, "Search instances…", 420.0, false, Some("search"));
        let items: Vec<(&str, String)> = SORTS.iter().map(|(v, l)| (*v, l.to_string())).collect();
        dropdown(ui, "lib-sort", &items, &mut app.views.lib_sort, 210.0);
    });
    ui.add_space(20.0 - ui.spacing().item_spacing.y);
}

fn sorted(app: &GlassApp) -> Vec<Value> {
    let q = app.views.lib_q.trim().to_lowercase();
    let mut list: Vec<Value> = app.sh.instances.iter().filter(|i| q.is_empty() || format!("{} {} {} {}", s(i, "name"), s(i, "mcVersion"), loader_label(i), s(i, "group")).to_lowercase().contains(&q)).cloned().collect();
    match app.views.lib_sort.as_str() {
        "name" => list.sort_by(|a, b| s(a, "name").to_lowercase().cmp(&s(b, "name").to_lowercase())),
        "playtime" => list.sort_by(|a, b| n(b, "playSeconds").cmp(&n(a, "playSeconds"))),
        "created" => list.sort_by(|a, b| n(b, "created").cmp(&n(a, "created"))),
        _ => list.sort_by(|a, b| n(b, "lastPlayed").cmp(&n(a, "lastPlayed"))),
    }
    list
}

fn grid(app: &mut GlassApp, ui: &mut Ui) {
    let list = sorted(app);
    if list.is_empty() {
        let q = app.views.lib_q.clone();
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            h2(ui, "Nothing matches", 20.0);
            text(ui, format!("No instance matches “{q}”."), 14.0, MUTED);
            ui.add_space(8.0);
            if btn("Clear search").show(ui).clicked() {
                app.views.lib_q.clear();
            }
        });
        return;
    }
    let mut groups: Vec<String> = app.sh.instances.iter().filter_map(|i| i.get("group").and_then(|g| g.as_str()).filter(|g| !g.is_empty()).map(String::from)).collect();
    groups.sort_by_key(|g| g.to_lowercase());
    groups.dedup();
    let searching = !app.views.lib_q.trim().is_empty();
    if groups.is_empty() {
        tiles(app, ui, &list, !searching);
        return;
    }
    let mut sections: Vec<String> = groups;
    sections.push(String::new());
    for g in sections {
        let items: Vec<Value> = list.iter().filter(|i| s(i, "group") == g).cloned().collect();
        if items.is_empty() {
            continue;
        }
        let key = if g.is_empty() { "\u{0}".to_string() } else { g.clone() };
        let closed = app.views.lib_collapsed.contains(&key);
        // group title
        let label = if g.is_empty() { crate::native::i18n::tr("No group").into_owned() } else { g.clone() };
        let gl = ui.painter().layout_no_wrap(label, heading(15.0), TEXT);
        let sp = ui.spacing().item_spacing.y;
        let (r0, resp) = ui.allocate_exact_size(vec2(gl.size().x + 8.0 + 16.0 + 9.0 + 9.0 + 36.0 + 8.0, 30.0), Sense::click());
        let r = r0.translate(vec2(-8.0, 0.0));
        if resp.hovered() {
            ui.painter().rect_filled(r, 9u8, white(0.06));
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let ir = Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), vec2(16.0, 16.0));
        if closed {
            paint_icon(ui, ir, "chevron", MUTED);
        } else {
            // chevron rotated 90°: draw as a small down arrow
            let c = ir.center();
            let st = Stroke::new(1.8, MUTED);
            ui.painter().line_segment([pos2(c.x - 4.0, c.y - 2.0), pos2(c.x, c.y + 2.5)], st);
            ui.painter().line_segment([pos2(c.x, c.y + 2.5), pos2(c.x + 4.0, c.y - 2.0)], st);
        }
        let tx = r.left() + 33.0;
        ui.painter().galley(pos2(tx, r.center().y - gl.size().y / 2.0), gl.clone(), TEXT);
        let cnt = items.len().to_string();
        let cg = ui.painter().layout_no_wrap(cnt, bold(11.0), MUTED);
        let pill = Rect::from_min_size(pos2(tx + gl.size().x + 9.0, r.center().y - 8.5), vec2(cg.size().x + 16.0, 17.0));
        ui.painter().rect_filled(pill, 9u8, white(0.08));
        ui.painter().galley(pos2(pill.left() + 8.0, pill.center().y - cg.size().y / 2.0), cg, MUTED);
        if resp.clicked() {
            if closed {
                app.views.lib_collapsed.remove(&key);
            } else {
                app.views.lib_collapsed.insert(key.clone());
            }
        }
        ui.add_space(12.0 - sp);
        if !closed {
            tiles(app, ui, &items, false);
        }
        ui.add_space(26.0 - sp);
    }
    if !searching {
        new_tile_row(app, ui);
    }
}

const TILE_MIN: f32 = 290.0;
const GAP: f32 = 18.0;

fn columns(w: f32) -> (usize, f32) {
    let cols = (((w + GAP) / (TILE_MIN + GAP)).floor() as usize).max(1);
    let tw = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
    (cols, tw)
}

fn tiles(app: &mut GlassApp, ui: &mut Ui, list: &[Value], with_new: bool) {
    let w = ui.available_width();
    let (cols, tw) = columns(w);
    let mut i = 0;
    let total = list.len() + usize::from(with_new);
    while i < total {
        let row_end = (i + cols).min(total);
        let mut row_h: f32 = 0.0;
        let y = ui.cursor().top();
        // measure the row first so every tile in it has the same height
        for k in i..row_end {
            if k < list.len() {
                row_h = row_h.max(tile_height(ui, &list[k], tw));
            } else {
                row_h = row_h.max(94.0);
            }
        }
        for (col, k) in (i..row_end).enumerate() {
            let rect = Rect::from_min_size(pos2(ui.max_rect().left() + col as f32 * (tw + GAP), y), vec2(tw, row_h));
            if k < list.len() {
                tile(app, ui, rect, &list[k]);
            } else {
                new_tile(app, ui, rect);
            }
        }
        ui.allocate_rect(Rect::from_min_size(pos2(ui.max_rect().left(), y), vec2(w, row_h)), Sense::hover());
        i = row_end;
        if i < total {
            ui.add_space(GAP);
        }
    }
}

fn new_tile_row(app: &mut GlassApp, ui: &mut Ui) {
    let (_, tw) = columns(ui.available_width());
    let y = ui.cursor().top();
    let rect = Rect::from_min_size(pos2(ui.max_rect().left(), y), vec2(tw, 94.0));
    new_tile(app, ui, rect);
    ui.allocate_rect(rect, Sense::hover());
}

fn new_tile(app: &mut GlassApp, ui: &mut Ui, rect: Rect) {
    let resp = ui.interact(rect, ui.id().with("new-tile"), Sense::click());
    let hov = resp.hovered();
    let border = if hov { rgba(77, 227, 208, 0.55) } else { white(0.14) };
    if hov {
        ui.painter().rect_filled(rect, 12u8, rgba(77, 227, 208, 0.05));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    dashed_rrect(ui, rect, 12.0, border);
    let plus = Rect::from_min_size(pos2(rect.left() + 18.0, rect.center().y - 29.0), vec2(58.0, 58.0));
    plate(ui.painter(), plus, 12.0, hov);
    paint_icon(ui, Rect::from_center_size(plus.center(), vec2(28.0, 28.0)), "plus", DIAMOND);
    ui.painter().text(pos2(plus.right() + 14.0, rect.center().y - 9.0), egui::Align2::LEFT_CENTER, crate::native::i18n::tr("New instance"), heading(17.0), if hov { Color32::from_rgb(0xc9, 0xf7, 0xf0) } else { TEXT });
    ui.painter().text(pos2(plus.right() + 14.0, rect.center().y + 12.0), egui::Align2::LEFT_CENTER, crate::native::i18n::tr("Choose a version and loader"), body(13.0), MUTED);
    if resp.clicked() {
        app.views.open_create = true;
    }
}

fn dashed_rrect(ui: &Ui, rect: Rect, r: f32, color: Color32) {
    let pts = rounded_outline(rect, r, 8);
    let mut closed = pts.clone();
    closed.push(pts[0]);
    ui.painter().extend(egui::Shape::dashed_line(&closed, Stroke::new(2.0, color), 7.0, 5.0));
}

// ------------------------------------------------------------------ tile
struct Stat {
    icon: Option<&'static str>,
    text: String,
    color: Color32,
}

fn stats_of(app_running: &Option<String>, inst: &Value) -> Vec<Stat> {
    let running = app_running.as_deref() == Some(s(inst, "id"));
    let mut v = vec![Stat { icon: None, text: origin_label(s(inst, "origin")).to_string(), color: MUTED }];
    if n(inst, "modCount") > 0 {
        v.push(Stat { icon: Some("cube"), text: plural(n(inst, "modCount"), "mod", "mods"), color: MUTED });
    }
    if n(inst, "warnings") > 0 {
        v.push(Stat { icon: Some("alert"), text: plural(n(inst, "warnings"), "problem", "problems"), color: EMBER });
    }
    if b(inst, "packUpdate") {
        v.push(Stat { icon: Some("arrow-up"), text: "Update".into(), color: DIAMOND });
    }
    v.push(Stat { icon: Some("clock"), text: if running { "Game running".into() } else { rel_time(n(inst, "lastPlayed")) }, color: MUTED });
    v
}

/// Flow layout of the stat row: returns positions relative to the row origin and the total height.
fn stats_layout(ui: &Ui, stats: &[Stat], max_w: f32) -> (Vec<(f32, f32, f32)>, f32) {
    let mut out = vec![];
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let row_h = 20.0;
    for st in stats {
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&st.text).into_owned(), bold(12.5), st.color);
        let w = g.size().x + if st.icon.is_some() { 20.0 } else { 0.0 };
        if x > 0.0 && x + w > max_w {
            x = 0.0;
            y += row_h + 6.0;
        }
        out.push((x, y, w));
        x += w + 14.0;
    }
    (out, y + row_h)
}

fn tile_height(ui: &Ui, inst: &Value, tw: f32) -> f32 {
    let stats = stats_of(&None, inst);
    let (_, h) = stats_layout(ui, &stats, tw - 38.0);
    19.0 + 58.0 + 16.0 + h + 16.0 + 43.0 + 19.0
}

fn tile(app: &mut GlassApp, ui: &mut Ui, rect: Rect, inst: &Value) {
    let id = s(inst, "id").to_string();
    let running = app.sh.running.as_deref() == Some(id.as_str());
    let hue = accent_of(inst);
    let resp = ui.interact(rect, ui.id().with(("tile", &id)), Sense::click());
    let hov = resp.hovered() || ui.rect_contains_pointer(rect);
    let r = if hov { rect.translate(vec2(0.0, -3.0)) } else { rect };
    let p = ui.painter();
    glass(p, r, 12.0);
    // coloured wash from the top-left corner
    gradient_rrect(p, r, 12.0, 135.0, &[(0.0, hsl(hue, 70.0, 55.0, 0.24)), (0.55, hsl(hue, 70.0, 55.0, 0.04)), (1.0, Color32::TRANSPARENT)]);
    if running {
        p.rect_stroke(r, 12u8, Stroke::new(1.0, rgba(77, 227, 208, 0.55)), StrokeKind::Inside);
    } else if hov {
        p.rect_stroke(r, 12u8, Stroke::new(1.0, rgba(154, 123, 255, 0.55)), StrokeKind::Inside);
    }
    // logo
    let logo = Rect::from_min_size(pos2(r.left() + 19.0, r.top() + 19.0), vec2(58.0, 58.0));
    paint_logo(app, ui, logo, inst, hue);
    // name
    let more = Rect::from_min_size(pos2(r.right() - 19.0 - 40.0, r.top() + 19.0 - 6.0), vec2(40.0, 40.0));
    let name_w = r.width() - 38.0 - 58.0 - 14.0 - 14.0 - if hov { 32.0 } else { 0.0 };
    let nm = ui.painter().layout_no_wrap(s(inst, "name").to_string(), heading(18.0), TEXT);
    let clip = Rect::from_min_size(pos2(logo.right() + 14.0, r.top() + 19.0), vec2(name_w, 58.0));
    let pp = ui.painter().with_clip_rect(clip);
    pp.galley(pos2(clip.left(), r.top() + 38.2 - nm.size().y / 2.0), nm, TEXT);
    let sub = format!("{} · {}", loader_label(inst), s(inst, "mcVersion"));
    let sg = ui.painter().layout_no_wrap(sub, bold(13.0), MUTED);
    pp.galley(pos2(clip.left(), r.top() + 59.2 - sg.size().y / 2.0), sg, MUTED);
    // more button (visible on hover)
    let menu_id = ui.id().with(("menu", &id));
    if hov {
        let mr = ui.interact(more, ui.id().with(("more", &id)), Sense::click());
        if mr.hovered() {
            ui.painter().rect_filled(more, 7u8, white(0.07));
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        paint_icon(ui, Rect::from_center_size(more.center(), vec2(18.0, 18.0)), "more", if mr.hovered() { Color32::WHITE } else { MUTED });
        if mr.clicked() {
            menu_open(ui.ctx(), menu_id, true);
        }
    }
    let items: Vec<(&str, String, bool)> = vec![
        ("sliders", "Instance settings".into(), false),
        ("gem", "Appearance and group…".into(), false),
        ("copy", "Duplicate…".into(), false),
        ("folder", "Open game folder".into(), false),
        ("wrench", "Verify and repair files".into(), false),
        ("history", "Snapshots and rollback".into(), false),
        ("arrow-up", "Export instance…".into(), false),
        ("trash", "Delete instance".into(), true),
    ];
    if let Some(i) = popup_menu(ui.ctx(), menu_id, more, &items) {
        match i {
            0 => app.sh.goto = Some(View::Instance(id.clone())),
            3 => app.sh.call("noop", "instance:folder", json!({"id": id})),
            4 => app.sh.call("repair", "instance:repair", json!({"id": id})),
            7 => app.views.confirm_delete = Some(id.clone()),
            _ => app.views.pending_menu = Some((i, id.clone())),
        }
    }
    // stats
    let stats = stats_of(&app.sh.running, inst);
    let sy = r.top() + 19.0 + 58.0 + 16.0;
    let (pos, sh) = stats_layout(ui, &stats, r.width() - 38.0);
    for (st, (x, y, _w)) in stats.iter().zip(pos) {
        let mut x0 = r.left() + 19.0 + x;
        let cy = sy + y + 10.0;
        if let Some(ic) = st.icon {
            paint_icon(ui, Rect::from_center_size(pos2(x0 + 7.0, cy), vec2(14.0, 14.0)), ic, if st.color == MUTED { FAINT } else { st.color });
            x0 += 20.0;
        }
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&st.text).into_owned(), bold(12.5), st.color);
        ui.painter().galley(pos2(x0, cy - g.size().y / 2.0), g, st.color);
    }
    // play / stop
    let _ = sh;
    let py = r.bottom() - 19.0 - 43.0;
    let pr = Rect::from_min_size(pos2(r.left() + 19.0, py), vec2(r.width() - 38.0, 43.0));
    let busy = app.sh.task.is_some() || app.sh.running.is_some();
    let mut ch = ui.new_child(egui::UiBuilder::new().max_rect(pr).layout(egui::Layout::top_down(egui::Align::Center)));
    if running {
        if btn("Stop game").icon("stop").danger().min_width(pr.width()).show(&mut ch).clicked() {
            app.sh.call("noop", "instance:stop", Value::Null);
        }
    } else if btn("Play").icon("play").primary().enabled(!busy).min_width(pr.width()).show(&mut ch).clicked() {
        app.sh.launching = Some(id.clone());
        app.views.game_ready = false;
        app.sh.goto = Some(View::Game);
        app.sh.call("play", "instance:play", json!({"id": id}));
    }
    if resp.clicked() && !ch.rect_contains_pointer(pr) && !ui.rect_contains_pointer(more) {
        app.sh.goto = Some(View::Instance(id));
    }
}

pub fn paint_logo(app: &mut GlassApp, ui: &mut Ui, rect: Rect, inst: &Value, hue: f32) {
    paint_logo_ex(app, ui, rect, inst, hue, 12.0, 3.0, 9.0, 36.0, 24.0);
}

/// `.logo`: sunken box (`outer_r`), `pad` inset, inner radius `inner_r`; emoji / letter sizes in px.
pub fn paint_logo_ex(app: &mut GlassApp, ui: &mut Ui, rect: Rect, inst: &Value, hue: f32, outer_r: f32, pad: f32, inner_r: f32, emoji_px: f32, letter_px: f32) {
    sink(ui.painter(), rect, outer_r, Color32::from_rgb(0x12, 0x15, 0x2b));
    let inner = rect.shrink(pad);
    let url = s(inst, "logo");
    if app.sh.image(ui, url, inner, inner_r, false) {
        return;
    }
    let (c1, c2) = if inst.get("accent").map(|a| !a.is_null()).unwrap_or(false) { (hsl(hue, 62.0, 46.0, 1.0), hsl((hue + 48.0) % 360.0, 58.0, 36.0, 1.0)) } else { (Color32::from_rgb(0x5a, 0x43, 0xd6), Color32::from_rgb(0x1f, 0xa8, 0x9a)) };
    gradient_rrect(ui.painter(), inner, inner_r, 135.0, &[(0.0, c1), (1.0, c2)]);
    let emoji = s(inst, "emoji");
    if !emoji.is_empty() && paint_emoji(ui, inner.center(), emoji_px, emoji) {
        return;
    }
    let letter = if !emoji.is_empty() { emoji.to_string() } else { s(inst, "name").trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or("?".into()) };
    ui.painter().text(inner.center(), egui::Align2::CENTER_CENTER, letter, heading(letter_px), Color32::WHITE);
}
