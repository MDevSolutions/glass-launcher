//! Settings: account, game, cloud saves, pack sources, data and diagnostics.
use egui::{pos2, vec2, Color32, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, View};
use super::common::*;
use super::page_head;

const TABS: [(&str, &str, &str); 5] = [("account", "Account", "user"), ("game", "Game", "cube"), ("sync", "Cloud saves", "cloud-up"), ("sources", "Pack sources", "download"), ("data", "Data and diagnostics", "folder")];

pub fn fmt_gb(mb: f64) -> String {
    format!("{:.1} GB", mb / 1024.0)
}
pub fn fmt_bytes(b: f64) -> String {
    if b >= 1_073_741_824.0 {
        format!("{:.1} GB", b / 1_073_741_824.0)
    } else if b >= 1_048_576.0 {
        format!("{} MB", (b / 1_048_576.0).round())
    } else {
        format!("{} KB", (b / 1024.0).round().max(1.0))
    }
}

/// Changes a config value locally and queues it for saving (text fields are flushed after a short pause).
pub fn set_cfg(app: &mut GlassApp, key: &str, value: Value) {
    app.sh.config[key] = value.clone();
    app.views.cfg_pending.insert(key.to_string(), value);
    app.views.cfg_last = Some(std::time::Instant::now());
}

pub fn flush_cfg(app: &mut GlassApp, force: bool) {
    if app.views.cfg_pending.is_empty() {
        return;
    }
    let due = app.views.cfg_last.map(|t| t.elapsed().as_millis() > 350).unwrap_or(true);
    if due || force {
        let patch = Value::Object(std::mem::take(&mut app.views.cfg_pending));
        app.sh.call("config", "config:set", patch);
    } else {
        app.sh.core.wake_after(120);
    }
}

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    if app.views.settings_tab.is_empty() {
        app.views.settings_tab = std::env::var("GLASS_TAB").unwrap_or_else(|_| "account".into());
    }
    page_head(ui, "Settings", "", |_| {});
    let left = ui.max_rect().left();
    let top = ui.cursor().top();
    // navigation column
    let mut y = top;
    for (id, label, ic) in TABS {
        let r = Rect::from_min_size(pos2(left, y), vec2(224.0, 43.0));
        let resp = ui.interact(r, ui.id().with(("settab", id)), Sense::click());
        let on = app.views.settings_tab == id;
        if on {
            sink(ui.painter(), r, 10.0, Color32::from_rgb(0x12, 0x15, 0x2b));
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 10u8, white(0.05));
        }
        let col = if on { DIAMOND } else if resp.hovered() { Color32::WHITE } else { MUTED };
        paint_icon(ui, Rect::from_center_size(pos2(r.left() + 14.0 + 9.5, r.center().y), vec2(19.0, 19.0)), ic, col);
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(label).into_owned(), bold(14.0), col);
        ui.painter().galley(pos2(r.left() + 14.0 + 19.0 + 12.0, r.center().y - g.size().y / 2.0), g, col);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.views.settings_tab = id.to_string();
            if id == "data" {
                app.sh.call("storage", "storage:size", Value::Null);
            }
        }
        y += 47.0;
    }
    let pane = Rect::from_min_max(pos2(left + 224.0 + 26.0, top), pos2(ui.max_rect().right(), top + 100000.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(pane).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing.y = 18.0;
    match app.views.settings_tab.as_str() {
        "game" => game(app, &mut child),
        "sync" => super::saves::github_panel(app, &mut child),
        "sources" => sources(app, &mut child),
        "data" => data(app, &mut child),
        _ => account(app, &mut child),
    }
    let used = child.min_rect().height().max(TABS.len() as f32 * 47.0);
    ui.allocate_rect(Rect::from_min_size(pos2(left, top), vec2(ui.max_rect().width(), used)), Sense::hover());
}

/// The list of accounts with the field for a new nick. Returns true when a row was chosen.
pub fn account_body(app: &mut GlassApp, ui: &mut Ui, show_ms: bool) -> bool {
    let acc = app.sh.config["account"].clone();
    let is_ms = s(&acc, "type") == "microsoft";
    let mut act: Option<(&str, Value)> = None;
    let mut picked = false;
    let sec = |ui: &mut Ui, label: &str| {
        ui.add_space(10.0 - ui.spacing().item_spacing.y.min(10.0) + ui.spacing().item_spacing.y - ui.spacing().item_spacing.y);
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(label).to_uppercase(), bold(11.0), FAINT);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 15.0), Sense::hover());
        let ex = 0.88;
        let mut x = r.left() + 8.0;
        for ch in crate::native::i18n::tr(label).to_uppercase().chars() {
            let gg = ui.painter().layout_no_wrap(ch.to_string(), egui::FontId::new(11.0, bold(11.0).family), FAINT);
            let w = gg.size().x;
            ui.painter().galley(pos2(x, r.center().y - gg.size().y / 2.0), gg, FAINT);
            x += w + ex;
        }
        let _ = g;
        ui.add_space(6.0 - ui.spacing().item_spacing.y);
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    if show_ms {
        let list = ms_accounts(app);
        if !list.is_empty() {
            sec(ui, if list.len() == 1 { "Microsoft account" } else { "Microsoft accounts" });
        }
        for p in &list {
            let active = is_ms && (list.len() == 1 || s(&acc, "uuid") == s(p, "uuid"));
            if nick_row(app, ui, s(p, "name"), "Online play", active, false).0 {
                act = Some(("auth:useMicrosoft", json!({"uuid": s(p, "uuid")})));
                picked = true;
            }
        }
    }
    if show_ms {
        sec(ui, "Offline nicks");
    }
    let mut nicks: Vec<String> = app.sh.config["nicks"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    if !is_ms && !s(&acc, "name").is_empty() && !nicks.iter().any(|n| n == s(&acc, "name")) {
        nicks.insert(0, s(&acc, "name").to_string());
    }
    for nick in &nicks {
        let active = !is_ms && s(&acc, "name") == nick;
        let (clicked, x) = nick_row(app, ui, nick, "Single-player", active, true);
        if clicked {
            act = Some(("auth:offline", json!({"name": nick})));
            picked = true;
        }
        if x {
            act = Some(("auth:removeNick", json!({"name": nick})));
        }
    }
    ui.add_space(8.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let inner = Rect::from_min_max(pos2(row.left() + 4.0, row.top()), pos2(row.right() - 4.0, row.bottom()));
    let mut fui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(inner.min, pos2(inner.right() - 48.0, inner.bottom()))));
    field_compact(&mut fui, &mut app.views.new_nick, "New nick (3–16 characters)", inner.width() - 48.0);
    let bt = Rect::from_min_size(pos2(inner.right() - 40.0, inner.top()), vec2(40.0, 40.0));
    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(bt));
    if btn("").icon("plus").show(&mut bui).clicked() && !app.views.new_nick.trim().is_empty() {
        act = Some(("auth:offline", json!({"name": app.views.new_nick.trim()})));
        app.views.new_nick.clear();
    }
    ui.add_space(2.0 + 4.0);
    if !app.views.acct_err.is_empty() {
        text(ui, app.views.acct_err.clone(), 12.5, Color32::from_rgb(0xff, 0x9f, 0xb0));
    }
    if let Some((ch, arg)) = act {
        app.views.acct_err.clear();
        app.sh.call("acct", ch, arg);
    }
    picked
}

fn ms_accounts(app: &GlassApp) -> Vec<Value> {
    let l = app.sh.config["msAccounts"].as_array().cloned().unwrap_or_default();
    if l.is_empty() {
        app.sh.config.get("msProfile").filter(|p| p.is_object()).cloned().into_iter().collect()
    } else {
        l
    }
}

/// Starts signing in with Microsoft (the card with the code).
pub fn ms_begin(app: &mut GlassApp) {
    app.views.ms = Some(super::saves::GhFlow { busy: true, status: "Contacting Microsoft…".into(), ..Default::default() });
    app.sh.call("ms_start", "auth:deviceStart", Value::Null);
}

/// Minotar head of `name` in `rect` (letter on the accent gradient while it loads).
pub fn skin_head(app: &mut GlassApp, ui: &mut Ui, rect: Rect, name: &str, radius: f32) {
    gradient_rrect(ui.painter(), rect, radius, 135.0, &[(0.0, Color32::from_rgb(0x7a, 0x5c, 0xff)), (1.0, Color32::from_rgb(0x3f, 0xc6, 0xb6))]);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, name.chars().next().unwrap_or('G').to_uppercase().to_string(), heading(rect.width() * 0.42), Color32::WHITE);
    app.sh.image(ui, &format!("https://minotar.net/helm/{name}/{}.png", (rect.width() * 2.0) as u32), rect, radius, true);
}

/// One account row (`.acct-row`): returns (picked, removed).
fn nick_row(app: &mut GlassApp, ui: &mut Ui, name: &str, sub: &str, active: bool, removable: bool) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.3), Sense::hover());
    let pick_w = if removable { rect.width() - 34.0 } else { rect.width() };
    let pick = Rect::from_min_size(rect.min, vec2(pick_w, rect.height()));
    let resp = ui.interact(pick, ui.id().with(("nickpick", name)), Sense::click());
    let hov = resp.hovered() || ui.rect_contains_pointer(rect);
    if active {
        ui.painter().rect_filled(rect, 10u8, rgba(77, 227, 208, 0.1));
    } else if hov {
        ui.painter().rect_filled(rect, 10u8, white(0.06));
    }
    let av = Rect::from_min_size(pos2(rect.left() + 8.0, rect.top() + 10.1), vec2(34.0, 34.0));
    skin_head(app, ui, av, name, 8.0);
    let g = ui.painter().layout_no_wrap(name.to_string(), bold(14.0), TEXT);
    ui.painter().galley(pos2(av.right() + 12.0, rect.top() + 8.0 + (21.0 - g.size().y) / 2.0), g, TEXT);
    let g2 = ui.painter().layout_no_wrap(crate::native::i18n::tr(sub).into_owned(), bold(11.5), FAINT);
    ui.painter().galley(pos2(av.right() + 12.0, rect.top() + 29.0 + (17.3 - g2.size().y) / 2.0), g2, FAINT);
    if active {
        paint_icon(ui, Rect::from_center_size(pos2(pick.right() - 8.0 - 9.0, rect.center().y), vec2(18.0, 18.0)), "check", DIAMOND);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mut x = false;
    if removable {
        let xr = Rect::from_min_size(pos2(rect.right() - 34.0, rect.center().y - 14.0), vec2(28.0, 28.0));
        let xresp = ui.interact(xr, ui.id().with(("nickx", name)), Sense::click());
        if xresp.hovered() {
            ui.painter().rect_filled(xr, 7u8, white(0.08));
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        paint_icon(ui, Rect::from_center_size(xr.center(), vec2(14.0, 14.0)), "x", if xresp.hovered() { Color32::WHITE } else { FAINT });
        x = xresp.clicked();
    }
    (resp.clicked(), x)
}

fn account(app: &mut GlassApp, ui: &mut Ui) {
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Microsoft account", "Needed to play on online servers. For single-player an offline nick is enough.");
        let ms = app.sh.config.get("msProfile").cloned().filter(|p| p.is_object());
        let name = ms.as_ref().map(|p| s(p, "name").to_string()).unwrap_or_else(|| "Not signed in".into());
        let is_ms = s(&app.sh.config["account"], "type") == "microsoft";
        let sub = if ms.is_some() { if is_ms { "Active account" } else { "Signed in, an offline nick is active" } } else { "Offline mode" };
        let avatar_name = ms.as_ref().map(|p| s(p, "name").to_string()).unwrap_or_else(|| s(&app.sh.config["account"], "name").to_string());
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let av = Rect::from_min_size(row.min, vec2(44.0, 44.0));
        skin_head(app, ui, av, &avatar_name, 10.0);
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&name).into_owned(), bold(14.0), TEXT);
        ui.painter().galley(pos2(av.right() + 12.0, row.top() + 0.9 + (21.0 - g.size().y) / 2.0), g, TEXT);
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(sub).into_owned(), body(13.0), MUTED);
        ui.painter().galley(pos2(av.right() + 12.0, row.top() + 23.8 + (19.5 - g.size().y) / 2.0), g, MUTED);
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
        if ms.is_some() {
            if btn("Sign out").show(&mut bui).clicked() {
                app.sh.call("acct", "auth:logout", Value::Null);
            }
        } else if btn("Sign in with Microsoft").primary().show(&mut bui).clicked() {
            ms_begin(app);
        }
        if ms.is_some() {
            // other accounts of the family: a click switches, x signs out
            let cur = ms.as_ref().map(|p| s(p, "uuid").to_string()).unwrap_or_default();
            ui.spacing_mut().item_spacing.y = 4.0;
            for a in ms_accounts(app).iter().filter(|a| s(a, "uuid") != cur) {
                let (pick, x) = nick_row(app, ui, s(a, "name"), "Click to switch", false, true);
                if x {
                    app.sh.call("acct", "auth:logout", json!({"uuid": s(a, "uuid")}));
                } else if pick {
                    app.sh.call("acct", "auth:useMicrosoft", json!({"uuid": s(a, "uuid")}));
                }
            }
            if app.views.ms.is_none() && btn("Add another account").icon("plus").ghost().show(ui).clicked() {
                ms_begin(app);
            }
        }
    });
    ms_card(app, ui);
    super::welcome::skin_panel(app, ui);
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Offline nicks", "Save several nicks and switch between them with one click. The menu under the avatar in the left rail works the same way.");
        account_body(app, ui, false);
    });
}

fn game(app: &mut GlassApp, ui: &mut Ui) {
    let total = app.sh.total_ram as f64;
    let max = total.clamp(2048.0, 32768.0);
    let mut ram = (app.sh.config["ram"].as_f64().unwrap_or(4096.0)).min(max);
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Performance", "");
        // `.rangebox`: value row 26, gap 12, slider (12 + 2*2 margin), gap 12, description
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Default RAM").into_owned(), bold(14.0), TEXT);
        ui.painter().galley(pos2(row.left(), row.top() + 4.0 + (21.0 - g.size().y) / 2.0), g, TEXT);
        let g = ui.painter().layout_no_wrap(fmt_gb(ram), heading(22.0), DIAMOND);
        ui.painter().galley(pos2(row.right() - g.size().x, row.center().y - g.size().y / 2.0), g, DIAMOND);
        ui.add_space(12.0 - ui.spacing().item_spacing.y);
        if slider(ui, &mut ram, 1024.0, max, 512.0, 0.0) {
            set_cfg(app, "ram", json!(ram as u64));
        }
        ui.add_space(12.0 - ui.spacing().item_spacing.y);
        text_wrap(ui, format!("You have {} of memory. Larger modpacks usually need 6–8 GB. Each instance can be set separately.", fmt_gb(total)), 13.5, MUTED);
        lbl(ui, "Additional Java arguments");
        let mut args = s(&app.sh.config, "javaArgs").to_string();
        if field(ui, &mut args, "Default: -XX:+UseG1GC …", 0.0).changed() {
            set_cfg(app, "javaArgs", json!(args));
        }
    });
    super::welcome::options_panel(app, ui);
    panel(ui, 22.0, |ui| {
        panel_head(ui, "JVM flags", "The optimized set (G1GC) reduces stutter in heavily modded games. If a particular Java does not like it, switch to basic. Your own arguments above take precedence.");
        let mut v = app.sh.config.get("jvmProfile").and_then(|x| x.as_str()).unwrap_or("tuned").to_string();
        if segmented_ex(ui, &[("tuned", "Optimized (recommended)".into()), ("basic", "Basic".into())], &mut v, false, true) {
            set_cfg(app, "jvmProfile", json!(v));
        }
    });
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Behavior", "");
        let mut min = app.sh.config.get("minimizeOnPlay").and_then(|x| x.as_bool()).unwrap_or(true);
        srow(ui, true, "Minimize the launcher when the game starts", "The window comes back by itself when you close Minecraft.", |ui| {
            if switch(ui, &mut min).changed() {
                set_cfg(app, "minimizeOnPlay", json!(min));
            }
        });
        let mut lang = s(&app.sh.config, "lang").to_string();
        if lang.is_empty() {
            lang = "en".into();
        }
        srow(ui, false, "Interface language", "Technical messages from the backend and project descriptions may stay in their original language.", |ui| {
            if segmented(ui, &[("pl", "Polski".into()), ("en", "English".into())], &mut lang, false) {
                set_cfg(app, "lang", json!(lang));
            }
        });
    });
}

/// GitHub repositories with modpacks.
#[derive(Default)]
pub struct Repos {
    asked: bool,
    input: String,
    busy: bool,
    error: String,
    /// repo → name and number of packs, or an error
    info: std::collections::HashMap<String, Value>,
}

pub fn repo_on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("").to_string();
    match key {
        "repo_list" if ok => {
            for r in v["data"].as_array().into_iter().flatten() {
                app.views.repos.info.insert(s(r, "repo").to_string(), r.clone());
            }
        }
        "repo_add" => {
            app.views.repos.busy = false;
            if !ok {
                app.views.repos.error = err;
                return;
            }
            let d = &v["data"];
            app.views.repos.input.clear();
            app.views.repos.info.insert(s(d, "repo").to_string(), d.clone());
            if let Some(a) = repos_mut(app) {
                a.push(json!(s(d, "repo")));
            }
            app.sh.toast("Repository added. Its packs are in Discover.", "ok");
            super::discover::repos_changed(app);
        }
        _ if !ok && !err.is_empty() => app.sh.toast(err, "error"),
        _ => {}
    }
}

fn repos_mut(app: &mut GlassApp) -> Option<&mut Vec<Value>> {
    let o = app.sh.config.as_object_mut()?;
    o.entry("packRepos").or_insert_with(|| json!([])).as_array_mut()
}

fn repositories(app: &mut GlassApp, ui: &mut Ui) {
    if !app.views.repos.asked {
        app.views.repos.asked = true;
        app.sh.call("repo_list", "repos:list", json!({}));
    }
    let list: Vec<String> = app.sh.config["packRepos"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    let mut gone: Option<String> = None;
    panel(ui, 22.0, |ui| {
        panel_head(ui, "GitHub repositories", "Add a public repository with modpacks – yours or a friend’s. Its packs appear in Discover under GitHub. Packs can contain any mods, so add only repositories of people you trust.");
        for repo in &list {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
            sink(ui.painter(), row, 10.0, FIELD_BG);
            let mut r = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(vec2(10.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            r.spacing_mut().item_spacing.x = 6.0;
            if icon_btn(&mut r, "trash", 34.0).on_hover_text(crate::native::i18n::tr("Remove from the list")).clicked() {
                gone = Some(repo.clone());
            }
            if icon_btn(&mut r, "external", 34.0).on_hover_text(crate::native::i18n::tr("Open page")).clicked() {
                app.sh.call("noop", "shell:external", json!({"url": format!("https://github.com/{repo}")}));
            }
            let info = app.views.repos.info.get(repo);
            let mut why = String::new();
            match info {
                Some(i) if i.get("error").is_some() => {
                    why = s(i, "error").to_string();
                    chip(&mut r, "Not available", ChipKind::Warn).on_hover_text(crate::native::i18n::tr(&why));
                }
                Some(i) => {
                    chip(&mut r, &plural(n(i, "packs"), "modpack", "modpacks"), ChipKind::Diamond);
                }
                None => {
                    chip(&mut r, "Checking…", ChipKind::Plain);
                }
            }
            let w = r.min_rect().left() - row.left() - 32.0;
            let title = info.map(|i| s(i, "name")).filter(|x| !x.is_empty()).unwrap_or(repo).to_string();
            let sub = if !why.is_empty() { crate::native::i18n::tr(&why).into_owned() } else if title != *repo { repo.clone() } else { String::new() };
            let p = ui.painter();
            let g = one_line(p, &title, bold(14.5), TEXT, w);
            p.galley(pos2(row.left() + 16.0, if sub.is_empty() { row.center().y - g.size().y / 2.0 } else { row.top() + 9.0 }), g, TEXT);
            let g = one_line(p, &sub, body(12.5), MUTED, w);
            p.galley(pos2(row.left() + 16.0, row.top() + 29.0), g, MUTED);
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 45.0), Sense::hover());
        let label = if app.views.repos.busy { "Checking…" } else { "Add" };
        let bw = measure(ui, btn(label).icon("plus").primary());
        let mut f = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(row.min, vec2(row.width() - bw - 12.0, 45.0))));
        let resp = field_ex(&mut f, &mut app.views.repos.input, "owner/name or a GitHub address", row.width() - bw - 12.0, false, None);
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if resp.changed() {
            app.views.repos.error.clear();
        }
        let ready = !app.views.repos.busy && !app.views.repos.input.trim().is_empty();
        let mut b = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
        if (btn(label).icon("plus").primary().enabled(ready).show(&mut b).clicked() || enter) && ready {
            app.views.repos.busy = true;
            app.views.repos.error.clear();
            app.sh.call("repo_add", "repos:add", json!({"repo": app.views.repos.input.trim()}));
        }
        if !app.views.repos.error.is_empty() {
            text_wrap(ui, app.views.repos.error.clone(), 13.5, Color32::from_rgb(0xff, 0x9f, 0xb0));
        }
        if btn("How to make your own repository").icon("external").ghost().show(ui).clicked() {
            app.sh.call("noop", "shell:external", json!({"url": "https://github.com/MDevSolutions/glass-launcher/blob/main/docs/pack-repositories.md"}));
        }
    });
    if let Some(r) = gone {
        app.sh.call("repo_remove", "repos:remove", json!({"repo": r}));
        if let Some(a) = repos_mut(app) {
            a.retain(|x| x.as_str() != Some(r.as_str()));
        }
        super::discover::repos_changed(app);
    }
}

fn sources(app: &mut GlassApp, ui: &mut Ui) {
    repositories(app, ui);
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Modrinth", "Works right away, with no key and no setup.");
        chip(ui, "Ready", ChipKind::Diamond);
    });
    panel(ui, 22.0, |ui| {
        panel_head(ui, "CurseForge", "Needed for browsing CurseForge and for packs from GitHub whose mods come from CurseForge. The key is free and is stored only in the launcher folder.");
        if !app.views.cf_key_loaded {
            app.views.cf_key = s(&app.sh.config, "curseforgeApiKey").to_string();
            app.views.cf_key_loaded = true;
        }
        let show = app.views.cf_show;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 45.0), Sense::hover());
        let mut fui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(row.min, pos2(row.right() - 52.0, row.bottom()))));
        field_ex(&mut fui, &mut app.views.cf_key, "Paste API key", row.width() - 52.0, !show, None);
        let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(row.right() - 40.0, row.center().y - 20.0), vec2(40.0, 40.0))));
        if btn("").icon("eye").show(&mut bui).clicked() {
            app.views.cf_show = !show;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if btn("Save key").primary().show(ui).clicked() {
                let k = app.views.cf_key.clone();
                set_cfg(app, "curseforgeApiKey", json!(k));
                flush_cfg(app, true);
                app.sh.toast("Key saved.", "ok");
            }
            if btn("Open the CurseForge console").icon("external").show(ui).clicked() {
                app.sh.call("noop", "shell:external", json!({"url": "https://console.curseforge.com/"}));
            }
        });
        help_box(ui, "cf", "How do I get a key?", |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, st) in ["Sign in at console.curseforge.com.", "In the menu choose “API keys”.", "Copy the key and paste it above."].iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.25), Sense::hover());
                    let g = ui.painter().layout_no_wrap(format!("{}.", i + 1), body(13.5), MUTED);
                    ui.painter().galley(pos2(r.right() - g.size().x - 4.0, r.center().y - g.size().y / 2.0), g, MUTED);
                    text_wrap(ui, *st, 13.5, MUTED);
                });
            }
        });
    });
}

fn data(app: &mut GlassApp, ui: &mut Ui) {
    if !app.views.loc_asked {
        app.views.loc_asked = true;
        app.sh.call("loc_get", "location:get", json!({}));
    }
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Launcher data", "Everything – Java, Minecraft, mods and worlds – lives in a single folder next to the launcher. To move it to another computer or a USB stick, copy the whole folder.");
        path_box(ui, &app.sh.core.app.paths.data.display().to_string());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            match &app.views.storage {
                Some(d) => {
                    chip(ui, &format!("Total {}", fmt_bytes(d["total"].as_f64().unwrap_or(0.0))), ChipKind::Accent);
                    chip(ui, &format!("Instances {}", fmt_bytes(d["instances"].as_f64().unwrap_or(0.0))), ChipKind::Plain);
                    chip(ui, &format!("Minecraft {}", fmt_bytes(d["minecraft"].as_f64().unwrap_or(0.0))), ChipKind::Plain);
                    chip(ui, &format!("Java {}", fmt_bytes(d["runtime"].as_f64().unwrap_or(0.0))), ChipKind::Plain);
                }
                None => {
                    chip(ui, "Calculating size…", ChipKind::Plain);
                }
            }
        });
        if btn("Open data folder").icon("folder").show(ui).clicked() {
            app.sh.call("noop", "shell:openData", Value::Null);
        }
    });
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Launcher location", "The folder with the launcher and all your data (Java, Minecraft, instances, worlds). You can move it to another disk or folder – everything is copied and verified first.");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let p = app.views.loc.clone().unwrap_or_else(|| app.sh.core.app.paths.root.display().to_string());
            let button = measure(ui, btn("Change location…").icon("folder"));
            path_chip(ui, &p, button + 12.0);
            if btn("Change location…").icon("folder").show(ui).clicked() {
                app.sh.call("loc_pick", "dialog:pick", json!({"kind": "folder", "title": "Choose the new launcher folder"}));
            }
        });
    });
    panel(ui, 22.0, |ui| {
        panel_head(ui, "About", &format!("Glass Launcher {}. Updating replaces only the program files – the data/ folder is left untouched.", app.sh.version));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if btn("Check for updates").show(ui).clicked() {
                app.views.upd_msg = "Checking…".into();
                app.sh.call("upd", "selfupdate:check", Value::Null);
            }
            if !app.views.upd_msg.is_empty() {
                text(ui, app.views.upd_msg.clone(), 13.5, MUTED);
            }
        });
        let mut on = app.sh.config.get("checkUpdates").and_then(|x| x.as_bool()).unwrap_or(true);
        srow(ui, false, "Check for updates on startup", "One request to GitHub after startup. Nothing is installed without your consent.", |ui| {
            if switch(ui, &mut on).changed() {
                set_cfg(app, "checkUpdates", json!(on));
            }
        });
        if btn("Source code on GitHub").icon("external").ghost().show(ui).clicked() {
            app.sh.call("noop", "shell:external", json!({"url": "https://github.com/MDevSolutions/glass-launcher"}));
        }
    });
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Diagnostics", "When searching or downloading does not work, run the network test – it describes in the Console what exactly fails.");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let label = if app.views.diag_busy { "Testing…" } else { "Connection test" };
            if btn(label).primary().enabled(!app.views.diag_busy).show(ui).clicked() {
                app.views.diag_busy = true;
                app.sh.goto = Some(View::Console);
                app.sh.call("diag", "net:diagnose", Value::Null);
            }
            if btn("Logs folder").icon("folder").show(ui).clicked() {
                app.sh.call("noop", "shell:openLogs", Value::Null);
            }
        });
        let mut v = b(&app.sh.config, "verboseLog");
        srow(ui, false, "Verbose logging in the Console", "Shows every network request. It always goes to the log file.", |ui| {
            if switch(ui, &mut v).changed() {
                set_cfg(app, "verboseLog", json!(v));
            }
        });
    });
    move_dialog(app, ui.ctx());
}

/// `.path` shrunk to its content (inline).
/// The path in a sunken field; `reserve` = room to leave for what stands next to it.
fn path_chip(ui: &mut Ui, path: &str, reserve: f32) {
    let g = one_line(ui.painter(), path, egui::FontId::new(12.5, egui::FontFamily::Monospace), Color32::from_rgb(0xb8, 0xbe, 0xe6), ui.available_width() - reserve - 28.0);
    let (rect, _) = ui.allocate_exact_size(vec2(g.size().x + 28.0, 43.0), Sense::hover());
    sink(ui.painter(), rect, 7.0, FIELD_BG);
    ui.painter().galley(pos2(rect.left() + 14.0, rect.center().y - g.size().y / 2.0), g, Color32::WHITE);
}

pub fn loc_on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    match key {
        "loc_get" => {
            if ok {
                app.views.loc = v["data"]["dir"].as_str().map(String::from);
            }
        }
        "loc_pick" => {
            if ok {
                if let Some(d) = v["data"].as_str().filter(|d| !d.is_empty()) {
                    app.views.mv = Some((d.to_string(), true));
                }
            } else {
                app.sh.toast(v["error"].as_str().unwrap_or("").to_string(), "error");
            }
        }
        "loc_move" => {
            if ok {
                if let Some(e) = v["data"]["shortcutError"].as_str().filter(|e| !e.is_empty()) {
                    app.sh.toast(e.to_string(), "warn");
                }
            } else {
                let e = v["error"].as_str().unwrap_or("").to_string();
                if e.to_lowercase().contains("cancel") {
                    app.sh.toast("Cancelled. Nothing was changed.", "warn");
                } else {
                    app.sh.toast(e, "error");
                }
            }
        }
        _ => {}
    }
}

fn move_dialog(app: &mut GlassApp, ctx: &egui::Context) {
    let Some((dir, mut del)) = app.views.mv.take() else { return };
    let mut act = 0;
    let closed = modal(ctx, "m_move", 520.0, |ui| {
        h2(ui, "Move the launcher?", 24.0);
        text_wrap(ui, "All launcher files and your data will be copied to:", 14.0, TEXT);
        path_box(ui, &dir);
        text_wrap(ui, "The copy is verified file by file before anything is switched. The launcher then restarts from the new location and the desktop shortcut is updated. This can take a while for large instances.", 13.0, FAINT);
        ui.horizontal(|ui| {
            checkbox(ui, &mut del);
            text(ui, "Delete the old folder afterwards (only the launcher’s own files)", 14.0, TEXT);
        });
        ui.horizontal(|ui| {
            if btn("Cancel").ghost().show(ui).clicked() {
                act = 2;
            }
            if btn("Move").primary().show(ui).clicked() {
                act = 1;
            }
        });
    });
    if act == 1 {
        app.sh.call("loc_move", "location:move", json!({"dir": dir, "deleteOld": del}));
    } else if act == 0 && !closed {
        app.views.mv = Some((dir, del));
    }
}

pub fn path_box(ui: &mut Ui, path: &str) {
    let g = ui.painter().layout(path.to_string(), egui::FontId::new(12.5, egui::FontFamily::Monospace), Color32::from_rgb(0xb8, 0xbe, 0xe6), ui.available_width() - 28.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 24.0), Sense::hover());
    sink(ui.painter(), rect, 7.0, FIELD_BG);
    ui.painter().galley(pos2(rect.left() + 14.0, rect.top() + 12.0), g, Color32::WHITE);
}

// ------------------------------------------------------------------ Microsoft sign-in (device code)
use std::time::{Duration, Instant};

pub fn ms_on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("").to_string();
    let mut done = false;
    if let Some(f) = app.views.ms.as_mut() {
        f.busy = false;
        match key {
            "ms_start" => {
                if ok {
                    let d = &v["data"];
                    f.user_code = s(d, "userCode").to_string();
                    f.uri = s(d, "verificationUri").to_string();
                    f.device_code = s(d, "deviceCode").to_string();
                    f.interval = d["interval"].as_f64().unwrap_or(5.0).max(2.0);
                    f.deadline = Some(Instant::now() + Duration::from_secs(d["expiresIn"].as_u64().unwrap_or(900)));
                    f.next_poll = Some(Instant::now() + Duration::from_secs_f64(f.interval));
                    f.status = "Waiting for you to sign in on the Microsoft page…".into();
                } else {
                    f.failed = true;
                    f.status = err;
                }
            }
            _ => {
                if !ok {
                    f.failed = true;
                    f.status = err;
                } else {
                    let d = &v["data"];
                    match s(d, "status") {
                        "ok" => {
                            if d["config"].is_object() {
                                app.sh.config = d["config"].clone();
                            }
                            done = true;
                        }
                        "slow_down" => {
                            f.interval = d["interval"].as_f64().unwrap_or(f.interval + 5.0);
                            f.next_poll = Some(Instant::now() + Duration::from_secs_f64(f.interval));
                        }
                        "expired" => {
                            f.failed = true;
                            f.status = "The code expired. Start again.".into();
                        }
                        "denied" => {
                            f.failed = true;
                            f.status = "Sign-in was cancelled.".into();
                        }
                        _ => f.next_poll = Some(Instant::now() + Duration::from_secs_f64(f.interval)),
                    }
                }
            }
        }
    }
    if done {
        app.views.ms = None;
        app.sh.toast("Signed in with Microsoft.", "ok");
    }
}

pub fn ms_tick(app: &mut GlassApp, ctx: &egui::Context) {
    let mut poll: Option<String> = None;
    if let Some(f) = app.views.ms.as_mut() {
        if !f.failed && !f.busy {
            if f.deadline.map(|d| Instant::now() > d).unwrap_or(false) {
                f.failed = true;
                f.status = "The code expired. Start again.".into();
            } else if f.next_poll.map(|t| Instant::now() >= t).unwrap_or(false) && !f.device_code.is_empty() {
                f.busy = true;
                poll = Some(f.device_code.clone());
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
    if let Some(dc) = poll {
        app.sh.call("ms_poll", "auth:devicePoll", json!({"deviceCode": dc}));
    }
}

pub fn ms_card(app: &mut GlassApp, ui: &mut Ui) {
    let Some(f) = app.views.ms.clone() else { return };
    panel(ui, 22.0, |ui| {
        h2(ui, "Sign in with Microsoft", 19.0);
        if f.user_code.is_empty() && !f.failed {
            text(ui, "Contacting Microsoft…", 13.5, MUTED);
        } else if f.user_code.is_empty() {
            text_wrap(ui, f.status.clone(), 13.5, Color32::from_rgb(0xff, 0x9f, 0xb0));
        } else {
            text_wrap(ui, "1. Click “Open Microsoft” – the code below is copied for you.\n2. Enter the code on the Microsoft page and sign in with the account that owns Minecraft.\n3. Come back here – the launcher continues by itself.", 13.5, MUTED);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
            sink(ui.painter(), rect, 12.0, FIELD_BG);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &f.user_code, egui::FontId::new(30.0, egui::FontFamily::Monospace), DIAMOND);
            let remaining = f.deadline.map(|d| d.saturating_duration_since(Instant::now()).as_secs()).unwrap_or(0);
            if f.failed {
                text_wrap(ui, f.status.clone(), 13.0, Color32::from_rgb(0xff, 0x9f, 0xb0));
            } else {
                text(ui, f.status.clone(), 13.0, MUTED);
                text(ui, format!("The code is valid for {}:{:02}", remaining / 60, remaining % 60), 12.0, FAINT);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if !f.user_code.is_empty() {
                if btn("Copy code").icon("copy").show(ui).clicked() {
                    ui.ctx().copy_text(f.user_code.clone());
                    app.sh.toast("Code copied.", "ok");
                }
                if btn("Open Microsoft").icon("external").primary().show(ui).clicked() {
                    ui.ctx().copy_text(f.user_code.clone());
                    app.sh.call("noop", "shell:external", json!({"url": f.uri}));
                }
            }
            if f.failed && btn("Try again").icon("refresh").show(ui).clicked() {
                ms_begin(app);
            }
            if btn(if f.failed { "Close" } else { "Cancel" }).ghost().show(ui).clicked() {
                app.views.ms = None;
            }
        });
    });
}
