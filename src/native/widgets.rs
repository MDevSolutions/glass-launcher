//! Neumorphic / glass controls drawn with egui's painter, matching `ui/styles.css`.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use egui::{pos2, vec2, Align2, Color32, Image, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::icons_data::icon_markup;
use super::theme::*;

/// Height of the custom title bar.
pub const TITLE_H: f32 = 46.0;

// ------------------------------------------------------------------ icons
fn svg_bytes(name: &str) -> Option<(String, Arc<[u8]>)> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<[u8]>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut c = cache.lock().unwrap();
    if let Some(b) = c.get(name) {
        return Some((format!("bytes://glass-icon-{name}.svg"), b.clone()));
    }
    let markup = icon_markup(name)?;
    let markup = markup.replace("currentColor", "#ffffff");
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{markup}</svg>"##);
    let b: Arc<[u8]> = Arc::from(svg.into_bytes().into_boxed_slice());
    c.insert(name.to_string(), b.clone());
    Some((format!("bytes://glass-icon-{name}.svg"), b))
}

/// Paints icon `name` centred in `rect`, tinted with `color`.
pub fn paint_icon(ui: &Ui, rect: Rect, name: &str, color: Color32) {
    if let Some((uri, bytes)) = svg_bytes(name) {
        Image::from_bytes(uri, egui::load::Bytes::Shared(bytes)).tint(color).paint_at(ui, rect);
    }
}

pub fn icon(ui: &mut Ui, name: &str, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui, rect, name, color);
    resp
}

// ------------------------------------------------------------------ text helpers
fn tr_s(s: impl Into<String>) -> String {
    let s: String = s.into();
    super::i18n::tr(&s).into_owned()
}

pub fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(body(size)).color(color).line_height(Some(size * 1.5))).selectable(false))
}
pub fn text_bold(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(bold(size)).color(color).line_height(Some(size * 1.5))).selectable(false))
}
pub fn text_wrap(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    // the browser measures text ~0.4% narrower than egui: allow a few px of slack so lines break at the same words
    let mut job = egui::text::LayoutJob::single_section(tr_s(s), egui::TextFormat { font_id: body(size), color, line_height: Some(size * 1.5), ..Default::default() });
    job.wrap.max_width = ui.available_width() + 4.0;
    let g = ui.painter().layout_job(job);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().min(g.size().x.max(0.0)), g.size().y), Sense::hover());
    ui.painter().galley(rect.min, g, color);
    resp
}
pub fn h1(ui: &mut Ui, s: impl Into<String>) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(heading(34.0)).color(TEXT).line_height(Some(34.0 * 1.1))).selectable(false))
}
pub fn h2(ui: &mut Ui, s: impl Into<String>, size: f32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(heading(size)).color(TEXT).line_height(Some(size * 1.5))).selectable(false))
}

// ------------------------------------------------------------------ buttons
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Primary,
    Danger,
    Ghost,
    Warn,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Normal,
    Big,
    Small,
}

pub struct Btn<'a> {
    pub label: &'a str,
    pub icon: Option<&'a str>,
    pub kind: Kind,
    pub size: Size,
    pub enabled: bool,
    pub min_width: f32,
}

pub fn btn<'a>(label: &'a str) -> Btn<'a> {
    Btn { label, icon: None, kind: Kind::Normal, size: Size::Normal, enabled: true, min_width: 0.0 }
}
impl<'a> Btn<'a> {
    pub fn icon(mut self, i: &'a str) -> Self {
        self.icon = Some(i);
        self
    }
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }
    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }
    pub fn warn(mut self) -> Self {
        self.kind = Kind::Warn;
        self
    }
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }
    pub fn big(mut self) -> Self {
        self.size = Size::Big;
        self
    }
    pub fn small(mut self) -> Self {
        self.size = Size::Small;
        self
    }
    pub fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = w;
        self
    }
    pub fn show(self, ui: &mut Ui) -> Response {
        let (pad_x, pad_y, font_size, radius, icon_size) = match self.size {
            Size::Normal => (18.0, 11.0, 14.0, 8.0, 18.0),
            Size::Big => (26.0, 15.0, 15.5, 9.0, 18.0),
            Size::Small => (13.0, 8.0, 13.0, 7.0, 16.0),
        };
        let galley = ui.painter().layout_no_wrap(super::i18n::tr(self.label).into_owned(), bold(font_size), TEXT);
        let gap = 8.0;
        let has_text = !self.label.is_empty();
        let mut w = galley.size().x + 2.0 * pad_x;
        if self.icon.is_some() {
            w += icon_size + if has_text { gap } else { 0.0 };
        }
        if !has_text {
            w = icon_size + 2.0 * pad_y; // icon-only: square-ish
        }
        let h = (font_size * 1.5).max(icon_size) + 2.0 * pad_y;
        let size = vec2(w.max(self.min_width), h);
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, resp) = ui.allocate_exact_size(size, sense);
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let pressed = resp.is_pointer_button_down_on() && self.enabled;
        let hover = resp.hovered() && self.enabled;
        let p = ui.painter();
        let rect_p = if pressed { rect.translate(vec2(0.0, 1.0)) } else { rect };
        let r = radius;
        let bright = if hover { 1.12 } else { 1.0 };
        let b = |c: Color32| -> Color32 { Color32::from_rgb(((c.r() as f32 * bright).min(255.0)) as u8, ((c.g() as f32 * bright).min(255.0)) as u8, ((c.b() as f32 * bright).min(255.0)) as u8) };
        let mut fg = if hover { Color32::WHITE } else { TEXT };
        match self.kind {
            Kind::Ghost => {
                if hover {
                    p.rect_filled(rect_p, r as u8, white(0.07));
                }
                fg = if hover { Color32::WHITE } else { MUTED };
            }
            Kind::Primary => {
                fg = Color32::WHITE;
                if pressed {
                    sink(p, rect_p, r, Color32::from_rgb(0x4f, 0x34, 0xe6));
                } else {
                    if self.enabled {
                        p.add(egui::epaint::Shadow { offset: [0, 5], blur: 18, spread: 0, color: rgba(96, 66, 255, if hover { 0.48 } else { 0.32 }) }.as_shape(rect_p, r as u8));
                    }
                    let (c1, c2) = if self.enabled { (Color32::from_rgb(0x82, 0x68, 0xff), Color32::from_rgb(0x57, 0x3b, 0xea)) } else { (rgba(130, 104, 255, 0.30), rgba(87, 59, 234, 0.30)) };
                    gradient_rrect(p, rect_p, r, 160.0, &[(0.0, if hover { b(c1) } else { c1 }), (1.0, if hover { b(c2) } else { c2 })]);
                    rim(p, rect_p, r, 1.1);
                }
            }
            Kind::Warn => {
                fg = Color32::from_rgb(0x2a, 0x14, 0x00);
                raise(p, rect_p, r, true);
                gradient_rrect(p, rect_p, r, 160.0, &[(0.0, b(Color32::from_rgb(0xff, 0xb2, 0x7a))), (1.0, b(Color32::from_rgb(0xff, 0x8a, 0x4c)))]);
                rim(p, rect_p, r, 1.1);
            }
            Kind::Normal | Kind::Danger => {
                if self.kind == Kind::Danger {
                    fg = Color32::from_rgb(0xff, 0xd3, 0xdb);
                }
                if pressed {
                    sink(p, rect_p, r, FIELD_BG);
                } else if self.kind == Kind::Danger {
                    let k = if hover { 1.4 } else { 1.0 };
                    gradient_rrect(p, rect_p, r, 160.0, &[(0.0, rgba(255, 92, 122, 0.26 * k)), (1.0, rgba(255, 92, 122, 0.14 * k))]);
                    rim(p, rect_p, r, 0.85);
                } else {
                    plate(p, rect_p, r, hover);
                }
            }
        }
        if !self.enabled {
            fg = fg.gamma_multiply(0.5);
        }
        // content
        let content_w = galley.size().x + if self.icon.is_some() { icon_size + if has_text { gap } else { 0.0 } } else { 0.0 };
        let mut x = rect_p.center().x - content_w / 2.0;
        let cy = rect_p.center().y;
        if let Some(ic) = self.icon {
            let ir = Rect::from_center_size(pos2(x + icon_size / 2.0, cy), Vec2::splat(icon_size));
            paint_icon(ui, ir, ic, fg);
            x += icon_size + if has_text { gap } else { 0.0 };
        }
        if has_text {
            let g = ui.painter().layout_no_wrap(super::i18n::tr(self.label).into_owned(), bold(font_size), fg);
            ui.painter().galley(pos2(x, cy - g.size().y / 2.0), g, fg);
        }
        if self.enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }
}

// ------------------------------------------------------------------ fields
/// Text input with the sunken field look. Returns the egui response of the inner editor.
pub fn field(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    field_ex(ui, value, hint, width, false, None)
}
pub fn field_ex(ui: &mut Ui, value: &mut String, hint: &str, width: f32, password: bool, icon_name: Option<&str>) -> Response {
    field_full(ui, value, hint, width, password, icon_name, 45.0, 16.0, 14.5)
}
/// `.acct-add .field`: padding 9px 12px, 13.5px text.
pub fn field_compact(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    field_full(ui, value, hint, width, false, None, 40.0, 12.0, 13.5)
}
#[allow(clippy::too_many_arguments)]
pub fn field_full(ui: &mut Ui, value: &mut String, hint: &str, width: f32, password: bool, icon_name: Option<&str>, h: f32, pad_x: f32, fs: f32) -> Response {
    let width = if width <= 0.0 { ui.available_width() } else { width };
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let left_pad = if icon_name.is_some() { 44.0 } else { pad_x };
    let inner = Rect::from_min_max(pos2(rect.left() + left_pad, rect.top() + 2.0), pos2(rect.right() - 12.0, rect.bottom() - 2.0));
    let id = ui.next_auto_id();
    let focused = ui.memory(|m| m.has_focus(id));
    sink(ui.painter(), rect, 8.0, FIELD_BG);
    if focused {
        ui.painter().rect_stroke(rect.expand(1.0), 9u8, Stroke::new(2.0, rgba(154, 123, 255, 0.6)), StrokeKind::Outside);
    }
    if let Some(ic) = icon_name {
        paint_icon(ui, Rect::from_center_size(pos2(rect.left() + 25.0, rect.center().y), Vec2::splat(19.0)), ic, FAINT);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let te = egui::TextEdit::singleline(value)
        .id(id)
        .hint_text(egui::RichText::new(super::i18n::tr(hint).into_owned()).color(FAINT).font(body(fs)))
        .font(bold(fs))
        .text_color(TEXT)
        .frame(egui::Frame::NONE)
        .password(password)
        .desired_width(inner.width())
        .vertical_align(egui::Align::Center);
    child.add_sized(inner.size(), te)
}

// ------------------------------------------------------------------ switch / checkbox / chips / bars
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(56.0, 32.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.18);
    let p = ui.painter();
    sink(p, rect, 16.0, FIELD_BG);
    let x = rect.left() + 16.0 + 24.0 * t;
    let c = rect.center().y;
    let knob = |col1: Color32, col2: Color32| {
        let kr = Rect::from_center_size(pos2(x, c), Vec2::splat(24.0));
        p.add(egui::epaint::Shadow { offset: [3, 3], blur: 7, spread: 0, color: rgba(0, 0, 0, 0.5) }.as_shape(kr, 12u8));
        gradient_rrect(p, kr, 12.0, 145.0, &[(0.0, col1), (1.0, col2)]);
    };
    knob(lerp_color(Color32::from_rgb(0x2a, 0x2f, 0x57), Color32::from_rgb(0x7f, 0xf0, 0xe0), t), lerp_color(Color32::from_rgb(0x1b, 0x1f, 0x3d), Color32::from_rgb(0x2b, 0xbf, 0xae), t));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn checkbox(ui: &mut Ui, on: &mut bool) -> Response {
    // `input[type=checkbox]`: 18px, radius 6, #0f1226 + sink, teal gradient when checked
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    paint_checkbox(ui, rect, *on, resp.hovered());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn paint_checkbox(ui: &Ui, rect: Rect, on: bool, hovered: bool) {
    if on {
        gradient_rrect(ui.painter(), rect, 6.0, 145.0, &[(0.0, Color32::from_rgb(0x7f, 0xf0, 0xe0)), (1.0, Color32::from_rgb(0x2b, 0xbf, 0xae))]);
        let c = rect.center() + vec2(0.0, -0.5);
        let st = Stroke::new(2.0, Color32::from_rgb(0x06, 0x23, 0x1e));
        ui.painter().line_segment([c + vec2(-3.6, 0.2), c + vec2(-1.0, 2.8)], st);
        ui.painter().line_segment([c + vec2(-1.0, 2.8), c + vec2(3.8, -2.6)], st);
    } else {
        let p = ui.painter();
        sink(p, rect, 6.0, Color32::from_rgb(0x0f, 0x12, 0x26));
        let bd = if hovered { rgba(77, 227, 208, 0.55) } else { white(0.18) };
        p.rect_stroke(rect, 6u8, Stroke::new(1.0, bd), StrokeKind::Inside);
    }
}

/// `label.chk`: checkbox + wrapped label (13.5px/600, 10px gap); the whole row toggles.
pub fn check_row(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let w = ui.available_width();
    let mut job = egui::text::LayoutJob::single_section(super::i18n::tr(label).into_owned(), egui::TextFormat { font_id: bold(13.5), color: TEXT, line_height: Some(20.25), ..Default::default() });
    job.wrap.max_width = w - 28.0 - 3.0;
    let g = ui.painter().layout_job(job);
    let h = g.size().y.max(24.0);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    paint_checkbox(ui, Rect::from_min_size(pos2(rect.left() + 4.0, rect.center().y - 9.0), vec2(18.0, 18.0)), *on, resp.hovered());
    let gy = rect.top() + (h - g.size().y) / 2.0;
    ui.painter().galley(pos2(rect.left() + 32.0, gy), g, TEXT);
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChipKind {
    Plain,
    Accent,
    Diamond,
    Warn,
    Ok,
}
pub fn chip(ui: &mut Ui, label: &str, kind: ChipKind) -> Response {
    chip_h(ui, label, kind, 26.0)
}

/// Width a chip with this label takes.
pub fn chip_width(ui: &Ui, label: &str) -> f32 {
    ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), bold(12.0), TEXT).size().x + 22.0
}

pub fn chip_h(ui: &mut Ui, label: &str, kind: ChipKind, h: f32) -> Response {
    let (fg, bg, bd) = match kind {
        ChipKind::Plain => (MUTED, white(0.06), white(0.09)),
        ChipKind::Accent => (Color32::from_rgb(0xd6, 0xca, 0xff), rgba(154, 123, 255, 0.16), rgba(154, 123, 255, 0.30)),
        ChipKind::Diamond => (Color32::from_rgb(0xa8, 0xf5, 0xea), rgba(77, 227, 208, 0.12), rgba(77, 227, 208, 0.28)),
        ChipKind::Warn => (Color32::from_rgb(0xff, 0xd0, 0xad), rgba(255, 161, 97, 0.14), rgba(255, 161, 97, 0.32)),
        ChipKind::Ok => (Color32::from_rgb(0xae, 0xf5, 0xcd), rgba(94, 234, 160, 0.13), rgba(94, 234, 160, 0.30)),
    };
    let g = ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), bold(12.0), fg);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 22.0, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, (h / 2.0) as u8, bg);
    p.rect_stroke(rect, (h / 2.0) as u8, Stroke::new(1.0, bd), StrokeKind::Inside);
    p.galley(pos2(rect.left() + 11.0, rect.center().y - g.size().y / 2.0), g, fg);
    resp
}

/// Progress bar (`.bar`): sunken track with a gradient fill.
pub fn bar(ui: &mut Ui, frac: f32, width: f32) {
    let width = if width <= 0.0 { ui.available_width() } else { width };
    let (rect, _) = ui.allocate_exact_size(vec2(width, 12.0), Sense::hover());
    let p = ui.painter();
    sink(p, rect, 6.0, Color32::from_rgb(0x0d, 0x10, 0x22));
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let fill = Rect::from_min_size(rect.min, vec2((rect.width() * f).max(12.0), rect.height()));
        p.add(egui::epaint::Shadow { offset: [0, 0], blur: 16, spread: 0, color: rgba(77, 227, 208, 0.35) }.as_shape(fill, 6u8));
        gradient_rrect(p, fill, 6.0, 90.0, &[(0.0, AMETHYST_DEEP), (0.5, AMETHYST), (1.0, DIAMOND)]);
    }
}

/// Slider (`input[type=range]`). Returns true when the value changed.
pub fn slider(ui: &mut Ui, value: &mut f64, min: f64, max: f64, step: f64, width: f32) -> bool {
    slider_ex(ui, value, min, max, step, width, false)
}

/// `rainbow` = the hue picker (`input[type=range].hue`).
pub fn slider_ex(ui: &mut Ui, value: &mut f64, min: f64, max: f64, step: f64, width: f32, rainbow: bool) -> bool {
    let width = if width <= 0.0 { ui.available_width() } else { width };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 16.0), Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - rect.left() - 13.0) / (rect.width() - 26.0)).clamp(0.0, 1.0) as f64;
            let v = min + (max - min) * t;
            let v = (v / step).round() * step;
            let v = v.clamp(min, max);
            if (v - *value).abs() > f64::EPSILON {
                *value = v;
                changed = true;
            }
        }
    }
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0) as f32;
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 12.0));
    let p = ui.painter();
    if rainbow {
        let stops: Vec<(f32, Color32)> = [(0.0, 0.0, 55.0), (1.0 / 6.0, 60.0, 55.0), (2.0 / 6.0, 120.0, 50.0), (3.0 / 6.0, 180.0, 50.0), (4.0 / 6.0, 240.0, 60.0), (5.0 / 6.0, 300.0, 55.0), (1.0, 360.0, 55.0)].iter().map(|(o, h, l)| (*o, super::hsl(*h, 70.0, *l, 1.0))).collect();
        gradient_rrect(p, track, 6.0, 90.0, &stops);
        sink_overlay(p, track, 6.0);
    } else {
        sink(p, track, 6.0, FIELD_BG);
        let fill = Rect::from_min_size(track.min, vec2((track.width() * t).max(12.0), 12.0));
        gradient_rrect(p, fill, 6.0, 90.0, &[(0.0, AMETHYST_DEEP), (1.0, DIAMOND)]);
    }
    let kx = rect.left() + 13.0 + (rect.width() - 26.0) * t;
    let kr = Rect::from_center_size(pos2(kx, rect.center().y), Vec2::splat(26.0));
    p.add(egui::epaint::Shadow { offset: [4, 4], blur: 10, spread: 0, color: rgba(0, 0, 0, 0.55) }.as_shape(kr, 13u8));
    gradient_rrect(p, kr, 13.0, 145.0, &[(0.0, Color32::from_rgb(0xc2, 0xb2, 0xff)), (1.0, AMETHYST_DEEP)]);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}

/// Label above a control (`label.lbl`).
pub fn lbl(ui: &mut Ui, s: &str) {
    let sp = ui.spacing().item_spacing.y;
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        text_bold(ui, s, 13.0, MUTED);
    });
    ui.add_space(8.0 - sp);
}

#[allow(dead_code)]
pub fn align_center() -> Align2 {
    Align2::CENTER_CENTER
}

// ------------------------------------------------------------------ dropdown
/// `.dd`: sunken button that opens a glass list. `items` = (value, label). Returns true when the value changed.
pub fn dropdown(ui: &mut Ui, id: &str, items: &[(&str, String)], value: &mut String, width: f32) -> bool {
    let width = if width <= 0.0 { ui.available_width() } else { width };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 45.0), Sense::click());
    let cur = items.iter().find(|(v, _)| *v == value.as_str()).map(|(_, l)| l.split('\t').next().unwrap_or("").to_string()).unwrap_or_default();
    let p = ui.painter();
    sink(p, rect, 8.0, FIELD_BG);
    let g = p.layout_no_wrap(super::i18n::tr(&cur).into_owned(), bold(14.5), TEXT);
    p.with_clip_rect(Rect::from_min_max(rect.min, pos2(rect.right() - 40.0, rect.bottom()))).galley(pos2(rect.left() + 16.0, rect.center().y - g.size().y / 2.0), g, TEXT);
    let c = pos2(rect.right() - 21.0, rect.center().y - 2.0);
    let st = Stroke::new(2.0, MUTED);
    p.line_segment([pos2(c.x - 4.0, c.y - 2.0), pos2(c.x, c.y + 2.0)], st);
    p.line_segment([pos2(c.x, c.y + 2.0), pos2(c.x + 4.0, c.y - 2.0)], st);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let open_id = ui.id().with(("dd-open", id));
    let mut open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    // for a moment after opening the list keeps the current choice in view
    let seek_id = open_id.with("seek");
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(seek_id, 3u8));
    }
    let mut changed = false;
    if open {
        let seek: u8 = ui.data(|d| d.get_temp(seek_id)).unwrap_or(0);
        if seek > 0 {
            ui.data_mut(|d| d.insert_temp(seek_id, seek - 1));
            ui.ctx().request_repaint();
        }
        // opens towards the side with more room and scrolls when the list does not fit
        let screen = ui.ctx().content_rect();
        let list_h = items.iter().map(|(_, l)| if l.split_once('\t').is_some_and(|(_, b)| !b.is_empty()) { 55.0 } else { 40.0 }).sum::<f32>() + 14.0;
        let (below, above) = (screen.bottom() - rect.bottom() - 20.0, rect.top() - TITLE_H - 12.0);
        let up = list_h > below && above > below;
        let max_h = list_h.min(if up { above } else { below }).clamp(60.0, 420.0);
        let top = if up { rect.top() - 8.0 - max_h } else { rect.bottom() + 8.0 };
        let area = egui::Area::new(open_id.with("area")).order(egui::Order::Foreground).fixed_pos(pos2(rect.left(), top)).show(ui.ctx(), |ui| {
            ui.set_width(width);
            ui.painter().add(float_shape(Rect::from_min_size(pos2(rect.left(), top), vec2(width, max_h)), 10.0));
            egui::Frame::new().inner_margin(8i8).show(ui, |ui| {
                ui.set_width(width - 16.0);
                egui::ScrollArea::vertical().id_salt(open_id.with("scroll")).min_scrolled_height(max_h - 16.0).max_height(max_h - 16.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (v, label) in items {
                    let (main, sub) = match label.split_once('\t') { Some((a, b)) if !b.is_empty() => (a, Some(b)), Some((a, _)) => (a, None), None => (label.as_str(), None) };
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), if sub.is_some() { 53.0 } else { 38.0 }), Sense::click());
                    let sel = *v == value.as_str();
                    if sel && seek > 0 {
                        ui.scroll_to_rect_animation(r, Some(egui::Align::Center), egui::style::ScrollAnimation::none());
                    }
                    if sel {
                        ui.painter().rect_filled(r, 7u8, rgba(154, 123, 255, 0.2));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 7u8, white(0.08));
                    }
                    let g = ui.painter().layout_no_wrap(super::i18n::tr(main).into_owned(), bold(14.0), TEXT);
                    if let Some(sub) = sub {
                        ui.painter().galley(pos2(r.left() + 12.0, r.top() + 9.0 + (21.0 - g.size().y) / 2.0), g, TEXT);
                        let g2 = ui.painter().layout_no_wrap(super::i18n::tr(sub).into_owned(), bold(12.0), FAINT);
                        ui.painter().galley(pos2(r.left() + 12.0, r.top() + 31.0 + (18.0 - g2.size().y) / 2.0), g2, FAINT);
                    } else {
                        ui.painter().galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, TEXT);
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        *value = v.to_string();
                        changed = true;
                    }
                }
                });
            });
        });
        let clicked_outside = ui.input(|i| i.pointer.any_pressed()) && ui.input(|i| i.pointer.interact_pos()).map(|p| !area.response.rect.contains(p) && !rect.contains(p)).unwrap_or(false);
        if changed || clicked_outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
    changed
}

// ------------------------------------------------------------------ popup menu
pub fn menu_open(ctx: &egui::Context, id: egui::Id, open: bool) {
    ctx.data_mut(|d| d.insert_temp(id, open));
}

/// Glass menu (`.menu`) anchored to the bottom-right of `anchor`. `items` = (icon, label, danger). Returns the clicked index.
pub fn popup_menu(ctx: &egui::Context, id: egui::Id, anchor: Rect, items: &[(&str, String, bool)]) -> Option<usize> {
    let open: bool = ctx.data(|d| d.get_temp(id)).unwrap_or(false);
    if !open {
        return None;
    }
    let width = 250.0;
    let height = items.len() as f32 * 40.0 + 16.0;
    let screen = ctx.content_rect();
    let x = (anchor.right() - width).clamp(screen.left() + 12.0, screen.right() - width - 12.0);
    let y = if anchor.bottom() + 8.0 + height > screen.bottom() { (anchor.top() - height - 8.0).max(12.0) } else { anchor.bottom() + 8.0 };
    let mut clicked = None;
    let area = egui::Area::new(id.with("menu")).order(egui::Order::Foreground).fixed_pos(pos2(x, y)).show(ctx, |ui| {
        ui.painter().add(float_shape(Rect::from_min_size(pos2(x, y), vec2(width, height)), 10.0));
        egui::Frame::new().inner_margin(8i8).show(ui, |ui| {
            ui.set_width(width - 16.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, (ic, label, danger)) in items.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, 7u8, if *danger { rgba(255, 107, 134, 0.14) } else { white(0.08) });
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let col = if *danger { Color32::from_rgb(0xff, 0xa0, 0xb3) } else { TEXT };
                paint_icon(ui, Rect::from_center_size(pos2(r.left() + 22.0, r.center().y), Vec2::splat(18.0)), ic, if *danger { col } else { MUTED });
                let g = ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), bold(14.0), col);
                ui.painter().galley(pos2(r.left() + 40.0, r.center().y - g.size().y / 2.0), g, col);
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
        });
    });
    let outside = ctx.input(|i| i.pointer.any_pressed()) && ctx.input(|i| i.pointer.interact_pos()).map(|p| !area.response.rect.contains(p) && !anchor.contains(p)).unwrap_or(false);
    if clicked.is_some() || outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        menu_open(ctx, id, false);
    }
    clicked
}

// ------------------------------------------------------------------ segmented control
/// `.seg`: a sunken strip of options, the active one raised. Returns true when the value changed.
pub fn segmented(ui: &mut Ui, items: &[(&str, String)], value: &mut String, diamond: bool) -> bool {
    segmented_ex(ui, items, value, diamond, false)
}
/// `.seg`; `full` stretches it over the available width (as a flex column child does in the web UI).
pub fn segmented_ex(ui: &mut Ui, items: &[(&str, String)], value: &mut String, diamond: bool, full: bool) -> bool {
    let mut widths = vec![];
    for (_, label) in items {
        let g = ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), bold(14.0), TEXT);
        widths.push(g.size().x + 36.0);
    }
    let total: f32 = widths.iter().sum::<f32>() + 4.0 * (items.len() as f32 - 1.0) + 10.0;
    if full {
        // the options share the whole width
        let extra = (ui.available_width() - total).max(0.0) / items.len() as f32;
        widths.iter_mut().for_each(|w| *w += extra);
    }
    let total = if full { ui.available_width().max(total) } else { total };
    let (rect, _) = ui.allocate_exact_size(vec2(total, 49.0), Sense::hover());
    sink(ui.painter(), rect, 8.0, rgba(10, 12, 28, 0.5));
    let mut x = rect.left() + 5.0;
    let mut changed = false;
    for ((v, label), w) in items.iter().zip(widths) {
        let r = Rect::from_min_size(pos2(x, rect.top() + 5.0), vec2(w, rect.height() - 10.0));
        let resp = ui.interact(r, ui.id().with(("seg", *v)), Sense::click());
        let on = *v == value.as_str();
        if on {
            plate(ui.painter(), r, 7.0, true);
        }
        let col = if on { if diamond { DIAMOND } else { Color32::WHITE } } else if resp.hovered() { Color32::WHITE } else { MUTED };
        let g = ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), bold(14.0), col);
        ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, col);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !on {
            *value = v.to_string();
            changed = true;
        }
        x += w + 4.0;
    }
    changed
}

// ------------------------------------------------------------------ panel (.panel.glass)
/// A glass panel whose size follows its content. `pad` is the inner padding.
pub fn panel<R>(ui: &mut Ui, pad: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    panel_ex(ui, pad, false, add)
}

pub fn panel_ex<R>(ui: &mut Ui, pad: f32, solid: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let solid_bg = ui.painter().add(egui::Shape::Noop);
    let bg = ui.painter().add(egui::Shape::Noop);
    let width = ui.available_width();
    let pad = pad + 1.0; // 1px border, like `.glass`
    let inner = Rect::from_min_size(ui.cursor().min + vec2(pad, pad), vec2(width - 2.0 * pad, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(inner.min, vec2(inner.width(), 100000.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_width(inner.width());
    child.spacing_mut().item_spacing.y = 16.0;
    let out = add(&mut child);
    let used = child.min_rect();
    let rect = Rect::from_min_size(pos2(ui.cursor().left(), ui.cursor().top()), vec2(width, used.height() + 2.0 * pad));
    if solid {
        ui.painter().set(solid_bg, float_shape(rect, 12.0));
    } else {
        ui.painter().set(bg, glass_shape(rect, 12.0));
    }
    ui.allocate_rect(rect, Sense::hover());
    out
}

/// Modal dialog with a dimmed backdrop (`.overlay` + `.modal`): 520px (760 for the wide ones), padding 28, gap 18, centered.
/// Returns true when the user asked to close it (Esc / click outside).
pub fn modal(ctx: &egui::Context, id: &str, width: f32, add: impl FnOnce(&mut Ui)) -> bool {
    let screen = ctx.content_rect();
    let mut close = false;
    // the title bar stays reachable: the window can be moved, minimised and closed while a dialog is open
    egui::Area::new(egui::Id::new((id, "bd"))).order(egui::Order::Middle).fixed_pos(screen.min + vec2(0.0, TITLE_H)).show(ctx, |ui| {
        let (rect, resp) = ui.allocate_exact_size(screen.size() - vec2(0.0, TITLE_H), Sense::click());
        ui.painter().rect_filled(rect, 0u8, rgba(6, 7, 16, 0.55));
        if resp.clicked() {
            close = true;
        }
    });
    let wide = width > 600.0;
    let w = (if wide { 760.0_f32 } else { 520.0_f32 }).min(screen.width() - 60.0);
    let x = screen.center().x - w / 2.0;
    let hid = egui::Id::new((id, "h"));
    let prev: Option<f32> = ctx.data(|d| d.get_temp(hid));
    // centred in the space below the title bar
    let gap = if wide { 20.0 } else { 8.0 };
    let maxh = screen.height() - TITLE_H - 2.0 * gap;
    let h = prev.unwrap_or(300.0).min(maxh);
    let y = (screen.center().y + TITLE_H / 2.0 - h / 2.0).max(screen.top() + TITLE_H + gap);
    egui::Area::new(egui::Id::new((id, "dlg"))).order(egui::Order::Middle).fixed_pos(pos2(x, y)).show(ctx, |ui| {
        ui.set_width(w);
        if prev.is_none() {
            ui.set_opacity(0.0);
        }
        egui::ScrollArea::vertical().id_salt((id, "sa")).min_scrolled_height(h).max_height(maxh).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(w);
            let used = modal_panel(ui, add);
            if prev.is_none_or(|p| (p - used).abs() > 0.5) {
                ctx.request_repaint();
            }
            ctx.data_mut(|d| d.insert_temp(hid, used));
        });
    });
    // A press on the dimmed area raises it (egui does that with every area) and the order is remembered after closing,
    // so the next time the dialog would open underneath. Tied together, the dialog always stays right above its backdrop.
    ctx.set_sublayer(egui::LayerId::new(egui::Order::Middle, egui::Id::new((id, "bd"))), egui::LayerId::new(egui::Order::Middle, egui::Id::new((id, "dlg"))));
    if prev.is_none() {
        ctx.request_repaint();
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    close
}

/// `.modal`: gradient(145deg, rgba(36,40,76,.92), rgba(20,22,44,.95)), glass border, padding 28, gap 18. Returns the height.
fn modal_panel(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> f32 {
    let bg = ui.painter().add(egui::Shape::Noop);
    let width = ui.available_width();
    let pad = 29.0;
    let origin = ui.cursor().min;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(origin + vec2(pad, pad), vec2(width - 2.0 * pad, 100000.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_width(width - 2.0 * pad);
    child.spacing_mut().item_spacing = vec2(12.0, 18.0);
    add(&mut child);
    let used = child.min_rect();
    let rect = Rect::from_min_size(origin, vec2(width, used.height() + 2.0 * pad));
    ui.painter().set(bg, float_shape(rect, 14.0));
    ui.allocate_rect(rect, Sense::hover());
    rect.height()
}

/// Panel title + optional description (`.panel h2`, `.desc`).
pub fn panel_head(ui: &mut Ui, title: &str, desc: &str) {
    h2(ui, title, 19.0);
    if !desc.is_empty() {
        ui.add_space(-6.0);
        text_wrap(ui, desc, 13.5, MUTED);
    }
}

/// Setting row: title + description on the left, control on the right (`.srow`).
pub fn srow(ui: &mut Ui, first: bool, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    if !first {
        let y = ui.cursor().top();
        ui.painter().line_segment([pos2(ui.max_rect().left(), y), pos2(ui.max_rect().right(), y)], Stroke::new(1.0, white(0.07)));
        ui.add_space(14.0);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_max_width((ui.available_width() - 150.0).max(200.0));
            text_bold(ui, title, 14.0, TEXT);
            if !desc.is_empty() {
                ui.add_space(2.0);
                text_wrap(ui, desc, 13.0, MUTED);
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

/// Colour emoji for instance icons (the 12 from the picker). egui cannot draw colour fonts, so they are bundled as SVG.
pub fn emoji_svg(e: &str) -> Option<(&'static str, &'static [u8])> {
    let cp: Vec<u32> = e.trim().chars().map(|c| c as u32).filter(|c| *c != 0xfe0f).collect();
    Some(match cp.as_slice() {
        [0x26cf] => ("26cf", include_bytes!("../../assets/emoji/26cf.svg")),
        [0x1f5e1] => ("1f5e1", include_bytes!("../../assets/emoji/1f5e1.svg")),
        [0x1f3f0] => ("1f3f0", include_bytes!("../../assets/emoji/1f3f0.svg")),
        [0x1f332] => ("1f332", include_bytes!("../../assets/emoji/1f332.svg")),
        [0x1f680] => ("1f680", include_bytes!("../../assets/emoji/1f680.svg")),
        [0x1f52e] => ("1f52e", include_bytes!("../../assets/emoji/1f52e.svg")),
        [0x1f9ea] => ("1f9ea", include_bytes!("../../assets/emoji/1f9ea.svg")),
        [0x1f409] => ("1f409", include_bytes!("../../assets/emoji/1f409.svg")),
        [0x1f3ae] => ("1f3ae", include_bytes!("../../assets/emoji/1f3ae.svg")),
        [0x1f525] => ("1f525", include_bytes!("../../assets/emoji/1f525.svg")),
        [0x2744] => ("2744", include_bytes!("../../assets/emoji/2744.svg")),
        [0x1f338] => ("1f338", include_bytes!("../../assets/emoji/1f338.svg")),
        _ => return None,
    })
}

/// Draws an emoji of `size` px centred at `c`. Returns false when there is no bundled image for it.
pub fn paint_emoji(ui: &Ui, c: egui::Pos2, size: f32, e: &str) -> bool {
    let Some((name, bytes)) = emoji_svg(e) else { return false };
    let img = Image::from_bytes(format!("bytes://glass-emoji-{name}.svg"), egui::load::Bytes::Static(bytes));
    img.paint_at(ui, Rect::from_center_size(c, Vec2::splat(size)));
    true
}

/// `<details class="help">`: a sunken box whose summary toggles the content.
pub fn help_box(ui: &mut Ui, id: &str, summary: &str, add: impl FnOnce(&mut Ui)) {
    let key = egui::Id::new(("help", id));
    let mut open: bool = ui.ctx().data_mut(|d| d.get_temp(key)).unwrap_or(false);
    let bg = ui.painter().add(egui::Shape::Noop);
    let width = ui.available_width();
    let origin = ui.cursor().min;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(origin + vec2(16.0, 12.0), vec2(width - 32.0, 100000.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing.y = 8.0;
    let (sr, resp) = child.allocate_exact_size(vec2(width - 32.0, 21.0), Sense::click());
    // disclosure triangle + summary
    let c = pos2(sr.left() + 5.0, sr.center().y);
    let col = if resp.hovered() { TEXT } else { MUTED };
    let tri = if open { vec![pos2(c.x - 4.5, c.y - 3.0), pos2(c.x + 4.5, c.y - 3.0), pos2(c.x, c.y + 4.0)] } else { vec![pos2(c.x - 3.0, c.y - 4.5), pos2(c.x - 3.0, c.y + 4.5), pos2(c.x + 4.0, c.y)] };
    child.painter().add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
    let g = child.painter().layout_no_wrap(super::i18n::tr(summary).into_owned(), bold(14.0), MUTED);
    child.painter().galley(pos2(sr.left() + 16.0, sr.center().y - g.size().y / 2.0), g, MUTED);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        open = !open;
        ui.ctx().data_mut(|d| d.insert_temp(key, open));
    }
    if open {
        child.add_space(4.0);
        add(&mut child);
    }
    let used = child.min_rect();
    let rect = Rect::from_min_size(origin, vec2(width, used.height() + 24.0));
    ui.painter().set(bg, egui::Shape::rect_filled(rect, 10u8, rgba(10, 12, 28, 0.45)));
    ui.allocate_rect(rect, Sense::hover());
}


/// Width the button will take, for centring it or leaving room next to it.
pub fn measure(ui: &mut Ui, b: Btn) -> f32 {
    let mut probe = ui.new_child(egui::UiBuilder::new().id_salt("measure").invisible().max_rect(Rect::from_min_size(pos2(-5000.0, -5000.0), vec2(600.0, 100.0))));
    b.show(&mut probe).rect.width()
}

/// Text cut to one line with an ellipsis when it does not fit.
pub fn one_line(p: &egui::Painter, s: &str, font: egui::FontId, color: Color32, max_w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(s.to_string(), egui::TextFormat { font_id: font, color, ..Default::default() });
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.layout_job(job)
}

/// `.empty.small.glass`: gem 72, title 20, text wrapped at 44ch, optional primary button. Returns true when the button was clicked.
/// `fit` = shrink to the text (flex parent with auto margins) instead of filling up to 520px (block parent).
pub fn empty_small(ui: &mut Ui, fit: bool, icon_name: &str, title: &str, body_text: &str, button: Option<(&str, &str)>) -> bool {
    let total_w = ui.available_width();
    let mut job = egui::text::LayoutJob::single_section(
        super::i18n::tr(body_text).into_owned(),
        egui::text::TextFormat { font_id: body(14.0), color: MUTED, line_height: Some(21.0), ..Default::default() },
    );
    job.wrap.max_width = 385.6;
    job.halign = egui::Align::Center;
    let g = ui.painter().layout_job(job);
    let card_w = if fit { (g.size().x.max(385.6 - 6.0) + 56.0).min(520.0).max(444.0) } else { 520.0 }.min(total_w);
    let p_h = g.size().y;
    let h = 33.0 + 72.0 + 16.0 + 30.0 + 10.0 + p_h + 10.0 + if button.is_some() { 10.0 + 43.0 } else { 0.0 } + 33.0;
    let (full, _) = ui.allocate_exact_size(vec2(total_w, h), Sense::hover());
    let rect = Rect::from_center_size(full.center(), vec2(card_w, h));
    glass(ui.painter(), rect, 12.0);
    let gem = Rect::from_center_size(pos2(rect.center().x, rect.top() + 33.0 + 36.0), vec2(72.0, 72.0));
    sink(ui.painter(), gem, 12.0, FIELD_BG);
    paint_icon(ui, Rect::from_center_size(gem.center(), vec2(34.0, 34.0)), icon_name, DIAMOND);
    let tg = ui.painter().layout_no_wrap(super::i18n::tr(title).into_owned(), heading(20.0), TEXT);
    let ty = rect.top() + 33.0 + 72.0 + 16.0;
    ui.painter().galley(pos2(rect.center().x - tg.size().x / 2.0, ty + (30.0 - tg.size().y) / 2.0), tg, TEXT);
    ui.painter().galley(pos2(rect.center().x, ty + 40.0), g, MUTED);
    let mut clicked = false;
    if let Some((ic, label)) = button {
        let by = ty + 40.0 + p_h + 10.0 + 10.0;
        let bw = {
            let g = ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), bold(14.0), TEXT);
            g.size().x + 36.0 + 26.0
        };
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(rect.center().x - bw / 2.0, by), vec2(bw, 43.0))));
        clicked = btn(label).icon(ic).primary().show(&mut bui).clicked();
    }
    clicked
}

/// `.notice.glass`: icon 26 + text, padding 16/20, ember (or red) tint.
pub fn notice_box(ui: &mut Ui, icon_name: &str, msg: &str, err: bool) {
    let w = ui.available_width();
    let tw = w - 2.0 - 40.0 - 26.0 - 16.0;
    let mut job = egui::text::LayoutJob::single_section(
        super::i18n::tr(msg).into_owned(),
        egui::text::TextFormat { font_id: body(14.0), color: TEXT, line_height: Some(21.0), ..Default::default() },
    );
    job.wrap.max_width = tw;
    let g = ui.painter().layout_job(job);
    let inner = g.size().y.max(26.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, inner + 34.0), Sense::hover());
    let (c, bd) = if err { ((255, 107, 134), rgba(255, 107, 134, 0.5)) } else { ((255, 161, 97), rgba(255, 161, 97, 0.4)) };
    // the tint gradient replaces the glass background
    gradient_rrect(ui.painter(), rect, 12.0, 145.0, &[(0.0, rgba(c.0, c.1, c.2, 0.14)), (1.0, rgba(c.0, c.1, c.2, 0.04))]);
    ui.painter().rect_stroke(rect, 12u8, Stroke::new(1.0, bd), StrokeKind::Inside);
    let ic = Rect::from_min_size(pos2(rect.left() + 21.0, rect.center().y - 13.0), vec2(26.0, 26.0));
    paint_icon(ui, ic, icon_name, if err { DANGER } else { EMBER });
    ui.painter().galley(pos2(ic.right() + 16.0, rect.center().y - g.size().y / 2.0), g, TEXT);
}

/// `.btn.icon-btn.ghost` at an explicit size (36 in list rows, 40 elsewhere).
pub fn icon_btn(ui: &mut Ui, icon_name: &str, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8u8, white(0.07));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let col = if resp.hovered() { Color32::WHITE } else { MUTED };
    paint_icon(ui, Rect::from_center_size(rect.center(), Vec2::splat(18.0)), icon_name, col);
    resp
}

/// `.field.mono` / `textarea.field`: monospace 12.5px, padding 13/16. `multi` = textarea.
pub fn field_mono(ui: &mut Ui, value: &mut String, hint: &str, width: f32, h: f32, multi: bool) -> Response {
    let width = if width <= 0.0 { ui.available_width() } else { width };
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let inner = Rect::from_min_max(pos2(rect.left() + 16.0, rect.top() + 2.0 + if multi { 11.0 } else { 0.0 }), pos2(rect.right() - 12.0, rect.bottom() - 2.0));
    let id = ui.next_auto_id();
    let focused = ui.memory(|m| m.has_focus(id));
    sink(ui.painter(), rect, 8.0, FIELD_BG);
    if focused {
        ui.painter().rect_stroke(rect.expand(1.0), 9u8, Stroke::new(2.0, rgba(154, 123, 255, 0.6)), StrokeKind::Outside);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(if multi { egui::Align::Min } else { egui::Align::Center })));
    let font = egui::FontId::new(12.5, egui::FontFamily::Monospace);
    let te = if multi { egui::TextEdit::multiline(value).desired_rows(3) } else { egui::TextEdit::singleline(value) }
        .id(id)
        .hint_text(egui::RichText::new(super::i18n::tr(hint).into_owned()).color(FAINT).font(font.clone()))
        .font(font)
        .text_color(TEXT)
        .frame(egui::Frame::NONE)
        .desired_width(inner.width());
    child.add_sized(inner.size(), te)
}

/// `.modal .foot`: right-aligned, gap 12, margin-top 6. Buttons are added right-to-left (confirm first, Cancel last).
pub fn modal_foot<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    modal_foot_h(ui, 43.0, add)
}

pub fn modal_foot_h<R>(ui: &mut Ui, h: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(6.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let mut r = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
    r.spacing_mut().item_spacing.x = 12.0;
    add(&mut r)
}

/// `askModal`: title, paragraphs, optional "I understand" checkbox, Cancel + confirm. Returns Some(true) = confirmed, Some(false) = dismissed.
pub fn ask_modal(ctx: &egui::Context, id: &str, title: &str, body_paras: &[String], confirm_label: &str, danger: bool, confirm_icon: Option<&str>, extra: Option<&str>, ghost_cancel: bool) -> Option<bool> {
    ask_modal_n(ctx, id, title, body_paras, None, confirm_label, danger, confirm_icon, extra, ghost_cancel)
}

/// `ask_modal` with an optional red notice box after the paragraphs.
pub fn ask_modal_n(ctx: &egui::Context, id: &str, title: &str, body_paras: &[String], notice: Option<&str>, confirm_label: &str, danger: bool, confirm_icon: Option<&str>, extra: Option<&str>, _ghost_cancel: bool) -> Option<bool> {
    let mut result: Option<bool> = None;
    let ack_id = egui::Id::new((id, "ack"));
    let mut ack: bool = ctx.data(|d| d.get_temp(ack_id)).unwrap_or(false);
    let closed = modal(ctx, id, 520.0, |ui| {
        h2(ui, title, 24.0);
        for p in body_paras {
            text_wrap(ui, p.clone(), 14.0, MUTED);
        }
        if let Some(nt) = notice {
            notice_box(ui, "alert", nt, true);
        }
        if let Some(e) = extra {
            check_row(ui, &mut ack, e);
        }
        modal_foot(ui, |ui| {
            let mut b = btn(confirm_label);
            if let Some(ic) = confirm_icon {
                b = b.icon(ic);
            }
            b = if danger { b.danger() } else { b.primary() };
            if b.enabled(extra.is_none() || ack).show(ui).clicked() {
                result = Some(true);
            }
            if btn("Cancel").ghost().show(ui).clicked() {
                result = Some(false);
            }
        });
    });
    ctx.data_mut(|d| d.insert_temp(ack_id, ack));
    if result.is_some() {
        ctx.data_mut(|d| d.remove::<bool>(ack_id));
    }
    if closed && result.is_none() {
        result = Some(false);
    }
    result
}

/// the inset shadow of `sink()` without a fill (for gradient tracks)
fn sink_overlay(p: &egui::Painter, rect: Rect, r: f32) {
    let inner = p.with_clip_rect(rect);
    let _ = r;
    inner.rect_filled(Rect::from_min_size(rect.min, vec2(rect.width(), 2.0)), 0u8, rgba(0, 0, 0, 0.25));
}

/// `.lbl` in dialogs: 13px/700 muted, 19.5px line (4px inset), 8px gap below
pub fn clbl(ui: &mut Ui, s: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 19.5), Sense::hover());
    let g = ui.painter().layout_no_wrap(super::i18n::tr(s).into_owned(), bold(13.0), MUTED);
    ui.painter().galley(pos2(r.left() + 4.0, r.top() + (19.5 - g.size().y) / 2.0), g, MUTED);
    ui.add_space(8.0);
}


#[cfg(test)]
mod tests {
    use super::*;

    /// One frame with the dialog open (or not) and the given events; returns whether it asked to be closed.
    fn frame(ctx: &egui::Context, open: bool, events: Vec<egui::Event>) -> bool {
        let mut closed = false;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 780.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            if open {
                closed = modal(ui.ctx(), "t", 520.0, |ui| {
                    ui.allocate_exact_size(vec2(300.0, 200.0), Sense::hover());
                });
            }
        });
        out.textures_delta.clear();
        closed
    }

    fn on_top(ctx: &egui::Context) -> bool {
        ctx.layer_id_at(pos2(600.0, 400.0)).map(|l| l.id) == Some(egui::Id::new(("t", "dlg")))
    }

    /// Closing a dialog with a click outside used to leave its backdrop above it the next time it was opened.
    #[test]
    fn a_dialog_opens_above_its_backdrop_every_time() {
        let ctx = egui::Context::default();
        let button = |pressed: bool, x: f32| egui::Event::PointerButton { pos: pos2(x, 700.0), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for round in 0..3 {
            for _ in 0..3 {
                frame(&ctx, true, vec![]);
            }
            assert!(on_top(&ctx), "opened, round {round}");
            // pressed outside and dragged away: the dialog stays open and usable
            frame(&ctx, true, vec![egui::Event::PointerMoved(pos2(60.0, 700.0)), button(true, 60.0)]);
            frame(&ctx, true, vec![egui::Event::PointerMoved(pos2(200.0, 700.0))]);
            assert!(!frame(&ctx, true, vec![button(false, 200.0)]));
            frame(&ctx, true, vec![]);
            assert!(on_top(&ctx), "after a press outside, round {round}");
            // a click outside closes it
            frame(&ctx, true, vec![egui::Event::PointerMoved(pos2(60.0, 700.0)), button(true, 60.0)]);
            assert!(frame(&ctx, true, vec![button(false, 60.0)]));
            frame(&ctx, false, vec![]);
            frame(&ctx, false, vec![]);
        }
    }
}
