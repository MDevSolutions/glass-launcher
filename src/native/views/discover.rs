//! Discover: search CurseForge / Modrinth, pick a version, install a modpack or add content to an instance.
use egui::Color32;
use egui::{pos2, vec2, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{hsl, GlassApp, View};
use super::common::*;
use super::page_head;

#[derive(Default)]
pub struct Detail {
    pub card: Value,
    pub versions: Option<Vec<Value>>,
    pub loading: bool,
    pub error: String,
    pub inst: String,
    pub mc: String,
    pub ver: String,
    pub name: String,
    pub req: u64,
}

#[derive(Default)]
pub struct DiscState {
    pub init: bool,
    pub source: String,
    pub kind: String,
    pub query: String,
    pub sort: String,
    pub results: Vec<Value>,
    pub total: i64,
    pub loading: bool,
    pub error: String,
    pub req: u64,
    pub key: String,
    pub typed_at: Option<std::time::Instant>,
    pub detail: Option<Detail>,
}

const KINDS: [(&str, &str); 4] = [("modpack", "Modpacks"), ("mod", "Mods"), ("shader", "Shaders"), ("resourcepack", "Resource packs")];

/// `Intl.NumberFormat(compact, maxFractionDigits 1)` for en-GB / pl-PL.
pub fn compact(n: i64, pl: bool) -> String {
    let (div, unit): (f64, &str) = if n >= 1_000_000_000 {
        (1e9, if pl { " mld" } else { "bn" })
    } else if n >= 1_000_000 {
        (1e6, if pl { " mln" } else { "m" })
    } else if n >= 1_000 {
        (1e3, if pl { " tys." } else { "k" })
    } else {
        return n.to_string();
    };
    let v = (n as f64 / div * 10.0).round() / 10.0;
    let mut s = if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v:.1}") };
    if pl {
        s = s.replace('.', ",");
    }
    format!("{s}{unit}")
}

fn loader_name(l: &str) -> String {
    match l.to_lowercase().as_str() {
        "forge" => "Forge".into(),
        "neoforge" => "NeoForge".into(),
        "fabric" => "Fabric".into(),
        "quilt" => "Quilt".into(),
        _ => l.to_string(),
    }
}

fn cmp_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let pa: Vec<u32> = a.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let pb: Vec<u32> = b.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    pb.cmp(&pa)
}

fn search(app: &mut GlassApp, reset: bool) {
    let d = &mut app.views.disc;
    d.req += 1;
    d.key = format!("{}|{}|{}|{}", d.source, d.kind, d.query.trim(), d.sort);
    if reset {
        d.results.clear();
        d.total = 0;
    }
    d.error.clear();
    if d.source == "curseforge" && s(&app.sh.config, "curseforgeApiKey").is_empty() && !d.query.contains("modrinth.com") {
        d.loading = false;
        return;
    }
    d.loading = true;
    let arg = json!({"source": d.source, "kind": d.kind, "query": d.query.trim(), "offset": if reset { 0 } else { d.results.len() }, "limit": 24, "sort": d.sort, "mc": "", "loader": ""});
    let key = format!("disc_search:{}:{}", d.req, reset as u8);
    app.sh.call(&key, "discover:search", arg);
}

fn open_detail(app: &mut GlassApp, card: Value, version: Option<String>) {
    let d = &mut app.views.disc;
    let is_pack = s(&card, "kind") == "modpack";
    let inst = if is_pack {
        String::new()
    } else {
        app.sh.instances.iter().find(|i| s(&card, "kind") != "mod" || i.get("loader").map(|l| l.is_object()).unwrap_or(false)).map(|i| s(i, "id").to_string()).unwrap_or_default()
    };
    let name = s(&card, "name").to_string();
    d.detail = Some(Detail { card, loading: true, inst, name, ver: version.unwrap_or_default(), ..Default::default() });
    load_versions(app);
}

fn load_versions(app: &mut GlassApp) {
    let insts = app.sh.instances.clone();
    let Some(dt) = app.views.disc.detail.as_mut() else { return };
    dt.req += 1;
    dt.loading = true;
    dt.versions = None;
    dt.error.clear();
    let mut arg = json!({"source": s(&dt.card, "source"), "kind": s(&dt.card, "kind"), "projectId": s(&dt.card, "id")});
    if s(&dt.card, "kind") != "modpack" {
        if let Some(i) = insts.iter().find(|i| s(i, "id") == dt.inst) {
            arg["mc"] = json!(s(i, "mcVersion"));
            if s(&dt.card, "kind") == "mod" {
                if let Some(l) = i.get("loader").filter(|l| l.is_object()) {
                    arg["loader"] = json!(s(l, "type"));
                }
            }
        }
    }
    let key = format!("disc_ver:{}", dt.req);
    app.sh.call(&key, "discover:versions", arg);
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("").to_string();
    let mut parts = key.split(':');
    let kind = parts.next().unwrap_or("");
    let req: u64 = parts.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    match kind {
        "disc_search" => {
            let reset = parts.next() == Some("1");
            let d = &mut app.views.disc;
            if req != d.req {
                return;
            }
            d.loading = false;
            if !ok {
                d.error = if err.is_empty() { "Could not load the list.".into() } else { err };
            } else if s(&v["data"], "type") == "link" {
                d.key.clear();
                let card = v["data"]["card"].clone();
                let ver = v["data"]["version"].as_str().map(String::from);
                open_detail(app, card, ver);
            } else {
                let list = v["data"]["results"].as_array().cloned().unwrap_or_default();
                if reset {
                    d.results = list;
                } else {
                    d.results.extend(list);
                }
                d.total = n(&v["data"], "total");
            }
        }
        "disc_ver" => {
            let Some(dt) = app.views.disc.detail.as_mut() else { return };
            if req != dt.req {
                return;
            }
            dt.loading = false;
            if !ok {
                dt.error = err;
                return;
            }
            let list = v["data"].as_array().cloned().unwrap_or_default();
            let is_pack = s(&dt.card, "kind") == "modpack";
            let pre = list.iter().find(|x| s(x, "id") == dt.ver).cloned();
            if is_pack {
                let first = pre.or_else(|| list.first().cloned());
                if let Some(f) = first {
                    let mut mcs: Vec<String> = f["mcVersions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                    mcs.sort_by(|a, b| cmp_versions(a, b));
                    dt.mc = mcs.first().cloned().unwrap_or_else(|| "other".into());
                    dt.ver = s(&f, "id").to_string();
                }
            } else {
                let pick = pre.or_else(|| list.iter().find(|x| s(x, "release") == "Release").cloned()).or_else(|| list.first().cloned());
                dt.ver = pick.map(|p| s(&p, "id").to_string()).unwrap_or_default();
            }
            dt.versions = Some(list);
        }
        "disc_inst" => {
            if !ok {
                app.sh.toast(err.replace("LOCAL_CHANGES: ", ""), "error");
                return;
            }
            let failures = v["data"]["failures"].as_array().map(|a| a.len()).unwrap_or(0);
            if let Some(name) = v["data"]["instance"]["name"].as_str() {
                let msg = if failures > 0 { format!("Installed “{name}”, but {failures} file(s) need to be downloaded manually (see the Console).") } else { format!("Done! “{name}” is waiting in your library.") };
                app.sh.toast(msg, if failures > 0 { "warn" } else { "ok" });
                app.sh.goto = Some(View::Library);
            } else {
                app.sh.toast(if failures > 0 { "Added, but some files could not be downloaded (see the Console)." } else { "Added to the instance." }, if failures > 0 { "warn" } else { "ok" });
                app.views.disc.key.clear();
            }
        }
        _ => {}
    }
}

fn logo(app: &mut GlassApp, ui: &mut Ui, rect: Rect, url: &str, name: &str) {
    // `.pcard .logo`: 64px box, padding 4, radius 10, sunken gradient; inner 8px radius placeholder gradient
    gradient_rrect(ui.painter(), rect, 10.0, 145.0, &[(0.0, Color32::from_rgb(0x12, 0x15, 0x2b)), (1.0, Color32::from_rgb(0x1a, 0x1e, 0x3b))]);
    let inner = rect.shrink(4.0);
    gradient_rrect(ui.painter(), inner, 8.0, 135.0, &[(0.0, Color32::from_rgb(0x5a, 0x43, 0xd6)), (1.0, Color32::from_rgb(0x1f, 0xa8, 0x9a))]);
    let g = ui.painter().layout_no_wrap(name.trim().chars().next().unwrap_or('?').to_uppercase().to_string(), heading(24.0), Color32::WHITE);
    ui.painter().galley(inner.center() - g.size() / 2.0, g, Color32::WHITE);
    if !url.is_empty() {
        app.sh.image(ui, url, inner, 8.0, false);
    }
}

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    if !app.views.disc.init {
        let has_key = !s(&app.sh.config, "curseforgeApiKey").is_empty();
        let d = &mut app.views.disc;
        d.init = true;
        d.source = if has_key { "curseforge".into() } else { "modrinth".into() };
        d.kind = "modpack".into();
        d.sort = "popular".into();
    }
    page_head(ui, "Discover", "Ready-made modpacks, mods, shaders and resource packs from CurseForge and Modrinth.", |_| {});
    let mut changed = false;
    {
        let w = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(w, 49.0), Sense::hover());
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let kinds: Vec<(&str, String)> = KINDS.iter().map(|(k, l)| (*k, l.to_string())).collect();
        changed |= segmented(&mut l, &kinds, &mut app.views.disc.kind, true);
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let src = vec![("curseforge", "CurseForge".to_string()), ("modrinth", "Modrinth".to_string())];
        changed |= segmented(&mut r, &src, &mut app.views.disc.source, false);
    }
    ui.add_space(14.0 - ui.spacing().item_spacing.y);
    let mut enter = false;
    panel(ui, 16.0, |ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.horizontal(|ui| {
            let ph = if app.views.disc.kind == "modpack" { "Search modpacks or paste a CurseForge / Modrinth link…" } else { "Search… (or paste a link)" };
            let w = ui.available_width() - 230.0 - 14.0;
            let r = field_ex(ui, &mut app.views.disc.query, ph, w, false, Some("search"));
            if r.changed() {
                app.views.disc.typed_at = Some(std::time::Instant::now());
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                enter = true;
            }
            let items = [("popular", "Popular".to_string()), ("downloads", "Most downloaded".to_string()), ("updated", "Recently updated".to_string())];
            changed |= dropdown(ui, "disc_sort", &items, &mut app.views.disc.sort, 230.0);
        });
    });
    ui.add_space(18.0 - ui.spacing().item_spacing.y);
    if let Some(t) = app.views.disc.typed_at {
        let q = app.views.disc.query.clone();
        let url = q.contains("curseforge.com") || q.contains("modrinth.com") || q.starts_with("http");
        if t.elapsed().as_millis() > 380 && !url {
            app.views.disc.typed_at = None;
            changed = true;
        } else if url && t.elapsed().as_millis() > 100 {
            app.views.disc.typed_at = None;
            enter = true;
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    let key = format!("{}|{}|{}|{}", app.views.disc.source, app.views.disc.kind, app.views.disc.query.trim(), app.views.disc.sort);
    if changed || enter || app.views.disc.key != key && !app.views.disc.loading && app.views.disc.error.is_empty() {
        search(app, true);
    }
    // results
    let d_error = app.views.disc.error.clone();
    if app.views.disc.source == "curseforge" && s(&app.sh.config, "curseforgeApiKey").is_empty() {
        let mut to_mr = false;
        let mut to_set = false;
        panel(ui, 18.0, |ui| {
            text_wrap(ui, "CurseForge needs a free API key. Add it in Settings or switch to Modrinth, which works without a key.", 13.5, TEXT);
            ui.horizontal(|ui| {
                to_mr = btn("Use Modrinth").show(ui).clicked();
                to_set = btn("Settings").primary().show(ui).clicked();
            });
        });
        if to_mr {
            app.views.disc.source = "modrinth".into();
        }
        if to_set {
            app.views.settings_tab = "sources".into();
            app.sh.goto = Some(View::Settings);
        }
    } else if !d_error.is_empty() {
        panel(ui, 18.0, |ui| {
            text_wrap(ui, d_error, 13.5, Color32Ext::danger());
            if btn("Try again").show(ui).clicked() {
                app.views.disc.error.clear();
                app.views.disc.key.clear();
            }
        });
    } else if app.views.disc.loading && app.views.disc.results.is_empty() {
        text(ui, "Loading…", 14.0, MUTED);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    } else if app.views.disc.results.is_empty() {
        panel(ui, 30.0, |ui| {
            ui.vertical_centered(|ui| {
                h2(ui, "Nothing found", 18.0);
                text(ui, "Try a different phrase or switch the source.", 13.5, MUTED);
            });
        });
    } else {
        grid(app, ui);
    }
    if std::env::var("GLASS_OPEN_FIRST").is_ok() && app.views.disc.detail.is_none() && !app.views.disc.results.is_empty() && !app.views.disc.loading && app.views.disc.req < 50 {
        app.views.disc.req = 99;
        let c = app.views.disc.results[0].clone();
        open_detail(app, c, None);
    }
    detail(app, ui.ctx());
}

struct Color32Ext;
impl Color32Ext {
    fn danger() -> egui::Color32 {
        egui::Color32::from_rgb(0xff, 0x9f, 0xb0)
    }
}

fn grid(app: &mut GlassApp, ui: &mut Ui) {
    let results = app.views.disc.results.clone();
    let pl = app.sh.lang_pl();
    let width = ui.available_width();
    let gap = 16.0;
    // `repeat(auto-fill, minmax(330px, 1fr))`
    let cols = ((width + gap) / (330.0 + gap)).floor().max(1.0) as usize;
    let cw = (width - gap * (cols as f32 - 1.0)) / cols as f32;
    let top = ui.cursor().top();
    let left = ui.max_rect().left();
    let ch = 157.9;
    let mut clicked: Option<Value> = None;
    for (i, c) in results.iter().enumerate() {
        let (col, row) = (i % cols, i / cols);
        let rect = Rect::from_min_size(pos2(left + col as f32 * (cw + gap), top + row as f32 * (ch + gap)), vec2(cw, ch));
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let resp = ui.interact(rect, ui.id().with(("pc", i)), Sense::click());
        glass(ui.painter(), rect, 12.0);
        if resp.hovered() {
            ui.painter().rect_filled(rect, 12u8, rgba(154, 123, 255, 0.10));
            ui.painter().rect_stroke(rect, 12u8, egui::Stroke::new(1.0, rgba(154, 123, 255, 0.6)), egui::StrokeKind::Inside);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let lr = Rect::from_min_size(pos2(rect.left() + 17.0, rect.top() + 17.0), vec2(64.0, 64.0));
        logo(app, ui, lr, s(c, "logo"), s(c, "name"));
        let tx = lr.right() + 16.0;
        let tw = rect.right() - tx - 17.0;
        let y0 = rect.top() + 17.0;
        let p = ui.painter();
        let g = p.layout_no_wrap(s(c, "name").to_string(), heading(16.5), TEXT);
        p.with_clip_rect(Rect::from_min_size(pos2(tx, y0), vec2(tw, 19.0))).galley(pos2(tx, y0 + (19.0 - g.size().y) / 2.0), g, TEXT);
        let by = if s(c, "author").is_empty() { String::new() } else { format!("by {}", s(c, "author")) };
        let g = p.layout_no_wrap(by, bold(12.5), FAINT);
        p.galley(pos2(tx, y0 + 22.0 + (18.8 - g.size().y) / 2.0), g, FAINT);
        let summary = if s(c, "summary").is_empty() { "—" } else { s(c, "summary") };
        let mut job = egui::text::LayoutJob::single_section(summary.to_string(), egui::TextFormat { font_id: body(13.5), color: Color32::from_rgb(0xb9, 0xbf, 0xe0), line_height: Some(19.575), ..Default::default() });
        job.wrap.max_width = tw;
        job.wrap.max_rows = 2;
        job.wrap.break_anywhere = false;
        job.wrap.overflow_character = Some('…');
        let g = p.layout_job(job);
        p.galley(pos2(tx, y0 + 47.7), g, MUTED);
        // chips
        let mut cx = tx;
        let cy = rect.bottom() - 17.0 - 26.0;
        let labels = [format!("{} downloads", compact(n(c, "downloads"), pl)), if s(c, "source") == "modrinth" { "Modrinth".to_string() } else { "CurseForge".to_string() }];
        for l in &labels {
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(cx, cy), vec2(tw, 26.0))));
            let r = chip(&mut cui, l, ChipKind::Plain);
            cx = r.rect.right() + 6.0;
        }
        if resp.clicked() {
            clicked = Some(c.clone());
        }
    }
    let rows = (results.len() + cols - 1) / cols;
    let used = rows as f32 * (ch + gap) - gap;
    ui.allocate_rect(Rect::from_min_size(pos2(left, top), vec2(width, used)), Sense::hover());
    if (results.len() as i64) < app.views.disc.total {
        ui.add_space(16.0);
        let label = if app.views.disc.loading { "Loading…".to_string() } else { format!("Load more ({} of {})", results.len(), app.views.disc.total) };
        ui.vertical_centered(|ui| {
            if btn(&label).enabled(!app.views.disc.loading).show(ui).clicked() {
                search(app, false);
            }
        });
    }
    if let Some(c) = clicked {
        open_detail(app, c, None);
    }
}

fn detail(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(dt) = app.views.disc.detail.as_ref() else { return };
    let card = dt.card.clone();
    let is_pack = s(&card, "kind") == "modpack";
    let kind = s(&card, "kind").to_string();
    let insts: Vec<Value> = app.sh.instances.iter().filter(|i| kind != "mod" || i.get("loader").map(|l| l.is_object()).unwrap_or(false)).cloned().collect();
    let mut st = std::mem::take(app.views.disc.detail.as_mut().unwrap());
    let mut do_close = false;
    let mut reload = false;
    let mut install: Option<(&str, Value)> = None;
    let mut open_url: Option<String> = None;
    let closed = modal(ctx, "disc_detail", 760.0, |ui| {
        ui.horizontal(|ui| {
            let (lr, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
            logo(app, ui, lr, s(&card, "logo"), s(&card, "name"));
            ui.vertical(|ui| {
                h2(ui, s(&card, "name"), 21.0);
                ui.horizontal_wrapped(|ui| {
                    if !s(&card, "author").is_empty() {
                        text(ui, format!("by {}", s(&card, "author")), 13.0, MUTED);
                    }
                    chip(ui, &format!("{} downloads", compact(n(&card, "downloads"), app.sh.lang_pl())), ChipKind::Plain);
                    chip(ui, if s(&card, "source") == "modrinth" { "Modrinth" } else { "CurseForge" }, ChipKind::Accent);
                    if !s(&card, "url").is_empty() && btn("Open page").ghost().small().show(ui).clicked() {
                        open_url = Some(s(&card, "url").to_string());
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if btn("").icon("x").ghost().small().show(ui).clicked() {
                    do_close = true;
                }
            });
        });
        text_wrap(ui, s(&card, "summary").to_string(), 13.5, MUTED);
        if st.loading {
            text(ui, "Loading the version list…", 13.5, MUTED);
            return;
        }
        if !st.error.is_empty() {
            text_wrap(ui, st.error.clone(), 13.5, Color32Ext::danger());
            if btn("Try again").show(ui).clicked() {
                reload = true;
            }
            return;
        }
        let list = st.versions.clone().unwrap_or_default();
        let ver_label = |v: &Value| {
            let ld: Vec<String> = v["loaders"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(loader_name)).collect()).unwrap_or_default();
            format!("{}  ·  {} · {} · {}", s(v, "name"), if ld.is_empty() { "no loader".into() } else { ld.join(", ") }, s(v, "release"), s(v, "date").chars().take(10).collect::<String>())
        };
        if is_pack {
            if list.is_empty() {
                text(ui, "This modpack has no files to download.", 13.5, MUTED);
                return;
            }
            let mc_of = |v: &Value| -> Vec<String> { v["mcVersions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
            let mut mcs: Vec<String> = list.iter().flat_map(|v| { let m = mc_of(v); if m.is_empty() { vec!["other".to_string()] } else { m } }).collect();
            mcs.sort_by(|a, b| if a == "other" { std::cmp::Ordering::Greater } else if b == "other" { std::cmp::Ordering::Less } else { cmp_versions(a, b) });
            mcs.dedup();
            let for_mc: Vec<&Value> = list.iter().filter(|v| { let m = mc_of(v); if st.mc == "other" { m.is_empty() } else { m.contains(&st.mc) } }).collect();
            lbl(ui, "Minecraft version");
            let items: Vec<(&str, String)> = mcs.iter().map(|m| (m.as_str(), if m == "other" { "Other version".to_string() } else { format!("Minecraft {m}") })).collect();
            if dropdown(ui, "disc_mc", &items, &mut st.mc, 0.0) {
                st.ver.clear();
            }
            let for_mc: Vec<&Value> = if st.ver.is_empty() { for_mc } else { for_mc };
            if !for_mc.iter().any(|v| s(v, "id") == st.ver) {
                st.ver = for_mc.first().map(|v| s(v, "id").to_string()).unwrap_or_default();
            }
            lbl(ui, "Modpack version");
            let vitems: Vec<(&str, String)> = for_mc.iter().map(|v| (s(v, "id"), ver_label(v))).collect();
            dropdown(ui, "disc_ver", &vitems, &mut st.ver, 0.0);
            lbl(ui, "Instance name");
            field(ui, &mut st.name, "Instance name", 0.0);
            ui.horizontal(|ui| {
                if btn("Install").icon("plus").primary().big().enabled(!st.ver.is_empty()).show(ui).clicked() {
                    install = Some(("pack:install", json!({"source": s(&card, "source"), "projectId": s(&card, "id"), "versionId": st.ver, "name": st.name.trim(), "title": s(&card, "name")})));
                }
            });
            text_wrap(ui, "A new instance is created with Minecraft, Java, the loader and all of this modpack’s mods.", 12.5, FAINT);
        } else {
            if insts.is_empty() {
                text_wrap(ui, if kind == "mod" { "Mods need an instance with a loader (Fabric, Quilt, Forge or NeoForge)." } else { "You first need an instance to add this to." }, 13.5, MUTED);
                return;
            }
            lbl(ui, "Add to instance");
            let iitems: Vec<(&str, String)> = insts.iter().map(|i| (s(i, "id"), format!("{} · {} · {}", s(i, "name"), s(i, "mcVersion"), loader_label(i)))).collect();
            if dropdown(ui, "disc_inst", &iitems, &mut st.inst, 0.0) {
                reload = true;
            }
            if list.is_empty() {
                text_wrap(ui, "This project has no version for this instance. Choose another instance or look for an alternative.", 13.5, MUTED);
                return;
            }
            lbl(ui, "Version");
            let vitems: Vec<(&str, String)> = list.iter().map(|v| (s(v, "id"), ver_label(v))).collect();
            dropdown(ui, "disc_ver", &vitems, &mut st.ver, 0.0);
            let iname = insts.iter().find(|i| s(i, "id") == st.inst).map(|i| s(i, "name").to_string()).unwrap_or_default();
            let short: String = if iname.chars().count() > 22 { iname.chars().take(21).collect::<String>() + "…" } else { iname };
            if btn(&format!("Add to “{short}”")).icon("plus").primary().big().enabled(!st.ver.is_empty() && !st.inst.is_empty()).show(ui).clicked() {
                install = Some(("mods:add", json!({"id": st.inst, "source": s(&card, "source"), "kind": kind, "projectId": s(&card, "id"), "versionId": st.ver, "title": s(&card, "name")})));
            }
        }
    });
    if let Some(u) = open_url {
        app.sh.call("noop", "shell:external", json!({"url": u}));
    }
    if closed || do_close || install.is_some() {
        app.views.disc.detail = None;
    } else {
        app.views.disc.detail = Some(st);
        if reload {
            load_versions(app);
        }
    }
    if let Some((ch, arg)) = install {
        app.sh.call("disc_inst", ch, arg);
    }
}
