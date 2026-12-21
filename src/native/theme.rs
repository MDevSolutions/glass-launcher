//! Visual language of the launcher (colours, fonts, glass / neumorphic painting helpers).
//! The numbers mirror `ui/styles.css` so the native interface looks like the web one.
use egui::epaint::{Mesh, Shadow, Vertex};
use egui::{pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use std::sync::Arc;

pub const SLATE0: Color32 = Color32::from_rgb(0x0b, 0x0d, 0x17);
pub const TEXT: Color32 = Color32::from_rgb(0xec, 0xee, 0xff);
pub const MUTED: Color32 = Color32::from_rgb(0xa0, 0xa7, 0xcc);
pub const FAINT: Color32 = Color32::from_rgb(0x8a, 0x92, 0xb8);
pub const AMETHYST: Color32 = Color32::from_rgb(0x9a, 0x7b, 0xff);
pub const AMETHYST_DEEP: Color32 = Color32::from_rgb(0x6a, 0x4c, 0xf2);
pub const DIAMOND: Color32 = Color32::from_rgb(0x4d, 0xe3, 0xd0);
pub const EMBER: Color32 = Color32::from_rgb(0xff, 0xa1, 0x61);
pub const DANGER: Color32 = Color32::from_rgb(0xff, 0x6b, 0x86);
pub const OK: Color32 = Color32::from_rgb(0x5e, 0xea, 0xa0);
pub const FIELD_BG: Color32 = Color32::from_rgb(0x0f, 0x12, 0x26);

pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
}
pub fn white(a: f32) -> Color32 {
    rgba(255, 255, 255, a)
}

pub fn heading(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Bricolage".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ManropeBold".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "Manrope-Medium", include_bytes!("../../assets/fonts/Manrope-Medium.ttf"));
    add(&mut fonts, "Manrope-Bold", include_bytes!("../../assets/fonts/Manrope-Bold.ttf"));
    add(&mut fonts, "Bricolage-Bold", include_bytes!("../../assets/fonts/Bricolage-Bold.ttf"));
    add(&mut fonts, "ManropeExt-Medium", include_bytes!("../../assets/fonts/ManropeExt-Medium.ttf"));
    add(&mut fonts, "ManropeExt-Bold", include_bytes!("../../assets/fonts/ManropeExt-Bold.ttf"));
    add(&mut fonts, "BricolageExt-Bold", include_bytes!("../../assets/fonts/BricolageExt-Bold.ttf"));
    // the "ext" files carry the Latin-Extended letters (Polish ą ć ę ł ń ś ź ż) and act as fallbacks
    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "ManropeExt-Medium".into());
    prop.insert(0, "Manrope-Medium".into());
    fonts.families.insert(FontFamily::Name("ManropeBold".into()), vec!["Manrope-Bold".into(), "ManropeExt-Bold".into(), "Manrope-Medium".into()]);
    fonts.families.insert(FontFamily::Name("Bricolage".into()), vec!["Bricolage-Bold".into(), "BricolageExt-Bold".into(), "Manrope-Bold".into()]);
    // check marks, arrows and other symbols the text fonts do not carry (subset of DejaVu Sans, free licence)
    add(&mut fonts, "Symbols", include_bytes!("../../assets/fonts/Symbols.ttf"));
    for fam in [FontFamily::Proportional, FontFamily::Monospace, FontFamily::Name("ManropeBold".into()), FontFamily::Name("Bricolage".into())] {
        fonts.families.entry(fam).or_default().push("Symbols".into());
    }
    ctx.set_fonts(fonts);
}

pub fn install_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.visuals.dark_mode = true;
        s.visuals.override_text_color = Some(TEXT);
        s.visuals.panel_fill = Color32::TRANSPARENT;
        s.visuals.window_fill = Color32::from_rgb(0x14, 0x17, 0x2d);
        s.visuals.extreme_bg_color = FIELD_BG;
        s.visuals.selection.bg_fill = rgba(154, 123, 255, 0.45);
        s.visuals.selection.stroke = Stroke::new(1.0, TEXT);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
        s.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        s.visuals.widgets.hovered.bg_stroke = Stroke::NONE;
        s.visuals.widgets.active.bg_stroke = Stroke::NONE;
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.floating = true;
        s.spacing.scroll.foreground_color = false;
        s.spacing.scroll.dormant_handle_opacity = 0.0;
        s.spacing.scroll.active_handle_opacity = 0.3;
        s.spacing.scroll.interact_handle_opacity = 0.5;
    });
}

// ------------------------------------------------------------------ gradients and shadows

/// Colour at `t` (0..1) along a two-stop gradient.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Points of a rounded rectangle outline (clockwise), `seg` segments per corner.
pub fn rounded_outline(rect: Rect, r: f32, seg: usize) -> Vec<Pos2> {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let mut pts = Vec::with_capacity(seg * 4 + 4);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    for (c, start) in corners {
        for i in 0..=seg {
            let a = (start + 90.0 * i as f32 / seg as f32).to_radians();
            pts.push(pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts
}

/// Linear gradient over a rounded rectangle. `angle_deg` follows CSS (180 = top→bottom, 90 = left→right, 145 = diagonal).
pub fn gradient_rrect(p: &Painter, rect: Rect, r: f32, angle_deg: f32, stops: &[(f32, Color32)]) {
    if let Some(s) = gradient_shape(rect, r, angle_deg, stops) {
        p.add(s);
    }
}

pub fn gradient_shape(rect: Rect, r: f32, angle_deg: f32, stops: &[(f32, Color32)]) -> Option<Shape> {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return None;
    }
    let a = angle_deg.to_radians();
    let dir = vec2(a.sin(), -a.cos());
    let half = (rect.width() * dir.x.abs() + rect.height() * dir.y.abs()) / 2.0;
    let center = rect.center();
    let color_at = |pt: Pos2| -> Color32 {
        let t = ((pt - center).dot(dir) / (2.0 * half.max(0.001))) + 0.5;
        let t = t.clamp(0.0, 1.0);
        let mut prev = stops[0];
        for s in stops {
            if t <= s.0 {
                let span = (s.0 - prev.0).max(0.0001);
                return lerp_color(prev.1, s.1, (t - prev.0) / span);
            }
            prev = *s;
        }
        stops[stops.len() - 1].1
    };
    let outline = rounded_outline(rect, r, 6);
    let mut mesh = Mesh::default();
    let c = rect.center();
    mesh.vertices.push(Vertex { pos: c, uv: egui::epaint::WHITE_UV, color: color_at(c) });
    for pt in &outline {
        mesh.vertices.push(Vertex { pos: *pt, uv: egui::epaint::WHITE_UV, color: color_at(*pt) });
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    Some(Shape::mesh(mesh))
}

/// Soft radial glow (used for the background blobs).
pub fn glow(p: &Painter, center: Pos2, radius: f32, color: Color32) {
    let rings = 14usize;
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: center, uv: egui::epaint::WHITE_UV, color });
    let seg = 36usize;
    for ring in 1..=rings {
        let t = ring as f32 / rings as f32;
        let fall = (1.0 - t).powf(2.2);
        let col = Color32::from_rgba_premultiplied(
            (color.r() as f32 * fall) as u8,
            (color.g() as f32 * fall) as u8,
            (color.b() as f32 * fall) as u8,
            (color.a() as f32 * fall) as u8,
        );
        for i in 0..seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            mesh.vertices.push(Vertex { pos: pos2(center.x + radius * t * a.cos(), center.y + radius * t * a.sin()), uv: egui::epaint::WHITE_UV, color: col });
        }
    }
    let seg_u = seg as u32;
    for i in 0..seg_u {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % seg_u]);
    }
    for ring in 1..rings as u32 {
        let base = 1 + (ring - 1) * seg_u;
        let next = base + seg_u;
        for i in 0..seg_u {
            let (a, b) = (base + i, base + (i + 1) % seg_u);
            let (c, d) = (next + i, next + (i + 1) % seg_u);
            mesh.indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn shadow(p: &Painter, rect: Rect, r: f32, offset: [i8; 2], blur: u8, color: Color32) {
    p.add(Shadow { offset, blur, spread: 0, color }.as_shape(rect, r.round() as u8));
}

/// `--raise` / `--raise-sm`: dark shadow bottom-right, faint light shadow top-left.
pub fn raise(p: &Painter, rect: Rect, r: f32, small: bool) {
    if small {
        shadow(p, rect, r, [5, 5], 11, rgba(3, 4, 12, 0.55));
        shadow(p, rect, r, [-4, -4], 9, rgba(128, 138, 255, 0.055));
    } else {
        shadow(p, rect, r, [9, 9], 20, rgba(3, 4, 12, 0.62));
        shadow(p, rect, r, [-7, -7], 16, rgba(128, 138, 255, 0.065));
    }
}

/// `--sink` (inset): approximated with soft bands along the inside edges.
pub fn sink(p: &Painter, rect: Rect, r: f32, fill: Color32) {
    p.rect_filled(rect, r.round() as u8, fill);
    let depth = (rect.height().min(rect.width()) * 0.3).clamp(4.0, 9.0);
    let inner = p.with_clip_rect(rect);
    let dark = rgba(3, 4, 12, 0.62);
    let light = rgba(128, 138, 255, 0.06);
    let band = |a: Rect, from: Color32, horizontal: bool, reverse: bool| {
        let (c0, c1) = if reverse { (Color32::TRANSPARENT, from) } else { (from, Color32::TRANSPARENT) };
        let mut m = Mesh::default();
        let (p0, p1, p2, p3) = (a.left_top(), a.right_top(), a.right_bottom(), a.left_bottom());
        let cols = if horizontal { [c0, c0, c1, c1] } else { [c0, c1, c1, c0] };
        for (pt, col) in [p0, p1, p2, p3].into_iter().zip(cols) {
            m.vertices.push(Vertex { pos: pt, uv: egui::epaint::WHITE_UV, color: col });
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        inner.add(Shape::mesh(m));
    };
    let rr = r.min(rect.width() / 2.0);
    // top and left (dark), bottom and right (light)
    band(Rect::from_min_max(pos2(rect.left() + rr * 0.6, rect.top()), pos2(rect.right() - rr * 0.6, rect.top() + depth)), dark, true, false);
    band(Rect::from_min_max(pos2(rect.left(), rect.top() + rr * 0.6), pos2(rect.left() + depth, rect.bottom() - rr * 0.6)), dark, false, false);
    band(Rect::from_min_max(pos2(rect.left() + rr * 0.6, rect.bottom() - depth), pos2(rect.right() - rr * 0.6, rect.bottom())), light, true, true);
    band(Rect::from_min_max(pos2(rect.right() - depth, rect.top() + rr * 0.6), pos2(rect.right(), rect.bottom() - rr * 0.6)), light, false, true);
}

/// `.glass` panel: translucent gradient, 1px border, soft drop shadow and a top highlight.
pub fn glass(p: &Painter, rect: Rect, r: f32) {
    p.add(glass_shape(rect, r));
}

/// The glass panel as one shape, so it can be reserved (`Shape::Noop`) before the content size is known.
pub fn glass_shape(rect: Rect, r: f32) -> Shape {
    let mut v = vec![Shape::from(Shadow { offset: [0, 18], blur: 34, spread: 0, color: rgba(0, 0, 0, 0.5) }.as_shape(rect.shrink(20.0).intersect(rect), r.round() as u8))];
    if let Some(g) = gradient_shape(rect, r, 145.0, &[(0.0, white(0.085)), (1.0, white(0.028))]) {
        v.push(g);
    }
    v.push(Shape::rect_stroke(rect, r.round() as u8, Stroke::new(1.0, white(0.13)), StrokeKind::Inside));
    let hl = Rect::from_min_max(pos2(rect.left() + r, rect.top() + 1.0), pos2(rect.right() - r, rect.top() + 2.0));
    v.push(Shape::rect_filled(hl, CornerRadius::ZERO, white(0.12)));
    Shape::Vec(v)
}

/// Window background: base colour, two radial washes and three slowly drifting blobs.
pub fn background(p: &Painter, rect: Rect, t: f32) {
    p.rect_filled(rect, 0.0, SLATE0);
    glow(p, pos2(rect.left() + rect.width() * 0.12, rect.top() - 40.0), 820.0, rgba(0x1c, 0x21, 0x50, 0.9));
    glow(p, pos2(rect.right(), rect.bottom() + 40.0), 760.0, rgba(0x0f, 0x3a, 0x44, 0.9));
    let drift = |period: f32, phase: f32| ((t / period + phase) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
    glow(p, pos2(rect.left() + 120.0 + 260.0 * drift(42.0, 0.0), rect.top() + 80.0 + 190.0 * drift(42.0, 0.0)), 380.0, rgba(0x6a, 0x4c, 0xf2, 0.42));
    glow(p, pos2(rect.right() - 80.0 - 300.0 * drift(52.0, 0.3), rect.bottom() - 60.0 - 120.0 * drift(52.0, 0.3)), 360.0, rgba(0x14, 0xb8, 0xa6, 0.26));
    glow(p, pos2(rect.left() + rect.width() * 0.74 - 220.0 * drift(60.0, 0.6), rect.top() - 10.0 + 160.0 * drift(60.0, 0.6)), 260.0, rgba(0xff, 0x8a, 0x4c, 0.15));
}
