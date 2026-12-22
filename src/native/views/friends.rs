//! Packs shared with friends (link, preview, updates) and the "More FPS" window.
use std::collections::{HashMap, HashSet};

use egui::{pos2, vec2, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, ToastAct, View};
use super::common::*;
use super::settings::fmt_bytes;

#[derive(Default)]
struct Share {
    id: String,
    note: String,
    config: bool,
    busy: bool,
    err: String,
    /// What the last publishing returned.
    done: Option<Value>,
}

#[derive(Default)]
struct Preview {
    link: String,
    data: Option<Value>,
    err: String,
}

#[derive(Default)]
struct Fps {
    id: String,
    list: Option<Vec<Value>>,
    err: String,
    sel: HashSet<String>,
}

#[derive(Default)]
pub struct Friends {
    share: Option<Share>,
    preview: Option<Preview>,
    fps: Option<Fps>,
    /// Text typed in the import window.
    pub link: String,
    asked: HashSet<String>,
    news: HashMap<String, Value>,
    /// Instance whose update window is open.
    upd: Option<String>,
    hook: bool,
}

fn inst<'a>(app: &'a GlassApp, id: &str) -> Option<&'a Value> {
    app.sh.instances.iter().find(|i| s(i, "id") == id)
}

pub fn open_share(app: &mut GlassApp, id: &str) {
    let old = inst(app, id).map(|i| i["shared"].clone()).unwrap_or_default();
    app.views.fr.share = Some(Share { id: id.into(), config: b(&old, "config"), ..Default::default() });
}

pub fn open_preview(app: &mut GlassApp, link: &str) {
    app.views.fr.preview = Some(Preview { link: link.trim().into(), ..Default::default() });
    app.sh.call(&format!("fr_prev:{}", link.trim()), "share:preview", json!({"link": link.trim()}));
}

pub fn open_fps(app: &mut GlassApp, id: &str) {
    app.views.fr.fps = Some(Fps { id: id.into(), ..Default::default() });
    app.sh.call(&format!("fr_fps:{id}"), "fps:plan", json!({"id": id}));
}

/// "Added: …" after a one-click repair or "More FPS".
pub fn report_added(app: &mut GlassApp, id: &str, d: &Value) {
    let l = |k: &str| d[k].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ");
    let (added, unknown) = (l("added"), l("unknown"));
    if !added.is_empty() {
        app.sh.toast(format!("Added: {added}."), "ok");
    }
    if !unknown.is_empty() {
        app.sh.toast(format!("Not added, look for it in Discover: {unknown}."), "warn");
    }
    if added.is_empty() && unknown.is_empty() {
        app.sh.toast("Everything is already in this instance.", "info");
    }
    super::instance::load_mods(app, id);
    super::safety::offer_missing(app, id, &d["failures"]);
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("").to_string();
    let d = &v["data"];
    let (kind, id) = key.split_once(':').unwrap_or((key, ""));
    match kind {
        "fr_pub" => {
            if let Some(x) = app.views.fr.share.as_mut().filter(|x| x.id == id) {
                x.busy = false;
                x.err = err;
                if ok {
                    x.done = Some(d.clone());
                    x.note.clear();
                }
            } else if ok {
                app.sh.toast("The pack is shared.", "ok");
            } else {
                app.sh.toast(err, "error");
            }
        }
        "fr_stop" => {
            if let Some(x) = app.views.fr.share.as_mut() {
                x.busy = false;
                x.err = err;
            }
            if ok {
                app.views.fr.share = None;
                app.sh.toast("The pack is no longer shared. Friends keep what they have.", "ok");
            }
        }
        "fr_prev" => {
            if let Some(x) = app.views.fr.preview.as_mut().filter(|x| x.link == id) {
                x.err = err;
                x.data = ok.then(|| d.clone());
            }
        }
        "fr_inst" => {
            if ok {
                let iid = s(&d["instance"], "id").to_string();
                app.sh.toast_act(format!("“{}” is ready to play.", s(&d["instance"], "name")), "ok", Some(("Open".into(), ToastAct::Go(View::Instance(iid.clone())))));
                super::safety::offer_missing(app, &iid, &d["failures"]);
            } else {
                app.sh.toast(err, "error");
            }
        }
        "fr_chk" => {
            // a friend who stopped sharing or no internet is no reason to bother the player
            if ok && b(d, "available") {
                let name = inst(app, id).map(|i| s(i, "name").to_string()).unwrap_or_default();
                app.sh.toast_act(format!("{} has a new version of “{name}”.", s(d, "user")), "info", Some(("Open".into(), ToastAct::Go(View::Instance(id.into())))));
                app.views.fr.news.insert(id.into(), d.clone());
            }
        }
        "fr_upd" => {
            if ok {
                app.views.fr.news.remove(id);
                app.sh.toast("The pack is up to date with your friend’s.", "ok");
                super::instance::load_mods(app, id);
                super::safety::offer_missing(app, id, &d["failures"]);
            } else {
                app.sh.toast(err, "error");
            }
        }
        "fr_fps" => {
            if let Some(x) = app.views.fr.fps.as_mut().filter(|x| x.id == id) {
                x.err = err;
                if ok {
                    let l = d.as_array().cloned().unwrap_or_default();
                    x.sel = l.iter().filter(|r| s(r, "state") == "add").map(|r| s(r, "slug").to_string()).collect();
                    x.list = Some(l);
                }
            }
        }
        "fr_add" => {
            if ok {
                report_added(app, id, d);
            } else {
                app.sh.toast(err, "error");
            }
        }
        _ => {}
    }
}

/// Banner on the page of an instance taken from a friend.
pub fn banner(app: &mut GlassApp, ui: &mut Ui, id: &str) {
    let Some(info) = app.views.fr.news.get(id).cloned() else { return };
    let mut go = false;
    panel(ui, 16.0, |ui| {
        ui.horizontal(|ui| {
            paint_icon(ui, Rect::from_min_size(ui.cursor().min, vec2(22.0, 22.0)), "arrow-up", DIAMOND);
            ui.add_space(30.0);
            ui.vertical(|ui| {
                text_bold(ui, format!("{} has a new version of this pack", s(&info, "user")), 14.5, TEXT);
                text_wrap(ui, "You will see what changes first. Your worlds, settings and own mods stay, and a snapshot is taken before updating.", 12.5, MUTED);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                go = btn("See changes").primary().show(ui).clicked();
            });
        });
    });
    ui.add_space(10.0);
    if go {
        app.views.fr.upd = Some(id.into());
    }
}

/// The link field of the import window. True = the preview was opened.
pub fn link_row(app: &mut GlassApp, ui: &mut Ui) -> bool {
    let mut go = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let w = measure(ui, btn("Show pack").icon("eye"));
        let r = field(ui, &mut app.views.fr.link, "Link from a friend, e.g. glass://pack/name/pack", ui.available_width() - w - 12.0);
        go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        go |= btn("Show pack").icon("eye").enabled(!app.views.fr.link.trim().is_empty()).show(ui).clicked();
    });
    if !go || app.views.fr.link.trim().is_empty() {
        return false;
    }
    let l = std::mem::take(&mut app.views.fr.link);
    open_preview(app, &l);
    true
}

pub fn show(app: &mut GlassApp, ctx: &egui::Context) {
    if !app.sh.loaded {
        return;
    }
    if !app.views.fr.hook {
        app.views.fr.hook = true;
        let id = std::env::var("GLASS_VIEW").ok().and_then(|v| v.strip_prefix("instance:").map(String::from)).unwrap_or_else(|| "fab".into());
        match std::env::var("GLASS_MODAL").as_deref() {
            Ok("share") => open_share(app, &id),
            Ok("preview") => open_preview(app, "glass://pack/friend/pack"),
            Ok("fps") => open_fps(app, &id),
            Ok("friendupd") => app.views.fr.upd = Some(id),
            _ => {}
        }
    }
    // packs taken from friends: look for a newer version once per start
    let ask: Vec<String> = app.sh.instances.iter().filter(|i| i["share"].is_object()).map(|i| s(i, "id").to_string()).filter(|i| !app.views.fr.asked.contains(i)).collect();
    for id in ask {
        app.sh.call(&format!("fr_chk:{id}"), "share:check", json!({"id": id}));
        app.views.fr.asked.insert(id);
    }
    share(app, ctx);
    preview(app, ctx);
    update(app, ctx);
    fps(app, ctx);
}

/// A line of text that cannot be changed, with a Copy button.
pub fn copy_row(ui: &mut Ui, value: &str) -> bool {
    let mut hit = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let w = measure(ui, btn("Copy").icon("copy"));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - w - 12.0, 45.0), Sense::hover());
        sink(ui.painter(), r, 8.0, FIELD_BG);
        let g = one_line(ui.painter(), value, egui::FontId::new(13.0, egui::FontFamily::Monospace), TEXT, r.width() - 32.0);
        ui.painter().galley(pos2(r.left() + 16.0, r.center().y - g.size().y / 2.0), g, TEXT);
        if btn("Copy").icon("copy").primary().show(ui).clicked() {
            ui.ctx().copy_text(value.to_string());
            hit = true;
        }
    });
    hit
}

fn share(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut x) = app.views.fr.share.take() else { return };
    let Some(i) = inst(app, &x.id).cloned() else { return };
    let github = b(&app.sh.config, "githubConnected");
    let old = i["shared"].clone();
    let (mut act, mut copied) = (0, false);
    let closed = modal(ctx, "m_share", 760.0, |ui| {
        h2(ui, "Share with friends", 24.0);
        text_wrap(ui, "Friends get a link. Their launcher shows what is in the pack and downloads the same mods straight from Modrinth and CurseForge. When you change something later, they can update with one click.", 14.0, MUTED);
        if !github {
            notice_box(ui, "info", "The list of mods is kept on your own GitHub account, so there is nothing to pay for and nobody in between. Connect GitHub first – it takes a minute.", false);
        }
        if old.is_object() {
            clbl(ui, "Link for friends");
            ui.add_space(-18.0);
            copied = copy_row(ui, &format!("glass://pack/{}/{}", s(&old, "user"), s(&old, "slug")));
            text_wrap(ui, "A friend pastes the link in the launcher: Library → Import. In a browser the link also works.", 13.0, FAINT);
        }
        if let Some(l) = x.done.as_ref().and_then(|d| d["manual"].as_array()).filter(|l| !l.is_empty()) {
            let l: Vec<&str> = l.iter().filter_map(|m| m.as_str()).collect();
            notice_box(ui, "alert", &format!("Friends have to add these files themselves, because they do not come from Modrinth or CurseForge: {}.", l.join(", ")), false);
        }
        if github {
            field(ui, &mut x.note, if old.is_object() { "What is new? (optional, friends will see it)" } else { "A few words about the pack (optional, friends will see it)" }, 0.0);
            check_row(ui, &mut x.config, "Include mod settings (the config folder)");
            text_wrap(ui, if x.config { "Careful: some mods keep passwords or private server addresses in their settings, and everyone with the link can read them." } else { "The list is public: the name of the pack, its mods and your GitHub name are visible to anyone. Worlds, screenshots and your nickname are never sent." }, 13.0, if x.config { EMBER } else { FAINT });
        }
        if !x.err.is_empty() {
            notice_box(ui, "alert", &x.err, true);
        }
        modal_foot(ui, |ui| {
            if !github {
                if btn("Connect GitHub").icon("external").primary().show(ui).clicked() {
                    act = 3;
                }
            } else if btn(if x.busy { "Sharing…" } else if old.is_object() { "Send changes to friends" } else { "Create a link" }).icon("cloud-up").primary().enabled(!x.busy).show(ui).clicked() {
                act = 1;
            }
            if github && old.is_object() && btn("Stop sharing").icon("trash").danger().enabled(!x.busy).show(ui).clicked() {
                act = 2;
            }
            if btn("Close").ghost().show(ui).clicked() {
                act = 4;
            }
        });
    });
    if copied {
        app.sh.toast("Link copied.", "ok");
    }
    match act {
        1 => {
            x.busy = true;
            x.err.clear();
            app.sh.call(&format!("fr_pub:{}", x.id), "share:publish", json!({"id": x.id, "note": x.note, "config": x.config}));
        }
        2 => {
            x.busy = true;
            app.sh.call("fr_stop", "share:stop", json!({"id": x.id}));
        }
        3 => app.sh.goto = Some(View::Saves),
        _ => {}
    }
    if act < 3 && !closed {
        app.views.fr.share = Some(x);
    }
}

fn names(v: &Value, max: usize) -> String {
    let l: Vec<&str> = v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
    if l.len() > max { format!("{}, +{}", l[..max].join(", "), l.len() - max) } else { l.join(", ") }
}

fn preview(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(x) = app.views.fr.preview.take() else { return };
    let have = x.data.as_ref().and_then(|d| app.sh.instances.iter().find(|i| i["share"]["user"] == d["user"] && i["share"]["slug"] == d["slug"])).map(|i| s(i, "id").to_string());
    let mut act = 0;
    let closed = modal(ctx, "m_preview", 760.0, |ui| {
        let Some(d) = &x.data else {
            h2(ui, "Pack from a friend", 24.0);
            if x.err.is_empty() {
                text(ui, "Looking at the pack…", 14.0, MUTED);
            } else {
                notice_box(ui, "alert", &x.err, true);
            }
            modal_foot(ui, |ui| {
                if btn("Close").ghost().show(ui).clicked() {
                    act = 2;
                }
            });
            return;
        };
        h2(ui, s(d, "name"), 24.0);
        text(ui, format!("Shared by {} (GitHub account), version {}", s(d, "user"), n(d, "version")), 14.0, MUTED);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            chip(ui, s(d, "mc"), ChipKind::Accent);
            chip(ui, &loader_label(d), ChipKind::Diamond);
            for (k, one, many) in [("mods", "mod", "mods"), ("shaders", "shader", "shaders"), ("resourcepacks", "resource pack", "resource packs")] {
                if n(d, k) > 0 {
                    chip(ui, &plural(n(d, k), one, many), ChipKind::Plain);
                }
            }
            chip(ui, &fmt_bytes(n(d, "size") as f64), ChipKind::Plain);
        });
        if !s(d, "note").is_empty() {
            text_wrap(ui, format!("“{}”", s(d, "note")), 14.0, TEXT);
        }
        if n(d, "mods") > 0 {
            text_wrap(ui, names(&d["names"], 24), 13.0, MUTED);
        }
        if d["manual"].as_array().is_some_and(|m| !m.is_empty()) {
            notice_box(ui, "info", &format!("These files are not on Modrinth or CurseForge – ask your friend for them: {}.", names(&d["manual"], 12)), false);
        }
        if have.is_some() {
            notice_box(ui, "info", "You already have this pack. Installing it again makes a second, separate copy.", false);
        }
        text_wrap(ui, "Install only packs from people you trust: a mod is a program with full access to your computer. The files come only from Modrinth and CurseForge, and each one is checked.", 13.0, FAINT);
        modal_foot(ui, |ui| {
            if btn("Install").icon("download").primary().show(ui).clicked() {
                act = 1;
            }
            if have.is_some() && btn("Open the one I have").icon("cube").show(ui).clicked() {
                act = 3;
            }
            if btn("Cancel").ghost().show(ui).clicked() {
                act = 2;
            }
        });
    });
    match act {
        1 => {
            app.sh.call("fr_inst", "share:install", json!({"link": x.link, "name": x.data.as_ref().map(|d| s(d, "name")).unwrap_or("")}));
            app.sh.goto = Some(View::Library);
        }
        3 => app.sh.goto = have.map(View::Instance),
        _ => {}
    }
    if act == 0 && !closed {
        app.views.fr.preview = Some(x);
    }
}

fn update(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(id) = app.views.fr.upd.clone() else { return };
    let Some(d) = app.views.fr.news.get(&id).cloned() else { return };
    let mut act = 0;
    let closed = modal(ctx, "m_friendupd", 760.0, |ui| {
        h2(ui, &format!("Update from {}", s(&d, "user")), 24.0);
        if !s(&d, "note").is_empty() {
            text_wrap(ui, format!("“{}”", s(&d, "note")), 14.0, TEXT);
        }
        let mut any = false;
        for (k, label, ic, col) in [("added", "New", "plus", OK), ("changed", "Newer versions", "arrow-up", DIAMOND), ("removed", "Going away", "trash", EMBER)] {
            let l = d[k].as_array().map(|a| a.len()).unwrap_or(0);
            if l == 0 {
                continue;
            }
            any = true;
            ui.horizontal(|ui| {
                paint_icon(ui, Rect::from_min_size(ui.cursor().min, vec2(20.0, 20.0)), ic, col);
                ui.add_space(28.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    text_bold(ui, format!("{} ({l})", super::super::i18n::tr(label)), 14.0, TEXT);
                    text_wrap(ui, names(&d[k], 30), 13.0, MUTED);
                });
            });
        }
        if !any {
            text(ui, "The mods stay the same, only settings or versions of the game change.", 14.0, MUTED);
        }
        text_wrap(ui, "A snapshot is taken first, so you can always go back.", 13.0, FAINT);
        modal_foot(ui, |ui| {
            if btn("Update now").icon("arrow-up").primary().show(ui).clicked() {
                act = 1;
            }
            if btn("Not now").ghost().show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        app.sh.call(&format!("fr_upd:{id}"), "share:update", json!({"id": id}));
    }
    if act != 0 || closed {
        app.views.fr.upd = None;
    }
}

fn fps(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut x) = app.views.fr.fps.take() else { return };
    let mut act = 0;
    let closed = modal(ctx, "m_fps", 760.0, |ui| {
        h2(ui, "More FPS", 24.0);
        text_wrap(ui, "Well-known mods that make the game run smoother without changing how it plays. You can also use them when playing on servers, and remove them at any time.", 14.0, MUTED);
        match &x.list {
            None if x.err.is_empty() => {
                text(ui, "Checking what fits your version of the game…", 14.0, MUTED);
            }
            None => notice_box(ui, "info", &x.err, false),
            Some(l) => {
                ui.spacing_mut().item_spacing.y = 8.0;
                for r in l {
                    let slug = s(r, "slug").to_string();
                    let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
                    glass(ui.painter(), row, 9.0);
                    let can = s(r, "state") == "add";
                    let mut on = x.sel.contains(&slug);
                    let cb = Rect::from_center_size(pos2(row.left() + 28.0, row.center().y), vec2(22.0, 22.0));
                    if can {
                        paint_checkbox(ui, cb, on, resp.hovered());
                    } else {
                        paint_icon(ui, cb.shrink(2.0), if s(r, "state") == "have" { "check" } else { "info" }, if s(r, "state") == "have" { OK } else { FAINT });
                    }
                    let g = one_line(ui.painter(), s(r, "name"), bold(14.5), if can { TEXT } else { MUTED }, 380.0);
                    ui.painter().galley(pos2(row.left() + 54.0, row.top() + 9.0), g, TEXT);
                    let g = one_line(ui.painter(), &super::super::i18n::tr(s(r, "what")), body(12.5), FAINT, 420.0);
                    ui.painter().galley(pos2(row.left() + 54.0, row.top() + 30.0), g, FAINT);
                    let st = match s(r, "state") { "have" => "installed".to_string(), "none" => "no version for this game".into(), _ => fmt_bytes(n(r, "size") as f64) };
                    let g = one_line(ui.painter(), &super::super::i18n::tr(&st), body(12.5), MUTED, 200.0);
                    ui.painter().galley(pos2(row.right() - 18.0 - g.size().x, row.center().y - g.size().y / 2.0), g, MUTED);
                    if can && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        on = !on;
                        if on {
                            x.sel.insert(slug);
                        } else {
                            x.sel.remove(&slug);
                        }
                    }
                }
                ui.spacing_mut().item_spacing.y = 18.0;
                text_wrap(ui, "A snapshot is taken first, so you can always go back.", 13.0, FAINT);
            }
        }
        modal_foot(ui, |ui| {
            if x.list.is_some() && btn("Add selected").icon("plus").primary().enabled(!x.sel.is_empty()).show(ui).clicked() {
                act = 1;
            }
            if btn("Close").ghost().show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        app.sh.call(&format!("fr_add:{}", x.id), "fps:apply", json!({"id": x.id, "slugs": x.sel}));
    }
    if act == 0 && !closed {
        app.views.fr.fps = Some(x);
    }
}
