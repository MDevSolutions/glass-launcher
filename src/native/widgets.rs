//! Neumorphic / glass controls drawn with egui's painter, matching `ui/styles.css`.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use egui::{pos2, vec2, Align2, Color32, CornerRadius, Image, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::icons_data::icon_markup;
use super::theme::*;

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
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(body(size)).color(color)).selectable(false))
}
pub fn text_bold(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(bold(size)).color(color)).selectable(false))
}
pub fn text_wrap(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(body(size)).color(color)).selectable(false).wrap())
}
pub fn h1(ui: &mut Ui, s: impl Into<String>) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(heading(34.0)).color(TEXT)).selectable(false))
}
pub fn h2(ui: &mut Ui, s: impl Into<String>, size: f32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(tr_s(s)).font(heading(size)).color(TEXT)).selectable(false))
}

// ------------------------------------------------------------------ buttons
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Primary,
    Danger,
    Ghost,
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
                    egui::epaint::Shadow { offset: [0, 12], blur: 30, spread: 0, color: rgba(122, 92, 255, 0.55) }.as_shape(rect_p.shrink(10.0), r as u8).into_shape(p);
                    raise(p, rect_p, r, true);
                    gradient_rrect(p, rect_p, r, 135.0, &[(0.0, b(Color32::from_rgb(0x74, 0x58, 0xfb))), (1.0, b(Color32::from_rgb(0x4f, 0x34, 0xe6)))]);
                    p.rect_filled(egui::Rect::from_min_max(pos2(rect_p.left() + r, rect_p.top() + 1.0), pos2(rect_p.right() - r, rect_p.top() + 2.0)), CornerRadius::ZERO, white(0.28));
                }
            }
            Kind::Normal | Kind::Danger => {
                let (c1, c2) = if self.kind == Kind::Danger { (Color32::from_rgb(0x3a, 0x1a, 0x2c), Color32::from_rgb(0x2a, 0x12, 0x22)) } else { (Color32::from_rgb(0x1d, 0x21, 0x40), Color32::from_rgb(0x14, 0x17, 0x2d)) };
                if self.kind == Kind::Danger {
                    fg = Color32::from_rgb(0xff, 0xd3, 0xdb);
                }
                if pressed {
                    sink(p, rect_p, r, c2);
                } else {
                    raise(p, rect_p, r, true);
                    gradient_rrect(p, rect_p, r, 145.0, &[(0.0, b(c1)), (1.0, b(c2))]);
                }
            }
        }
        if !self.enabled {
            fg = fg.gamma_multiply(0.45);
            p.rect_filled(rect_p, r as u8, rgba(11, 13, 23, 0.25));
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

trait IntoShapeExt {
    fn into_shape(self, p: &egui::Painter);
}
impl IntoShapeExt for egui::epaint::RectShape {
    fn into_shape(self, p: &egui::Painter) {
        p.add(self);
    }
}

// ------------------------------------------------------------------ fields
/// Text input with the sunken field look. Returns the egui response of the inner editor.
pub fn field(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    field_ex(ui, value, hint, width, false, None)
}
pub fn field_ex(ui: &mut Ui, value: &mut String, hint: &str, width: f32, password: bool, icon_name: Option<&str>) -> Response {
    let h = 46.0;
    let width = if width <= 0.0 { ui.available_width() } else { width };
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let left_pad = if icon_name.is_some() { 44.0 } else { 16.0 };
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
        .hint_text(egui::RichText::new(super::i18n::tr(hint).into_owned()).color(FAINT).font(body(14.5)))
        .font(bold(14.5))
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
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let p = ui.painter();
    if *on {
        gradient_rrect(p, rect, 6.0, 135.0, &[(0.0, Color32::from_rgb(0x74, 0x58, 0xfb)), (1.0, Color32::from_rgb(0x4f, 0x34, 0xe6))]);
        paint_icon(ui, rect.shrink(3.0), "check", Color32::WHITE);
    } else {
        sink(p, rect, 6.0, FIELD_BG);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChipKind {
    Plain,
    Accent,
    Diamond,
    Warn,
}
pub fn chip(ui: &mut Ui, label: &str, kind: ChipKind) -> Response {
    let (fg, bg, bd) = match kind {
        ChipKind::Plain => (MUTED, white(0.06), white(0.09)),
        ChipKind::Accent => (Color32::from_rgb(0xd6, 0xca, 0xff), rgba(154, 123, 255, 0.16), rgba(154, 123, 255, 0.30)),
        ChipKind::Diamond => (Color32::from_rgb(0xa8, 0xf5, 0xea), rgba(77, 227, 208, 0.12), rgba(77, 227, 208, 0.28)),
        ChipKind::Warn => (Color32::from_rgb(0xff, 0xd0, 0xad), rgba(255, 161, 97, 0.14), rgba(255, 161, 97, 0.32)),
    };
    let g = ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), bold(12.0), fg);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 22.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 11u8, bg);
    p.rect_stroke(rect, 11u8, Stroke::new(1.0, bd), StrokeKind::Inside);
    p.galley(pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0), g, fg);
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
    let width = if width <= 0.0 { ui.available_width() } else { width };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click_and_drag());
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
    sink(p, track, 6.0, FIELD_BG);
    let fill = Rect::from_min_size(track.min, vec2((track.width() * t).max(12.0), 12.0));
    gradient_rrect(p, fill, 6.0, 90.0, &[(0.0, AMETHYST_DEEP), (1.0, DIAMOND)]);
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
    ui.add_space(0.0);
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        text_bold(ui, s, 13.0, MUTED);
    });
}

#[allow(dead_code)]
pub fn align_center() -> Align2 {
    Align2::CENTER_CENTER
}

// ------------------------------------------------------------------ dropdown
/// `.dd`: sunken button that opens a glass list. `items` = (value, label). Returns true when the value changed.
pub fn dropdown(ui: &mut Ui, id: &str, items: &[(&str, String)], value: &mut String, width: f32) -> bool {
    let width = if width <= 0.0 { ui.available_width() } else { width };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 46.0), Sense::click());
    let cur = items.iter().find(|(v, _)| *v == value.as_str()).map(|(_, l)| l.clone()).unwrap_or_default();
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
    if resp.clicked() {
        open = !open;
    }
    let mut changed = false;
    if open {
        let area = egui::Area::new(open_id.with("area")).order(egui::Order::Foreground).fixed_pos(pos2(rect.left(), rect.bottom() + 8.0)).show(ui.ctx(), |ui| {
            ui.set_width(width);
            let r = ui.max_rect();
            let _ = r;
            egui::Frame::new().fill(rgba(22, 25, 49, 0.96)).stroke(Stroke::new(1.0, white(0.13))).corner_radius(9u8).inner_margin(8i8).shadow(egui::epaint::Shadow { offset: [0, 30], blur: 60, spread: 0, color: rgba(0, 0, 0, 0.7) }).show(ui, |ui| {
                ui.set_width(width - 16.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (v, label) in items {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                    let sel = *v == value.as_str();
                    if sel {
                        ui.painter().rect_filled(r, 7u8, rgba(154, 123, 255, 0.2));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 7u8, white(0.08));
                    }
                    let g = ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), body(14.0), TEXT);
                    ui.painter().galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, TEXT);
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
        egui::Frame::new().fill(rgba(22, 25, 49, 0.96)).stroke(Stroke::new(1.0, white(0.13))).corner_radius(10u8).inner_margin(8i8).shadow(egui::epaint::Shadow { offset: [0, 30], blur: 60, spread: 0, color: rgba(0, 0, 0, 0.7) }).show(ui, |ui| {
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
    let mut widths = vec![];
    for (_, label) in items {
        let g = ui.painter().layout_no_wrap(super::i18n::tr(label).into_owned(), bold(14.0), TEXT);
        widths.push(g.size().x + 36.0);
    }
    let total: f32 = widths.iter().sum::<f32>() + 4.0 * (items.len() as f32 - 1.0) + 10.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 44.0), Sense::hover());
    sink(ui.painter(), rect, 8.0, rgba(10, 12, 28, 0.5));
    let mut x = rect.left() + 5.0;
    let mut changed = false;
    for ((v, label), w) in items.iter().zip(widths) {
        let r = Rect::from_min_size(pos2(x, rect.top() + 5.0), vec2(w, rect.height() - 10.0));
        let resp = ui.interact(r, ui.id().with(("seg", *v)), Sense::click());
        let on = *v == value.as_str();
        if on {
            raise(ui.painter(), r, 7.0, true);
            gradient_rrect(ui.painter(), r, 7.0, 145.0, &[(0.0, Color32::from_rgb(0x23, 0x28, 0x52)), (1.0, Color32::from_rgb(0x1a, 0x1e, 0x3d))]);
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
    let inner = Rect::from_min_size(ui.cursor().min + vec2(pad, pad), vec2(width - 2.0 * pad, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(inner.min, vec2(inner.width(), 100000.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_width(inner.width());
    child.spacing_mut().item_spacing.y = 16.0;
    let out = add(&mut child);
    let used = child.min_rect();
    let rect = Rect::from_min_size(pos2(ui.cursor().left(), ui.cursor().top()), vec2(width, used.height() + 2.0 * pad));
    if solid {
        ui.painter().set(solid_bg, egui::Shape::rect_filled(rect, 12u8, Color32::from_rgb(0x12, 0x15, 0x2b)));
    }
    ui.painter().set(bg, glass_shape(rect, 12.0));
    ui.allocate_rect(rect, Sense::hover());
    out
}

/// Modal dialog with a dimmed backdrop. Returns true when the user asked to close it (Esc / click outside).
pub fn modal(ctx: &egui::Context, id: &str, width: f32, add: impl FnOnce(&mut Ui)) -> bool {
    let screen = ctx.content_rect();
    let mut close = false;
    ctx.request_repaint_after(std::time::Duration::from_millis(40));
    egui::Area::new(egui::Id::new((id, "bd"))).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(rect, 0u8, rgba(3, 4, 12, 0.62));
        if resp.clicked() {
            close = true;
        }
    });
    let w = width.min(screen.width() - 40.0);
    let x = screen.center().x - w / 2.0;
    egui::Area::new(egui::Id::new((id, "dlg"))).order(egui::Order::Middle).fixed_pos(pos2(x, screen.top() + 46.0)).show(ctx, |ui| {
        ui.set_width(w);
        let hid = egui::Id::new((id, "h"));
        let prev: f32 = ctx.data(|d| d.get_temp(hid)).unwrap_or(300.0);
        let maxh = screen.height() - 100.0;
        egui::ScrollArea::vertical().id_salt((id, "sa")).min_scrolled_height(prev.min(maxh)).max_height(maxh).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(w);
            panel_ex(ui, 26.0, true, add);
            ctx.data_mut(|d| d.insert_temp(hid, ui.min_rect().height() + 30.0));
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    close
}

/// Panel title + optional description (`.panel h2`, `.desc`).
pub fn panel_head(ui: &mut Ui, title: &str, desc: &str) {
    h2(ui, title, 19.0);
    if !desc.is_empty() {
        ui.add_space(-10.0);
        text_wrap(ui, desc, 13.5, MUTED);
    }
}

/// Setting row: title + description on the left, control on the right (`.srow`).
pub fn srow(ui: &mut Ui, first: bool, title: &str, desc: &str, control: impl FnOnce(&mut Ui)) {
    if !first {
        let y = ui.cursor().top();
        ui.painter().line_segment([pos2(ui.max_rect().left(), y), pos2(ui.max_rect().right(), y)], Stroke::new(1.0, white(0.07)));
        ui.add_space(0.0);
    }
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 150.0).max(200.0));
            text_bold(ui, title, 14.0, TEXT);
            if !desc.is_empty() {
                ui.add_space(-6.0);
                text_wrap(ui, desc, 13.0, MUTED);
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}
