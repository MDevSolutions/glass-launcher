//! Visual language of the launcher (colours, fonts, glass / neumorphic painting helpers).
use egui::epaint::{Mesh, Shadow, Vertex};
use egui::{pos2, vec2, Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::sync::{Arc, Mutex};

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

/// Pack descriptions, server messages and world names can be Chinese, Japanese or Korean. Such fonts are big, so the
/// system's own one is added only when the first such text arrives.
pub fn cover_glyphs(ctx: &egui::Context, v: &serde_json::Value) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static HAVE: AtomicU8 = AtomicU8::new(0);
    fn scan(v: &serde_json::Value) -> u8 {
        match v {
            serde_json::Value::String(s) if !s.is_ascii() => s.chars().fold(0, |a, c| a | match c as u32 { 0x1100..=0x11ff | 0xac00..=0xd7af => 2, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef => 1, _ => 0 }),
            serde_json::Value::Array(a) => a.iter().fold(0, |x, i| x | scan(i)),
            serde_json::Value::Object(o) => o.values().fold(0, |x, i| x | scan(i)),
            _ => 0,
        }
    }
    let need = scan(v) & !HAVE.load(Ordering::Relaxed);
    if need == 0 {
        return;
    }
    HAVE.fetch_or(need, Ordering::Relaxed);
    for (bit, files) in [(1u8, &["msyh.ttc", "YuGothM.ttc", "msgothic.ttc", "simsun.ttc"][..]), (2, &["malgun.ttf"][..])] {
        if need & bit == 0 {
            continue;
        }
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let dirs = [std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")), Some("/System/Library/Fonts".into()), Some("/usr/share/fonts/opentype/noto".into())];
            let names = files.iter().copied().chain(["PingFang.ttc", "Hiragino Sans GB.ttc", "NotoSansCJK-Regular.ttc"]);
            let paths: Vec<_> = names.flat_map(|n| dirs.iter().flatten().map(move |d| d.join(n))).collect();
            let Some(bytes) = paths.iter().find_map(|p| std::fs::read(p).ok()) else { return };
            let families = [FontFamily::Proportional, FontFamily::Monospace, FontFamily::Name("ManropeBold".into()), FontFamily::Name("Bricolage".into())]
                .map(|family| egui::epaint::text::InsertFontFamily { family, priority: egui::epaint::text::FontPriority::Lowest })
                .to_vec();
            ctx.add_font(egui::epaint::text::FontInsert::new(&format!("system-{bit}"), FontData::from_owned(bytes), families));
            ctx.request_repaint();
        });
    }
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

// ------------------------------------------------------------------ geometry

/// Colour at `t` (0..1) along a two-stop gradient.
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Points of a rounded rectangle outline (clockwise) with their outward normals, `seg` segments per corner.
fn outline_n(rect: Rect, r: f32, seg: usize) -> Vec<(Pos2, Vec2)> {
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
            let n = vec2(a.cos(), a.sin());
            pts.push((c + n * r, n));
        }
    }
    pts
}

/// Points of a rounded rectangle outline (clockwise), `seg` segments per corner.
pub fn rounded_outline(rect: Rect, r: f32, seg: usize) -> Vec<Pos2> {
    outline_n(rect, r, seg).into_iter().map(|p| p.0).collect()
}

/// Corner smoothness that matches the radius (small controls need few vertices).
fn segs(r: f32) -> usize {
    ((r * 0.7).ceil() as usize).clamp(3, 12)
}

fn vert(pos: Pos2, color: Color32) -> Vertex {
    Vertex { pos, uv: egui::epaint::WHITE_UV, color }
}

/// Concentric rings following a rounded rectangle at the given insets (negative = outside). `at(pos, normal, ring)`
/// supplies the vertices; with `fill` the innermost ring is closed. This is what makes every edge anti-aliased.
fn rings(rect: Rect, r: f32, insets: &[f32], fill: bool, texture: egui::TextureId, at: impl Fn(Pos2, Vec2, usize) -> Vertex) -> Shape {
    let max_inset = (rect.width().min(rect.height()) / 2.0 - 0.5).max(0.0);
    let seg = segs(r);
    let n = (4 * (seg + 1)) as u32;
    let mut m = Mesh::with_texture(texture);
    for (ring, inset) in insets.iter().enumerate() {
        let i = inset.min(max_inset);
        for (p, nrm) in outline_n(rect.shrink(i), (r - i).max(0.0), seg) {
            m.vertices.push(at(p, nrm, ring));
        }
    }
    for ring in 1..insets.len() as u32 {
        let (a, b) = ((ring - 1) * n, ring * n);
        for i in 0..n {
            let j = (i + 1) % n;
            m.indices.extend_from_slice(&[a + i, a + j, b + i, a + j, b + j, b + i]);
        }
    }
    if fill {
        let base = (insets.len() as u32 - 1) * n;
        for i in 1..n - 1 {
            m.indices.extend_from_slice(&[base, base + i, base + i + 1]);
        }
    }
    Shape::mesh(m)
}

// ------------------------------------------------------------------ gradients and shadows

/// Linear gradient over a rounded rectangle. `angle_deg` follows CSS (180 = top→bottom, 90 = left→right, 145 = diagonal).
pub fn gradient_rrect(p: &Painter, rect: Rect, r: f32, angle_deg: f32, stops: &[(f32, Color32)]) {
    if let Some(s) = gradient_shape(rect, r, angle_deg, stops) {
        p.add(s);
    }
}

/// The shape is cut along the gradient stops, so any number of stops at any angle is exact, and its border is feathered.
pub fn gradient_shape(rect: Rect, r: f32, angle_deg: f32, stops: &[(f32, Color32)]) -> Option<Shape> {
    if rect.width() < 1.0 || rect.height() < 1.0 || stops.is_empty() {
        return None;
    }
    let a = angle_deg.to_radians();
    let dir = vec2(a.sin(), -a.cos());
    let half = ((rect.width() * dir.x.abs() + rect.height() * dir.y.abs()) / 2.0).max(0.001);
    let center = rect.center();
    let t_of = |pt: Pos2| (pt - center).dot(dir) / (2.0 * half) + 0.5;
    let color_at = |t: f32| -> Color32 {
        let mut prev = stops[0];
        for s in stops {
            if t <= s.0 {
                return lerp_color(prev.1, s.1, (t - prev.0) / (s.0 - prev.0).max(0.0001));
            }
            prev = *s;
        }
        stops[stops.len() - 1].1
    };
    let base = outline_n(rect.shrink(0.5), (r - 0.5).max(0.0), segs(r));
    // the outline with an extra point wherever it crosses a stop
    let mut pts: Vec<(Pos2, Vec2, f32)> = Vec::with_capacity(base.len() + stops.len() * 2);
    for i in 0..base.len() {
        let ((p0, n0), (p1, n1)) = (base[i], base[(i + 1) % base.len()]);
        let (t0, t1) = (t_of(p0), t_of(p1));
        pts.push((p0, n0, t0));
        let mut cuts: Vec<f32> = stops.iter().map(|s| s.0).filter(|s| (*s - t0) * (*s - t1) < 0.0).map(|s| (s - t0) / (t1 - t0)).collect();
        cuts.sort_by(f32::total_cmp);
        for k in cuts {
            pts.push((p0 + (p1 - p0) * k, if k < 0.5 { n0 } else { n1 }, t0 + (t1 - t0) * k));
        }
    }
    let mut m = Mesh::default();
    let n = pts.len() as u32;
    for (p, _, t) in &pts {
        m.vertices.push(vert(*p, color_at(*t)));
    }
    for (p, nrm, _) in &pts {
        m.vertices.push(vert(*p + *nrm, Color32::TRANSPARENT));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.indices.extend_from_slice(&[i, j, n + i, j, n + j, n + i]);
    }
    let mut edges = vec![f32::NEG_INFINITY];
    edges.extend(stops.iter().map(|s| s.0).filter(|s| *s > 0.0 && *s < 1.0));
    edges.push(f32::INFINITY);
    for w in edges.windows(2) {
        let poly: Vec<u32> = (0..n).filter(|i| (w[0] - 1e-4..=w[1] + 1e-4).contains(&pts[*i as usize].2)).collect();
        for k in 1..poly.len().saturating_sub(1) {
            m.indices.extend_from_slice(&[poly[0], poly[k], poly[k + 1]]);
        }
    }
    Some(Shape::mesh(m))
}

fn shadow(p: &Painter, rect: Rect, r: f32, offset: [i8; 2], blur: u8, color: Color32) {
    p.add(Shadow { offset, blur, spread: 0, color }.as_shape(rect, r.round() as u8));
}

/// Soft shadow under an opaque raised element.
pub fn raise(p: &Painter, rect: Rect, r: f32, small: bool) {
    if small {
        shadow(p, rect, r, [0, 3], 10, rgba(2, 3, 12, 0.32));
    } else {
        shadow(p, rect, r, [0, 8], 24, rgba(2, 3, 12, 0.38));
    }
}

/// A well pressed into the glass: darker, still translucent, shaded from above. Dark `fill`s only mark the element as a
/// well; a vivid one (a pressed primary button) is painted as given.
pub fn sink(p: &Painter, rect: Rect, r: f32, fill: Color32) {
    let vivid = fill.r().max(fill.g()).max(fill.b()) > 0x60;
    let fill = if vivid { fill } else { rgba(5, 7, 20, 0.46) };
    p.rect_filled(rect, r.round() as u8, fill);
    let depth = (rect.height().min(rect.width()) * 0.25).clamp(2.0, 6.0);
    p.add(rings(rect, r, &[0.0, depth], false, egui::TextureId::default(), |pt, n, ring| {
        vert(pt, if ring == 0 { rgba(0, 0, 8, 0.34 * (-n.y).max(0.0)) } else { Color32::TRANSPARENT })
    }));
    p.add(rings(rect, r, &[-0.5, 0.25, 0.75, 1.5], false, egui::TextureId::default(), |pt, n, ring| {
        vert(pt, if ring == 1 || ring == 2 { white(0.055 + 0.085 * n.y.max(0.0)) } else { Color32::TRANSPARENT })
    }));
}

// ------------------------------------------------------------------ glass

/// The window background is baked once into two textures: the picture itself and its frosted (blurred, more saturated)
/// version. Glass panels are cut out of the frosted one at their own screen position and bend it along the edge, so they
/// behave like real frosted glass on every renderer, and an idle window does not have to be redrawn.
struct Backdrop {
    sharp: egui::TextureHandle,
    frost: egui::TextureHandle,
    screen: Rect,
}
static BACKDROP: Mutex<Option<Backdrop>> = Mutex::new(None);

const BG_W: usize = 768;
const BG_H: usize = 480;

type Px = [f32; 3];

fn bg_pixel(u: f32, v: f32) -> Px {
    let x = u * 1.6;
    let mut c: Px = [0.036 + 0.010 * v, 0.043 + 0.022 * v, 0.098 + 0.030 * v];
    let mut add = |col: Px, k: f32| {
        for i in 0..3 {
            c[i] += (1.0 - c[i]) * col[i] * k;
        }
    };
    let orb = |cx: f32, cy: f32, r: f32| (-((x - cx).powi(2) + (v - cy).powi(2)) / (r * r)).exp();
    add([0.40, 0.27, 0.98], 0.60 * orb(0.10, 0.02, 0.52));
    add([0.13, 0.36, 0.98], 0.34 * orb(0.95, -0.12, 0.50));
    add([0.06, 0.70, 0.66], 0.46 * orb(1.55, 1.05, 0.58));
    add([0.72, 0.24, 0.86], 0.22 * orb(0.62, 1.10, 0.42));
    add([1.00, 0.52, 0.30], 0.13 * orb(1.38, 0.10, 0.24));
    // two aurora ribbons: a crisp lower edge with light fading upwards – this is what the glass visibly blurs
    let mut ribbon = |base: f32, amp: f32, phase: f32, k: f32, a: Px, b: Px| {
        let y = base + amp * (x * 2.3 + phase).sin() + amp * 0.35 * (x * 5.3 + phase * 1.7).sin();
        let d = y - v; // > 0 above the edge
        let i = if d > 0.0 { (-d / 0.17).exp() } else { (-(d / 0.018).powi(2)).exp() };
        let m = (x / 1.6).clamp(0.0, 1.0);
        let edge = 0.55 + 0.45 * (x * 3.1 + phase).cos();
        add([a[0] + (b[0] - a[0]) * m, a[1] + (b[1] - a[1]) * m, a[2] + (b[2] - a[2]) * m], k * i * edge);
    };
    ribbon(0.40, 0.10, 0.4, 0.26, [0.50, 0.34, 1.0], [0.20, 0.82, 0.90]);
    ribbon(0.80, 0.08, 2.6, 0.22, [0.30, 0.42, 1.0], [0.16, 0.86, 0.72]);
    c
}

/// One box-blur pass along rows; the result is transposed, so calling it twice blurs both directions.
fn blur_pass(src: &[Px], w: usize, h: usize, rad: usize) -> Vec<Px> {
    let mut out = vec![[0.0; 3]; w * h];
    let k = 1.0 / (2 * rad + 1) as f32;
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let at = |i: isize| row[i.clamp(0, w as isize - 1) as usize];
        let mut sum = [0.0f32; 3];
        for i in -(rad as isize)..=rad as isize {
            for (s, c) in sum.iter_mut().zip(at(i)) {
                *s += c;
            }
        }
        for x in 0..w {
            out[x * h + y] = sum.map(|c| c * k);
            let (inn, gone) = (at(x as isize + rad as isize + 1), at(x as isize - rad as isize));
            for i in 0..3 {
                sum[i] += inn[i] - gone[i];
            }
        }
    }
    out
}

/// To 8 bits with a little noise: hides gradient banding and gives the glass its fine grain.
fn to_image(px: &[Px], w: usize, h: usize, grain: f32) -> egui::ColorImage {
    let mut seed = 0x9E37_79B9u32;
    let data = px
        .iter()
        .map(|c| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let n = (seed as f32 / u32::MAX as f32 - 0.5) * grain;
            let q = |v: f32| (v * 255.0 + n + 0.5).clamp(0.0, 255.0) as u8;
            Color32::from_rgb(q(c[0]), q(c[1]), q(c[2]))
        })
        .collect();
    egui::ColorImage::new([w, h], data)
}

fn bake(ctx: &egui::Context, screen: Rect) -> Backdrop {
    let mut px = Vec::with_capacity(BG_W * BG_H);
    for y in 0..BG_H {
        for x in 0..BG_W {
            px.push(bg_pixel((x as f32 + 0.5) / BG_W as f32, (y as f32 + 0.5) / BG_H as f32));
        }
    }
    let sharp = ctx.load_texture("glass-bg", to_image(&px, BG_W, BG_H, 2.0), egui::TextureOptions::LINEAR);
    let mut f = px;
    for _ in 0..3 {
        f = blur_pass(&f, BG_W, BG_H, 20);
        f = blur_pass(&f, BG_H, BG_W, 20);
    }
    for c in &mut f {
        let l = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
        *c = c.map(|v| ((l + (v - l) * 1.25) * 0.86 + 0.040).clamp(0.0, 1.0));
    }
    let frost = ctx.load_texture("glass-frost", to_image(&f, BG_W, BG_H, 3.0), egui::TextureOptions::LINEAR);
    Backdrop { sharp, frost, screen }
}

/// Paints the window background (and remembers where it is, for the glass panels).
pub fn background(p: &Painter, rect: Rect) {
    let mut slot = BACKDROP.lock().unwrap();
    let b = slot.get_or_insert_with(|| bake(p.ctx(), rect));
    b.screen = rect;
    p.image(b.sharp.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

/// Light catching the edge of the glass: strongest at the top left, a weaker reflection at the bottom right.
fn rim_shape(rect: Rect, r: f32, k: f32) -> Shape {
    let light = vec2(-0.55, -0.835);
    rings(rect, r, &[-0.5, 0.25, 0.85, 1.6], false, egui::TextureId::default(), move |pt, n, ring| {
        let d = n.dot(light);
        let a = 0.09 + 0.36 * d.max(0.0).powi(2) + 0.13 * (-d).max(0.0).powi(2);
        vert(pt, if ring == 1 || ring == 2 { white(a * k) } else { Color32::TRANSPARENT })
    })
}
pub fn rim(p: &Painter, rect: Rect, r: f32, k: f32) {
    p.add(rim_shape(rect, r, k));
}

/// Frosted backdrop inside a rounded rectangle, refracted along the edge. `level` darkens it (1 = as is).
fn frost_shape(rect: Rect, r: f32, level: f32) -> Shape {
    let slot = BACKDROP.lock().unwrap();
    let Some(b) = slot.as_ref() else {
        return Shape::rect_filled(rect, r.round() as u8, Color32::from_rgb(0x16, 0x19, 0x33));
    };
    const LENS: f32 = 16.0;
    let insets = [-0.5, 0.5, 3.0, 7.0, 11.0, LENS];
    let screen = b.screen;
    let g = (level * 255.0).round() as u8;
    rings(rect, r, &insets, true, b.frost.id(), move |pt, n, ring| {
        let bend = 34.0 * (1.0 - insets[ring].max(0.0) / LENS).powi(2);
        let s = pt + n * bend;
        let uv = pos2(((s.x - screen.left()) / screen.width().max(1.0)).clamp(0.0, 1.0), ((s.y - screen.top()) / screen.height().max(1.0)).clamp(0.0, 1.0));
        Vertex { pos: pt, uv, color: if ring == 0 { Color32::TRANSPARENT } else { Color32::from_rgb(g, g, g) } }
    })
}

/// Glass panel: frosted backdrop, a sheen from the top left, a lit rim and a soft drop shadow.
pub fn glass(p: &Painter, rect: Rect, r: f32) {
    p.add(glass_shape(rect, r));
}

/// The glass panel as one shape, so it can be reserved (`Shape::Noop`) before the content size is known.
pub fn glass_shape(rect: Rect, r: f32) -> Shape {
    let mut v = vec![Shape::from(Shadow { offset: [0, 10], blur: 28, spread: 0, color: rgba(2, 3, 14, 0.34) }.as_shape(rect, r.round() as u8)), frost_shape(rect, r, 1.0)];
    v.extend(gradient_shape(rect, r, 150.0, &[(0.0, white(0.075)), (0.45, white(0.022)), (1.0, white(0.010))]));
    v.push(rim_shape(rect, r, 1.0));
    Shape::Vec(v)
}

/// Glass for things that float above content (menus, dialogs, toasts): denser, with a deeper shadow. Nothing shows through.
pub fn float_shape(rect: Rect, r: f32) -> Shape {
    let mut v = vec![Shape::from(Shadow { offset: [0, 18], blur: 48, spread: 0, color: rgba(1, 2, 10, 0.60) }.as_shape(rect, r.round() as u8)), frost_shape(rect, r, 0.66)];
    v.extend(gradient_shape(rect, r, 150.0, &[(0.0, white(0.085)), (0.5, white(0.035)), (1.0, white(0.025))]));
    v.push(rim_shape(rect, r, 1.1));
    Shape::Vec(v)
}

/// A clear glass chip lying on a panel (buttons, active tabs, icon plates).
pub fn plate(p: &Painter, rect: Rect, r: f32, hover: bool) {
    let (a, b) = if hover { (0.21, 0.11) } else { (0.135, 0.055) };
    gradient_rrect(p, rect, r, 160.0, &[(0.0, white(a)), (1.0, white(b))]);
    rim(p, rect, r, 0.85);
}