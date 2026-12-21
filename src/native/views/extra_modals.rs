//! Export, import, crash diagnosis and launcher update dialogs.
use egui::Ui;
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, View};
use super::common::*;
use super::settings::{fmt_bytes, fmt_gb};

pub struct Export {
    pub id: String,
    pub name: String,
    pub fmt: String,
    pub light: bool,
    pub saves: bool,
}

#[derive(Default)]
pub struct Import {
    pub list: Option<Vec<Value>>,
}

#[derive(Default)]
pub struct Extra {
    pub export: Option<Export>,
    pub import: Option<Import>,
    pub crash: Option<Value>,
    pub upd: Option<Value>,
    pub upd_status: String,
    pub upd_busy: bool,
    pub upd_done: bool,
}

pub fn on_event(app: &mut GlassApp, name: &str, p: Value) {
    match name {
        "crash" => app.views.extra.crash = Some(p),
        "app:update" => {
            app.sh.toast(format!("A new launcher version is available: {}.", s(&p, "latest")), "info");
            app.views.extra.upd = Some(p);
        }
        _ => {}
    }
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("").to_string();
    let x = &mut app.views.extra;
    match key {
        "xm_scan" => {
            if let Some(i) = x.import.as_mut() {
                i.list = Some(if ok { v["data"].as_array().cloned().unwrap_or_default() } else { vec![] });
            }
        }
        "xm_export" => {
            if ok {
                let p = s(&v["data"], "path").rsplit(['/', '\\']).next().unwrap_or("").to_string();
                app.sh.toast(format!("Done: {p} ({}).", fmt_bytes(v["data"]["size"].as_f64().unwrap_or(0.0))), "ok");
                app.sh.call("noop", "transfer:openFolder", json!({"which": "export"}));
            } else {
                app.sh.toast(err, "error");
            }
        }
        "xm_import" => {
            if ok {
                app.sh.toast(format!("Imported “{}”.", s(&v["data"]["instance"], "name")), "ok");
                app.sh.goto = Some(View::Library);
            } else {
                app.sh.toast(err, "error");
            }
        }
        "xm_pick" => {
            if ok {
                if let Some(p) = v["data"].as_str().filter(|p| !p.is_empty()) {
                    app.views.extra.import = None;
                    app.sh.call("xm_import", "transfer:import", json!({"path": p}));
                }
            }
        }
        "xm_upd_inst" => {
            x.upd_busy = false;
            if ok {
                x.upd_done = true;
                x.upd_status = format!("Version {} installed. Restart the launcher to use it.", s(&v["data"], "version"));
            } else {
                x.upd_status = err;
            }
        }
        "xm_crash_do" => {
            if ok {
                app.sh.toast(v["data"].as_str().unwrap_or("Done.").to_string(), "ok");
            } else {
                app.sh.toast(err, "error");
            }
        }
        _ => {}
    }
}

pub fn open_export(app: &mut GlassApp, id: &str) {
    let name = app.sh.instances.iter().find(|i| s(i, "id") == id).map(|i| s(i, "name").to_string()).unwrap_or_default();
    app.views.extra.export = Some(Export { id: id.into(), name, fmt: "glass".into(), light: true, saves: false });
}

pub fn show(app: &mut GlassApp, ctx: &egui::Context) {
    if app.views.open_import {
        app.views.open_import = false;
        app.views.extra.import = Some(Import::default());
        app.sh.call("xm_scan", "transfer:scan", json!({}));
    }
    // files dropped on the window
    let dropped: Vec<String> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().display().to_string()).collect());
    if let Some(p) = dropped.first() {
        app.sh.call("xm_import", "transfer:import", json!({"path": p}));
    }
    export(app, ctx);
    import(app, ctx);
    crash(app, ctx);
    update(app, ctx);
}

fn export(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut e) = app.views.extra.export.take() else { return };
    let mut act = 0;
    let closed = modal(ctx, "m_export", 540.0, |ui| {
        h2(ui, &format!("Export: {}", e.name), 20.0);
        segmented(ui, &[("glass", "Glass (.zip)".into()), ("mrpack", "Modrinth (.mrpack)".into())], &mut e.fmt, false);
        text_wrap(ui, if e.fmt == "glass" { "The launcher’s full format – keeps the mod list, settings and (optionally) worlds. Best for moving between your own computers." } else { "A standard read by the Modrinth app and other launchers." }, 13.0, MUTED);
        ui.horizontal(|ui| {
            checkbox(ui, &mut e.light);
            text(ui, "Light file – without mods that can be downloaded from the internet", 13.5, TEXT);
        });
        if e.fmt == "glass" {
            ui.horizontal(|ui| {
                checkbox(ui, &mut e.saves);
                text(ui, "Include worlds (saves)", 13.5, TEXT);
            });
        }
        ui.horizontal(|ui| {
            if btn("Export").icon("arrow-up").primary().show(ui).clicked() {
                act = 1;
            }
            if btn("Cancel").ghost().show(ui).clicked() {
                act = 2;
            }
        });
    });
    if act == 1 {
        app.sh.call("xm_export", "transfer:export", json!({"id": e.id, "format": e.fmt, "light": e.light, "saves": e.saves}));
    }
    if act == 0 && !closed {
        app.views.extra.export = Some(e);
    }
}

fn import(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(i) = app.views.extra.import.take() else { return };
    let mut act: Option<(&str, String)> = None;
    let closed = modal(ctx, "m_import", 640.0, |ui| {
        h2(ui, "Import instance", 20.0);
        text_wrap(ui, "Choose a file (a Glass export .zip, .mrpack, a CurseForge pack .zip) or a Prism/MultiMC instance folder – or simply drag it onto the launcher window.", 13.5, MUTED);
        match &i.list {
            None => {
                text(ui, "Looking for files to import…", 13.5, MUTED);
            }
            Some(l) if l.is_empty() => {
                text(ui, "Nothing here yet. Use “Choose file…” or drag a pack onto the launcher window.", 13.5, FAINT);
            }
            Some(l) => {
                for c in l {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            text_bold(ui, s(c, "name").to_string(), 14.0, TEXT);
                            text(ui, s(c, "label").to_string(), 12.0, FAINT);
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if btn("Import").primary().small().show(ui).clicked() {
                                act = Some(("import", s(c, "path").to_string()));
                            }
                        });
                    });
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if btn("Choose file…").icon("download").primary().show(ui).clicked() {
                act = Some(("pick", "file".into()));
            }
            if btn("Choose folder…").icon("folder").show(ui).clicked() {
                act = Some(("pick", "folder".into()));
            }
            if btn("Open drop folder").icon("folder").show(ui).clicked() {
                act = Some(("drop", String::new()));
            }
            if btn("").icon("refresh").ghost().show(ui).clicked() {
                act = Some(("scan", String::new()));
            }
            if btn("Close").show(ui).clicked() {
                act = Some(("close", String::new()));
            }
        });
    });
    let mut keep = !closed;
    match act {
        Some(("import", p)) => {
            app.sh.call("xm_import", "transfer:import", json!({"path": p}));
            keep = false;
        }
        Some(("pick", k)) => app.sh.call("xm_pick", "dialog:pick", json!({"kind": k})),
        Some(("drop", _)) => app.sh.call("noop", "transfer:openFolder", json!({"which": "import"})),
        Some(("scan", _)) => app.sh.call("xm_scan", "transfer:scan", json!({})),
        Some(("close", _)) => keep = false,
        _ => {}
    }
    if keep {
        app.views.extra.import = Some(i);
    }
}

fn crash(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(c) = app.views.extra.crash.clone() else { return };
    let id = s(&c, "id").to_string();
    let rep = c["report"].clone();
    let mut doit: Option<Value> = None;
    let mut close = false;
    let mut go_snap = false;
    let closed = modal(ctx, "m_crash", 680.0, |ui| {
        h2(ui, "The game crashed", 21.0);
        let code = rep.get("code").and_then(|x| x.as_i64()).map(|c| format!(" · exit code {c}")).unwrap_or_default();
        text(ui, format!("{}{code}", s(&c, "name")), 13.0, MUTED);
        let finds: Vec<Value> = rep["findings"].as_array().cloned().unwrap_or_default().into_iter().filter(|f| s(f, "id") != "report").collect();
        if finds.is_empty() {
            text_wrap(ui, "I could not find a specific cause. The end of the game log is below.", 13.5, MUTED);
        }
        for f in &finds {
            panel(ui, 14.0, |ui| {
                text_bold(ui, s(f, "title").to_string(), 14.5, if s(f, "severity") == "error" { Color32Danger::c() } else { TEXT });
                text_wrap(ui, s(f, "detail").to_string(), 13.0, MUTED);
                ui.horizontal_wrapped(|ui| {
                    for (i, a) in f["actions"].as_array().cloned().unwrap_or_default().iter().enumerate() {
                        let b_ = btn(s(a, "label"));
                        if (if i == 0 { b_.primary() } else { b_ }).show(ui).clicked() {
                            doit = Some(a.clone());
                        }
                    }
                });
            });
        }
        if let Some(t) = rep["tail"].as_array().filter(|t| !t.is_empty()) {
            text_bold(ui, "End of the game log", 13.0, TEXT);
            let txt: Vec<&str> = t.iter().filter_map(|x| x.as_str()).collect();
            egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                ui.label(egui::RichText::new(txt.join("\n")).font(egui::FontId::new(11.0, egui::FontFamily::Monospace)).color(MUTED));
            });
        }
        ui.horizontal_wrapped(|ui| {
            if rep["findings"].as_array().map(|a| a.iter().any(|f| s(f, "id") == "report")).unwrap_or(false) && btn("Crash report").icon("folder").show(ui).clicked() {
                doit = Some(json!({"kind": "openCrash"}));
            }
            if btn("Roll back changes (snapshots)").icon("history").show(ui).clicked() {
                go_snap = true;
            }
            if btn("Close").ghost().show(ui).clicked() {
                close = true;
            }
        });
    });
    if let Some(a) = doit {
        let arg = &a["arg"];
        match s(&a, "kind") {
            "ram" => {
                app.sh.call("xm_crash_do", "instance:update", json!({"id": id, "patch": {"ram": arg["mb"]}}));
                app.sh.toast(format!("Set {} of RAM. Try launching the game again.", fmt_gb(arg["mb"].as_f64().unwrap_or(4096.0))), "ok");
                close = true;
            }
            "repair" => {
                app.sh.call("repair", "instance:repair", json!({"id": id}));
                close = true;
            }
            "search" => {
                app.views.disc.kind = "mod".into();
                app.views.disc.query = s(arg, "query").to_string();
                app.views.disc.key.clear();
                app.sh.goto = Some(View::Discover);
                close = true;
            }
            "disable" => app.sh.call("xm_crash_do", "mods:toggle", json!({"id": id, "folder": "mods", "fileName": s(arg, "fileName"), "enabled": false})),
            "clearJavaArgs" => {
                app.sh.call("xm_crash_do", "instance:update", json!({"id": id, "patch": {"javaArgs": ""}}));
                close = true;
            }
            "openCrash" => app.sh.call("noop", "crash:openReport", json!({"id": id, "what": "crash"})),
            "openLogs" => app.sh.call("noop", "crash:openReport", json!({"id": id, "what": "logs"})),
            "openMods" => {
                app.sh.goto = Some(View::Instance(id.clone()));
                close = true;
            }
            _ => {}
        }
    }
    if go_snap {
        app.views.inst.id.clear();
        app.sh.goto = Some(View::Instance(id.clone()));
        close = true;
    }
    if closed || close {
        app.views.extra.crash = None;
    }
}

struct Color32Danger;
impl Color32Danger {
    fn c() -> egui::Color32 {
        egui::Color32::from_rgb(0xff, 0x9f, 0xb0)
    }
}

fn update(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(u) = app.views.extra.upd.clone() else { return };
    if !app.views.extra.upd_busy && app.views.extra.upd_status.is_empty() && !b(&u, "open") {
        // opened explicitly via `open_update`; a plain event only keeps it for the Settings page
        return;
    }
    let mut act = 0;
    let busy = app.views.extra.upd_busy;
    let done = app.views.extra.upd_done;
    let status = app.views.extra.upd_status.clone();
    let task = app.sh.task.clone();
    let closed = modal(ctx, "m_update", 620.0, |ui| {
        h2(ui, &format!("New version {}", s(&u, "latest")), 21.0);
        let size = if n(&u, "size") > 0 { format!(" · download {}", fmt_bytes(n(&u, "size") as f64)) } else { String::new() };
        text(ui, format!("Current version: {}{size}", s(&u, "current")), 13.0, MUTED);
        let notes = s(&u, "notes").trim().to_string();
        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            text_wrap(ui, if notes.is_empty() { "No release notes." } else { &notes }, 12.5, MUTED);
        });
        if !b(&u, "installable") {
            text_wrap(ui, "This release has no verifiable package, so the launcher will not install it by itself. Download it manually from the release page.", 13.0, MUTED);
        }
        if busy {
            if let Some(t) = &task {
                bar(ui, t["pct"].as_f64().unwrap_or(0.0) as f32, 0.0);
            }
            text(ui, "Downloading and verifying the package…", 13.0, MUTED);
        } else if !status.is_empty() {
            text_wrap(ui, status.clone(), 13.0, MUTED);
        }
        ui.horizontal_wrapped(|ui| {
            if btn("Release page").icon("external").show(ui).clicked() {
                act = 3;
            }
            if done {
                if btn("Restart now").icon("refresh").primary().show(ui).clicked() {
                    act = 4;
                }
            } else if b(&u, "installable") && btn("Update now").icon("download").primary().enabled(!busy).show(ui).clicked() {
                act = 1;
            }
            if btn(if done { "Close" } else { "Later" }).ghost().enabled(!busy).show(ui).clicked() {
                act = 2;
            }
        });
    });
    match act {
        1 => {
            app.views.extra.upd_busy = true;
            app.views.extra.upd_status.clear();
            app.sh.call("xm_upd_inst", "selfupdate:install", json!({}));
        }
        3 => {
            let url = if s(&u, "page").is_empty() { "https://github.com/MDevSolutions/glass-launcher/releases".to_string() } else { s(&u, "page").to_string() };
            app.sh.call("noop", "shell:external", json!({"url": url}));
        }
        4 => app.sh.call("noop", "selfupdate:restart", json!({})),
        _ => {}
    }
    if (act == 2 || closed) && !busy {
        if let Some(x) = app.views.extra.upd.as_mut() {
            x["open"] = json!(false);
        }
        app.views.extra.upd_status.clear();
    }
}

/// Opens the launcher update dialog for the given release info.
pub fn open_update(app: &mut GlassApp, mut u: Value) {
    u["open"] = json!(true);
    app.views.extra.upd = Some(u);
}

#[allow(dead_code)]
fn unused(_: &mut Ui) {}
