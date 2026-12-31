//! Discover: search CurseForge / Modrinth / the player's GitHub repositories, pick a version, install a modpack or add content to an instance.
use egui::Color32;
use egui::{pos2, vec2, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, View};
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
    /// The version was chosen by the player (or came with a link), so it is not picked again.
    pub picked: bool,
    /// Files of the chosen instance (None = not read yet).
    pub rows: Option<Vec<Value>>,
}

impl Detail {
    /// The file of this project which the chosen instance already has.
    fn installed(&self) -> Option<&Value> {
        let folder = crate::providers::kind_folder(s(&self.card, "kind"));
        let rows = || self.rows.iter().flatten().filter(|r| !b(r, "missing") && s(r, "folder") == folder);
        rows().find(|r| !s(r, "projectId").is_empty() && s(r, "projectId") == s(&self.card, "id") && s(r, "source") == s(&self.card, "source"))
            // added by hand or from the other source: the file has the name of one of the versions
            .or_else(|| rows().find(|r| self.versions.iter().flatten().any(|v| !s(v, "fileName").is_empty() && s(v, "fileName") == s(r, "fileName"))))
    }

    /// Chooses the version to show first: the installed one, otherwise the newest stable one.
    fn pick(&mut self) {
        let Some(list) = &self.versions else { return };
        if self.picked && list.iter().any(|v| s(v, "id") == self.ver) {
            return;
        }
        let best = self
            .installed()
            .and_then(|r| list.iter().find(|v| same_version(r, v)))
            .or_else(|| list.iter().find(|v| s(v, "release") == "Release"))
            .or_else(|| list.first());
        self.ver = best.map(|v| s(v, "id").to_string()).unwrap_or_default();
    }
}

fn same_version(row: &Value, v: &Value) -> bool {
    (!s(row, "versionId").is_empty() && s(row, "source") == s(v, "source") && s(row, "versionId") == s(v, "id")) || (!s(v, "fileName").is_empty() && s(row, "fileName") == s(v, "fileName"))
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
    /// The instance things are being added to ("" = none chosen, just browsing).
    pub target: String,
    /// Filters ("" = any).
    pub mc: String,
    pub loader: String,
    /// `source|project` of everything the target already has.
    pub have: std::collections::HashSet<String>,
    /// Instance of the running `mods:add`.
    adding: String,
    /// The running `mods:add` replaces another version of the same mod.
    changing: bool,
}

fn cur_key(d: &DiscState) -> String {
    format!("{}|{}|{}|{}|{}|{}", d.source, d.kind, d.query.trim(), d.sort, d.mc, if by_loader(&d.kind) { d.loader.as_str() } else { "" })
}

/// Shaders and resource packs work with any loader.
fn by_loader(kind: &str) -> bool {
    matches!(kind, "mod" | "modpack")
}

/// Opens Discover for adding things to one instance: its version and loader become the filters.
pub fn open_for(app: &mut GlassApp, inst: &Value, kind: &str) {
    init(app);
    let d = &mut app.views.disc;
    d.kind = kind.to_string();
    if d.source == "github" {
        d.source = "modrinth".into(); // repositories only have modpacks
    }
    d.target = s(inst, "id").to_string();
    d.mc = s(inst, "mcVersion").to_string();
    d.loader = inst.get("loader").filter(|l| l.is_object()).map(|l| s(l, "type").to_string()).unwrap_or_default();
    d.query.clear();
    d.key.clear();
    d.have.clear();
    load_have(app);
    app.sh.goto = Some(View::Discover);
}

/// The list of repositories changed: look again.
pub fn repos_changed(app: &mut GlassApp) {
    let d = &mut app.views.disc;
    if d.source == "github" {
        d.key.clear();
        d.error.clear();
        d.results.clear();
    }
}

fn no_repos(app: &GlassApp) -> bool {
    app.sh.config["packRepos"].as_array().map(|a| a.is_empty()).unwrap_or(true)
}

fn load_have(app: &mut GlassApp) {
    let id = app.views.disc.target.clone();
    if !id.is_empty() {
        app.sh.call("disc_have", "mods:list", json!({"id": id}));
    }
}

fn init(app: &mut GlassApp) {
    if !app.views.disc.init {
        let has_key = !s(&app.sh.config, "curseforgeApiKey").is_empty();
        let d = &mut app.views.disc;
        d.init = true;
        d.source = if has_key { "curseforge".into() } else { "modrinth".into() };
        d.kind = "modpack".into();
        d.sort = "popular".into();
    }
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
    // a pasted link works from every source
    let no = no_repos(app) && !app.views.disc.query.contains("://");
    let d = &mut app.views.disc;
    d.req += 1;
    d.key = cur_key(d);
    if reset {
        d.results.clear();
        d.total = 0;
    }
    d.error.clear();
    if d.source == "github" && no {
        d.loading = false;
        return;
    }
    if d.source == "curseforge" && s(&app.sh.config, "curseforgeApiKey").is_empty() && !d.query.contains("modrinth.com") {
        d.loading = false;
        return;
    }
    d.loading = true;
    let arg = json!({"source": d.source, "kind": d.kind, "query": d.query.trim(), "offset": if reset { 0 } else { d.results.len() }, "limit": 24, "sort": d.sort, "mc": d.mc, "loader": if by_loader(&d.kind) { d.loader.as_str() } else { "" }});
    let key = format!("disc_search:{}:{}", d.req, reset as u8);
    app.sh.call(&key, "discover:search", arg);
}

fn open_detail(app: &mut GlassApp, card: Value, version: Option<String>) {
    let d = &mut app.views.disc;
    let is_pack = s(&card, "kind") == "modpack";
    let inst = if is_pack {
        String::new()
    } else {
        let fits = |i: &&Value| s(&card, "kind") != "mod" || i.get("loader").map(|l| l.is_object()).unwrap_or(false);
        // the instance the player came from, otherwise the one played last
        let list = &app.sh.instances;
        list.iter().find(|i| s(i, "id") == d.target).filter(fits).or_else(|| list.iter().filter(fits).max_by_key(|i| n(i, "lastPlayed"))).map(|i| s(i, "id").to_string()).unwrap_or_default()
    };
    let name = s(&card, "name").to_string();
    d.detail = Some(Detail { card, loading: true, inst, name, picked: version.is_some(), ver: version.unwrap_or_default(), ..Default::default() });
    load_versions(app);
}

fn load_versions(app: &mut GlassApp) {
    let insts = app.sh.instances.clone();
    let Some(dt) = app.views.disc.detail.as_mut() else { return };
    dt.req += 1;
    dt.loading = true;
    dt.versions = None;
    dt.rows = None;
    dt.error.clear();
    let have = (s(&dt.card, "kind") != "modpack" && !dt.inst.is_empty()).then(|| (format!("disc_rows:{}", dt.req), json!({"id": dt.inst})));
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
    if let Some((key, arg)) = have {
        app.sh.call(&key, "mods:list", arg);
    }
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
            if is_pack {
                let pre = list.iter().find(|x| s(x, "id") == dt.ver).cloned();
                let first = pre.or_else(|| list.first().cloned());
                if let Some(f) = first {
                    let mut mcs: Vec<String> = f["mcVersions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                    mcs.sort_by(|a, b| cmp_versions(a, b));
                    dt.mc = mcs.first().cloned().unwrap_or_else(|| "other".into());
                    dt.ver = s(&f, "id").to_string();
                }
            }
            dt.versions = Some(list);
            if !is_pack {
                dt.pick();
            }
        }
        "disc_rows" => {
            let Some(dt) = app.views.disc.detail.as_mut().filter(|d| d.req == req) else { return };
            dt.rows = Some(v["data"].as_array().cloned().unwrap_or_default());
            dt.pick();
        }
        "disc_inst" => {
            if !ok {
                app.sh.toast(err.replace("LOCAL_CHANGES: ", ""), "error");
                return;
            }
            let failures = v["data"]["failures"].as_array().map(|a| a.len()).unwrap_or(0);
            if let Some(name) = v["data"]["instance"]["name"].as_str() {
                let msg = if failures > 0 { format!("Installed “{name}”, but {failures} file(s) need to be downloaded manually.") } else { format!("Done! “{name}” is waiting in your library.") };
                app.sh.toast(msg, if failures > 0 { "warn" } else { "ok" });
                let id = s(&v["data"]["instance"], "id").to_string();
                super::safety::offer_missing(app, &id, &v["data"]["failures"]);
                app.sh.goto = Some(View::Library);
            } else {
                let done = if std::mem::take(&mut app.views.disc.changing) { "Version changed." } else { "Added to the instance." };
                app.sh.toast(if failures > 0 { "Some files have to be downloaded manually." } else { done }, if failures > 0 { "warn" } else { "ok" });
                let id = std::mem::take(&mut app.views.disc.adding);
                super::safety::offer_missing(app, &id, &v["data"]["failures"]);
                super::instance::load_mods(app, &id);
                load_have(app);
            }
        }
        "disc_have" => {
            if ok {
                app.views.disc.have = v["data"].as_array().map(|a| a.iter().filter(|r| !b(r, "missing") && !s(r, "projectId").is_empty()).map(|r| format!("{}|{}", s(r, "source"), s(r, "projectId"))).collect()).unwrap_or_default();
            }
        }
        _ => {}
    }
}

fn logo(app: &mut GlassApp, ui: &mut Ui, rect: Rect, url: &str, name: &str) {
    logo_ex(app, ui, rect, url, name, 10.0, 4.0, 8.0, 24.0)
}

fn logo_ex(app: &mut GlassApp, ui: &mut Ui, rect: Rect, url: &str, name: &str, outer_r: f32, pad: f32, inner_r: f32, letter: f32) {
    // `.pcard .logo`: 64px box, padding 4, radius 10, sunken gradient; inner 8px radius placeholder gradient
    sink(ui.painter(), rect, outer_r, FIELD_BG);
    let inner = rect.shrink(pad);
    gradient_rrect(ui.painter(), inner, inner_r, 135.0, &[(0.0, Color32::from_rgb(0x5a, 0x43, 0xd6)), (1.0, Color32::from_rgb(0x1f, 0xa8, 0x9a))]);
    if !url.is_empty() && app.sh.image(ui, url, inner, inner_r, false) {
        return;
    }
    let g = ui.painter().layout_no_wrap(name.trim().chars().next().unwrap_or('?').to_uppercase().to_string(), heading(letter), Color32::WHITE);
    ui.painter().galley(inner.center() - g.size() / 2.0, g, Color32::WHITE);
}

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    init(app);
    super::modals::ask_mc_list(app);
    // GLASS_TARGET=<instance id>: as if the player pressed "Add mods" there (for screenshots)
    if app.views.disc.target.is_empty() {
        if let Some(i) = std::env::var("GLASS_TARGET").ok().and_then(|t| app.sh.instances.iter().find(|i| s(i, "id") == t).cloned()) {
            std::env::remove_var("GLASS_TARGET");
            open_for(app, &i, "mod");
        }
    }
    page_head(ui, "Discover", "Ready-made modpacks, mods, shaders and resource packs from CurseForge, Modrinth and GitHub repositories.", |_| {});
    let mut changed = false;
    target_bar(app, ui);
    {
        let w = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(w, 49.0), Sense::hover());
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let kinds: Vec<(&str, String)> = KINDS.iter().map(|(k, l)| (*k, l.to_string())).collect();
        let d = &mut app.views.disc;
        if segmented(&mut l, &kinds, &mut d.kind, false) {
            changed = true;
            // repositories only have modpacks
            if d.source == "github" && d.kind != "modpack" {
                d.source = "modrinth".into();
            }
        }
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let src = vec![("curseforge", "CurseForge".to_string()), ("modrinth", "Modrinth".to_string()), ("github", "GitHub".to_string())];
        let d = &mut app.views.disc;
        if segmented(&mut r, &src, &mut d.source, false) {
            changed = true;
            if d.source == "github" {
                d.kind = "modpack".into();
            }
        }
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
        ui.horizontal(|ui| {
            let mut mcs: Vec<(&str, String)> = vec![("", "Any Minecraft version".to_string())];
            let list = app.views.modals.mc_list.clone().unwrap_or_default();
            mcs.extend(list.iter().filter(|x| s(x, "type") == "release").map(|x| (s(x, "id"), format!("Minecraft {}", s(x, "id")))));
            let cur = app.views.disc.mc.clone();
            if !cur.is_empty() && !mcs.iter().any(|m| m.0 == cur) {
                mcs.insert(1, (cur.as_str(), format!("Minecraft {cur}")));
            }
            changed |= dropdown(ui, "disc_fmc", &mcs, &mut app.views.disc.mc, 250.0);
            if by_loader(&app.views.disc.kind) {
                let ls = [("", "Any loader".to_string()), ("fabric", "Fabric".to_string()), ("neoforge", "NeoForge".to_string()), ("forge", "Forge".to_string()), ("quilt", "Quilt".to_string())];
                changed |= dropdown(ui, "disc_fld", &ls, &mut app.views.disc.loader, 180.0);
            }
            let d = &app.views.disc;
            if (!d.mc.is_empty() || !d.loader.is_empty()) && btn("Clear filters").icon("x").ghost().show(ui).clicked() {
                app.views.disc.mc.clear();
                app.views.disc.loader.clear();
                changed = true;
            }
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
    let key = cur_key(&app.views.disc);
    if changed || enter || app.views.disc.key != key && !app.views.disc.loading && app.views.disc.error.is_empty() {
        search(app, true);
    }
    // results
    let d_error = app.views.disc.error.clone();
    if app.views.disc.source == "github" && no_repos(app) {
        panel(ui, 30.0, |ui| {
            ui.vertical_centered(|ui| {
                h2(ui, "No repositories yet", 18.0);
                text(ui, "Add a GitHub repository with modpacks and its packs will appear here.", 13.5, MUTED);
                ui.add_space(6.0);
                if btn("Add a repository").icon("plus").primary().show(ui).clicked() {
                    app.views.settings_tab = "sources".into();
                    app.sh.goto = Some(View::Settings);
                }
            });
        });
        detail(app, ui.ctx());
        return;
    }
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
                text(ui, "Try a different phrase, other filters or the other source.", 13.5, MUTED);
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

/// "Adding to: …" – shown after "Add mods" in an instance.
fn target_bar(app: &mut GlassApp, ui: &mut Ui) {
    let id = app.views.disc.target.clone();
    if id.is_empty() {
        return;
    }
    let Some(inst) = app.sh.instances.iter().find(|i| s(i, "id") == id).cloned() else {
        app.views.disc.target.clear();
        app.views.disc.have.clear();
        return;
    };
    if app.views.disc.kind == "modpack" {
        return;
    }
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
    ui.painter().rect_filled(r, 12u8, rgba(77, 227, 208, 0.10));
    ui.painter().rect_stroke(r, 12u8, egui::Stroke::new(1.0, rgba(77, 227, 208, 0.45)), egui::StrokeKind::Inside);
    let mut l = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(16.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    l.spacing_mut().item_spacing.x = 10.0;
    text(&mut l, "Adding to:", 14.0, MUTED);
    let g = one_line(l.painter(), s(&inst, "name"), bold(15.0), TEXT, 420.0);
    let (nr, _) = l.allocate_exact_size(g.size(), Sense::hover());
    l.painter().galley(nr.min, g, TEXT);
    chip(&mut l, &format!("{} · {}", s(&inst, "mcVersion"), loader_label(&inst)), ChipKind::Diamond);
    let mut rr = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(10.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    if icon_btn(&mut rr, "x", 34.0).on_hover_text(super::super::i18n::tr("Stop adding to this instance")).clicked() {
        let d = &mut app.views.disc;
        d.target.clear();
        d.have.clear();
        d.mc.clear();
        d.loader.clear();
        d.key.clear();
    }
    if btn("Back to the instance").icon("back").small().show(&mut rr).clicked() {
        app.sh.goto = Some(View::Instance(id));
    }
    ui.add_space(6.0);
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
        let g = one_line(p, s(c, "name"), heading(16.5), TEXT, tw);
        p.galley(pos2(tx, y0 + (19.0 - g.size().y) / 2.0), g, TEXT);
        // "Installed" sits at the end of the author's line: with the other two chips it would not fit in the card
        let mut by_w = tw;
        if app.views.disc.have.contains(&format!("{}|{}", s(c, "source"), s(c, "id"))) {
            let cw = chip_width(ui, "Installed");
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(tx + tw - cw, y0 + 20.4), vec2(cw, 22.0))));
            chip_h(&mut cui, "Installed", ChipKind::Ok, 22.0);
            by_w -= cw + 8.0;
        }
        let p = ui.painter();
        let by = if s(c, "author").is_empty() { String::new() } else { format!("by {}", s(c, "author")) };
        let g = one_line(p, &super::super::i18n::tr(&by), bold(12.5), FAINT, by_w);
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
        let labels = if s(c, "source") == "github" {
            // which repository it is from, cut to fit the card
            let repo = s(c, "id").split('#').next().unwrap_or("");
            vec![if repo.chars().count() > 29 { repo.chars().take(28).collect::<String>() + "…" } else { repo.to_string() }]
        } else {
            vec![format!("{} downloads", compact(n(c, "downloads"), pl)), source_label(s(c, "source")).to_string()]
        };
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
    let mut changing = false;
    let mut open_url: Option<String> = None;
    let pl = app.sh.lang_pl();
    let fmt_date = |iso: &str| -> String {
        use chrono::Datelike;
        let Ok(d) = chrono::DateTime::parse_from_rfc3339(iso) else { return String::new() };
        let mon_en = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        let mon_pl = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];
        format!("{} {} {}", d.day(), if pl { mon_pl } else { mon_en }[d.month0() as usize], d.year())
    };
    let closed = modal(ctx, "disc_detail", 760.0, |ui| {
        // ---- `.detail-head`: 84px logo, h2 26px, by-line with chips, close button
        let head_w = ui.available_width();
        let (hr, _) = ui.allocate_exact_size(vec2(head_w, 84.0), Sense::hover());
        logo_ex(app, ui, Rect::from_min_size(hr.min, vec2(84.0, 84.0)), s(&card, "logo"), s(&card, "name"), 13.0, 5.0, 10.0, 32.0);
        let tx = hr.left() + 102.0;
        {
            let mut job = egui::text::LayoutJob::single_section(s(&card, "name").to_string(), egui::TextFormat { font_id: heading(26.0), color: TEXT, ..Default::default() });
            job.wrap = egui::text::TextWrapping { max_width: head_w - 102.0 - 58.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
            let g = ui.painter().layout_job(job);
            ui.painter().galley(pos2(tx, hr.top() + (29.9 - g.size().y) / 2.0), g, TEXT);
        }
        {
            let by = Rect::from_min_size(pos2(tx, hr.top() + 37.9), vec2(head_w - 102.0 - 58.0, 26.0));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(by).layout(egui::Layout::left_to_right(egui::Align::Center)));
            c.spacing_mut().item_spacing.x = 8.0;
            if !s(&card, "author").is_empty() {
                text(&mut c, format!("by {}", s(&card, "author")), 14.0, MUTED);
            }
            if s(&card, "source") != "github" {
                chip(&mut c, &format!("{} downloads", compact(n(&card, "downloads"), pl)), ChipKind::Plain);
            }
            chip(&mut c, source_label(s(&card, "source")), ChipKind::Accent);
            if !s(&card, "url").is_empty() {
                let g = c.painter().layout_no_wrap(super::super::i18n::tr("Open page").into_owned(), bold(14.0), DIAMOND);
                let (lr, resp) = c.allocate_exact_size(g.size(), Sense::click());
                c.painter().galley(lr.min, g, DIAMOND);
                c.painter().line_segment([pos2(lr.left(), lr.bottom() - 2.0), pos2(lr.right(), lr.bottom() - 2.0)], egui::Stroke::new(1.0, DIAMOND));
                if resp.hovered() {
                    c.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    open_url = Some(s(&card, "url").to_string());
                }
            }
        }
        {
            let xr = Rect::from_min_size(pos2(hr.right() - 40.0, hr.top()), vec2(40.0, 40.0));
            let r = ui.interact(xr, ui.id().with("dd_x"), Sense::click());
            if r.hovered() {
                ui.painter().rect_filled(xr, 8u8, white(0.07));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_icon(ui, Rect::from_center_size(xr.center(), vec2(18.0, 18.0)), "x", if r.hovered() { Color32::WHITE } else { MUTED });
            if r.clicked() {
                do_close = true;
            }
        }
        // ---- summary (`.modal .summary`: #c4c9e8, line-height 1.55)
        {
            let mut job = egui::text::LayoutJob::single_section(s(&card, "summary").to_string(), egui::TextFormat { font_id: body(14.0), color: Color32::from_rgb(0xc4, 0xc9, 0xe8), line_height: Some(21.7), ..Default::default() });
            job.wrap.max_width = head_w + 4.0;
            let g = ui.painter().layout_job(job);
            let (sr, _) = ui.allocate_exact_size(vec2(head_w, g.size().y), Sense::hover());
            ui.painter().galley(sr.min, g, Color32::from_rgb(0xc4, 0xc9, 0xe8));
        }
        ui.add_space(-2.0);
        ui.spacing_mut().item_spacing.y = 16.0;
        ui.add_space(2.0);
        if st.loading {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                text(ui, "Loading the version list…", 13.0, MUTED);
            });
            return;
        }
        if !st.error.is_empty() {
            notice_box(ui, "alert", &st.error.clone(), true);
            if btn("Try again").show(ui).clicked() {
                reload = true;
            }
            return;
        }
        let list = st.versions.clone().unwrap_or_default();
        let w = ui.available_width();
        let ver_sub = |v: &Value| -> String {
            let ld: Vec<String> = v["loaders"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(loader_name)).collect()).unwrap_or_default();
            format!("{} · {} · {}", if ld.is_empty() { super::super::i18n::tr("no loader").into_owned() } else { ld.join(", ") }, super::super::i18n::tr(s(v, "release")), fmt_date(s(v, "date")))
        };
        let meta_chips = |ui: &mut Ui, v: &Value, deps: bool| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(4.0);
                for l in v["loaders"].as_array().cloned().unwrap_or_default() {
                    chip_h(ui, &loader_name(l.as_str().unwrap_or("")), ChipKind::Diamond, 28.0);
                }
                chip_h(ui, s(v, "release"), if s(v, "release") == "Release" { ChipKind::Accent } else { ChipKind::Warn }, 28.0);
                chip_h(ui, &fmt_date(s(v, "date")), ChipKind::Plain, 28.0);
                if n(v, "size") > 0 {
                    chip_h(ui, &super::settings::fmt_bytes(n(v, "size") as f64), ChipKind::Plain, 28.0);
                }
                let nd = v["deps"].as_array().map(|a| a.len()).unwrap_or(0);
                if deps && nd > 0 {
                    chip_h(ui, &format!("+ {}", plural(nd as i64, "required dependency", "required dependencies")), ChipKind::Warn, 28.0);
                }
            });
        };
        if is_pack {
            if list.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    text(ui, "This modpack has no files to download.", 14.0, Color32::from_rgb(0xff, 0xa1, 0x61));
                });
                return;
            }
            let mc_of = |v: &Value| -> Vec<String> { v["mcVersions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
            let mut mcs: Vec<String> = list.iter().flat_map(|v| { let m = mc_of(v); if m.is_empty() { vec!["other".to_string()] } else { m } }).collect();
            mcs.sort_by(|a, b| if a == "other" { std::cmp::Ordering::Greater } else if b == "other" { std::cmp::Ordering::Less } else { cmp_versions(a, b) });
            mcs.dedup();
            let n_for = |m: &str| list.iter().filter(|v| { let x = mc_of(v); if m == "other" { x.is_empty() } else { x.iter().any(|y| y == m) } }).count();
            let for_mc: Vec<&Value> = list.iter().filter(|v| { let m = mc_of(v); if st.mc == "other" { m.is_empty() } else { m.contains(&st.mc) } }).collect();
            let items: Vec<(&str, String)> = mcs.iter().map(|m| (m.as_str(), format!("{}\t{}", if m == "other" { "Other version".to_string() } else { format!("Minecraft {m}") }, plural(n_for(m) as i64, "modpack version", "modpack versions")))).collect();
            // pickers: grid 1fr 2fr, gap 16
            let cw = (w - 16.0) / 3.0;
            let (pr, _) = ui.allocate_exact_size(vec2(w, 72.5), Sense::hover());
            let mut c1 = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pr.min, vec2(cw, 72.5))));
            c1.spacing_mut().item_spacing.y = 0.0;
            clbl(&mut c1, "Minecraft version");
            if dropdown(&mut c1, "disc_mc", &items, &mut st.mc, cw) {
                st.ver.clear();
            }
            let for_mc: Vec<&Value> = if st.ver.is_empty() || for_mc.iter().any(|v| s(v, "id") == st.ver) { for_mc } else { for_mc };
            if !for_mc.iter().any(|v| s(v, "id") == st.ver) {
                st.ver = for_mc.first().map(|v| s(v, "id").to_string()).unwrap_or_default();
            }
            let mut c2 = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(pr.left() + cw + 16.0, pr.top()), vec2(w - cw - 16.0, 72.5))));
            c2.spacing_mut().item_spacing.y = 0.0;
            clbl(&mut c2, "Modpack version");
            let vitems: Vec<(&str, String)> = for_mc.iter().map(|v| (s(v, "id"), format!("{}\t{}", s(v, "name"), ver_sub(v)))).collect();
            dropdown(&mut c2, "disc_ver", &vitems, &mut st.ver, w - cw - 16.0);
            // meta chips (margin-top 14, min-height 28)
            ui.add_space(14.0 - 16.0 + 16.0 - 0.0);
            if let Some(v) = for_mc.iter().find(|v| s(v, "id") == st.ver) {
                meta_chips(ui, v, false);
            } else {
                ui.add_space(28.0);
            }
            // install row (margin-top 22)
            ui.add_space(22.0);
            let btn_w = measure(ui, btn("Install").icon("add").primary().big());
            let (ir, _) = ui.allocate_exact_size(vec2(w, 72.5), Sense::hover());
            let mut fc = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(ir.min, vec2(w - 16.0 - btn_w, 72.5))));
            fc.spacing_mut().item_spacing.y = 0.0;
            clbl(&mut fc, "Instance name");
            field(&mut fc, &mut st.name, "Instance name", w - 16.0 - btn_w);
            let mut bc = ui.new_child(egui::UiBuilder::new().max_rect(ir).layout(egui::Layout::right_to_left(egui::Align::Max)));
            if btn("Install").icon("add").primary().big().enabled(!st.ver.is_empty()).show(&mut bc).clicked() {
                install = Some(("pack:install", json!({"source": s(&card, "source"), "projectId": s(&card, "id"), "versionId": st.ver, "name": st.name.trim(), "title": s(&card, "name")})));
            }
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                text(ui, "A new instance is created with Minecraft, Java, the loader and all of this modpack’s mods.", 13.0, MUTED);
            });
        } else {
            if insts.is_empty() {
                notice_box(ui, "alert", if kind == "mod" { "Mods need an instance with a loader (Fabric, Quilt, Forge or NeoForge). All your instances are vanilla." } else { "You first need an instance to add this to." }, false);
                return;
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                clbl(ui, "Add to instance");
                let iitems: Vec<(&str, String)> = insts.iter().map(|i| (s(i, "id"), format!("{}\t{} · {}", s(i, "name"), s(i, "mcVersion"), loader_label(i)))).collect();
                if dropdown(ui, "disc_inst", &iitems, &mut st.inst, 0.0) {
                    st.picked = false;
                    reload = true;
                }
            });
            if list.is_empty() {
                let im = insts.iter().find(|i| s(i, "id") == st.inst).cloned().unwrap_or(Value::Null);
                let extra = if kind == "mod" && im.get("loader").map(|l| l.is_object()).unwrap_or(false) { format!(" and {}", loader_name(s(&im["loader"], "type"))) } else { String::new() };
                notice_box(ui, "alert", &format!("This project has no version for Minecraft {}{}. Choose another instance or look for an alternative.", s(&im, "mcVersion"), extra), false);
                return;
            }
            if !list.iter().any(|v| s(v, "id") == st.ver) {
                st.ver = s(&list[0], "id").to_string();
            }
            let have = st.installed().cloned();
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                clbl(ui, "Version");
                let mark = |v: &Value| if have.as_ref().is_some_and(|r| same_version(r, v)) { format!(" · {}", super::super::i18n::tr("in the instance")) } else { String::new() };
                let vitems: Vec<(&str, String)> = list.iter().map(|v| (s(v, "id"), format!("{}\t{}{}", s(v, "name"), ver_sub(v), mark(v)))).collect();
                if dropdown(ui, "disc_ver", &vitems, &mut st.ver, 0.0) {
                    st.picked = true;
                }
            });
            ui.add_space(14.0 - 16.0 + 16.0);
            if let Some(v) = list.iter().find(|v| s(v, "id") == st.ver) {
                meta_chips(ui, v, kind == "mod");
            }
            ui.add_space(22.0);
            let iname = insts.iter().find(|i| s(i, "id") == st.inst).map(|i| s(i, "name").to_string()).unwrap_or_default();
            let short: String = if iname.chars().count() > 22 { iname.chars().take(21).collect::<String>() + "…" } else { iname };
            let (ir, _) = ui.allocate_exact_size(vec2(w, 53.3), Sense::hover());
            let mut bc = ui.new_child(egui::UiBuilder::new().max_rect(ir).layout(egui::Layout::right_to_left(egui::Align::Max)));
            // the same version cannot be added twice, another one replaces the file that is there
            let same = have.as_ref().is_some_and(|r| list.iter().any(|v| s(v, "id") == st.ver && same_version(r, v)));
            let (label, icon) = if same { ("Installed".to_string(), "check") } else if have.is_some() { ("Change version".to_string(), "refresh") } else { (format!("Add to “{short}”"), "add") };
            let ready = !same && st.rows.is_some() && !st.ver.is_empty() && !st.inst.is_empty();
            let r = btn(&label).icon(icon).primary().big().enabled(ready).show(&mut bc);
            if let Some(h) = &have {
                let note = if same && !b(h, "enabled") {
                    "This version is in the instance, but it is turned off.".to_string()
                } else if same {
                    "This version is already in the instance.".to_string()
                } else {
                    format!("Now installed: {}", if s(h, "version").is_empty() { s(h, "fileName") } else { s(h, "version") })
                };
                let g = one_line(ui.painter(), &super::super::i18n::tr(&note), body(13.0), MUTED, r.rect.left() - 16.0 - ir.left() - 4.0);
                ui.painter().galley(pos2(ir.left() + 4.0, r.rect.center().y - g.size().y / 2.0), g, MUTED);
            }
            if r.clicked() {
                changing = have.is_some();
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
        app.views.disc.adding = s(&arg, "id").to_string();
        app.views.disc.changing = changing;
        app.sh.call("disc_inst", ch, arg);
    }
}
