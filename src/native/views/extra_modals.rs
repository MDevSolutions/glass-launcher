//! Export, import, crash diagnosis and launcher update dialogs.
use egui::{pos2, vec2, Color32, Rect, Sense, Ui};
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
        "xm_report" => {
            if let Some(t) = v["data"].as_str().filter(|_| ok) {
                if let Some(c) = app.sh.core.ctx.lock().unwrap().as_ref() {
                    c.copy_text(t.to_string());
                }
                app.sh.toast("Report copied. Your names, folders and addresses were removed from it.", "ok");
            } else {
                app.sh.toast(err, "error");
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
    if !dropped.is_empty() {
        super::safety::dropped(app, dropped);
    }
    export(app, ctx);
    import(app, ctx);
    crash(app, ctx);
    update(app, ctx);
}

fn export(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut e) = app.views.extra.export.take() else { return };
    let mut act = 0;
    let closed = modal(ctx, "m_export", 520.0, |ui| {
        h2(ui, &format!("Export: {}", e.name), 24.0);
        // `.exp-opts`: column, gap 14
        ui.spacing_mut().item_spacing.y = 14.0;
        segmented(ui, &[("glass", "Glass (.zip)".into()), ("mrpack", "Modrinth (.mrpack)".into())], &mut e.fmt, false);
        ui.horizontal(|ui| {
            ui.add_space(0.0);
            text_wrap(ui, if e.fmt == "glass" { "The launcher’s full format – keeps the mod list, settings and (optionally) worlds. Best for moving between your own computers." } else { "A standard read by the Modrinth App, Prism, ATLauncher and others. CurseForge mods are included in the pack as files." }, 13.0, MUTED);
        });
        check_row(ui, &mut e.light, "Light file – without mods that can be downloaded from the internet");
        if e.fmt == "glass" {
            check_row(ui, &mut e.saves, "Include worlds (saves)");
        }
        ui.spacing_mut().item_spacing.y = 18.0;
        modal_foot(ui, |ui| {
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
    let closed = modal(ctx, "m_import", 760.0, |ui| {
        h2(ui, "Import instance", 24.0);
        // `.imp-body`: column, gap 14
        ui.spacing_mut().item_spacing.y = 14.0;
        if super::friends::link_row(app, ui) {
            act = Some(("close", String::new()));
        }
        match &i.list {
            None => {
                ui.horizontal(|ui| {
                    text(ui, "Looking for files to import…", 13.0, MUTED);
                });
            }
            Some(l) => {
                {
                    let mut job = egui::text::LayoutJob::single_section(crate::native::i18n::tr("Choose a file (a Glass export .zip, .mrpack, a CurseForge pack .zip) or an instance folder of another launcher – or simply drag it onto the launcher window. Instances found automatically (CurseForge App, Modrinth App, Prism, MultiMC, GDLauncher, .minecraft) appear below. They are copied, the originals stay untouched.").into_owned(), egui::TextFormat { font_id: body(14.0), color: MUTED, line_height: Some(21.0), ..Default::default() });
                    job.wrap.max_width = ui.available_width() + 4.0;
                    let g = ui.painter().layout_job(job);
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
                    ui.painter().galley(r.min, g, MUTED);
                }
                if l.is_empty() {
                    empty_small(ui, false, "download", "Nothing here yet", "Use “Choose file…” or drag a pack onto the launcher window.", None);
                } else {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        for c in l {
                            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::hover());
                            let hov = ui.rect_contains_pointer(row);
                            glass(ui.painter(), row, 9.0);
                            if hov {
                                ui.painter().rect_stroke(row, 9u8, egui::Stroke::new(1.0, rgba(154, 123, 255, 0.35)), egui::StrokeKind::Inside);
                            }
                            let lg = Rect::from_min_size(pos2(row.left() + 11.0, row.top() + 11.0), vec2(46.0, 46.0));
                            sink(ui.painter(), lg, 7.0, FIELD_BG);
                            paint_icon(ui, Rect::from_center_size(lg.center(), vec2(22.0, 22.0)), "cube", DIAMOND);
                            let mx = row.left() + 71.0;
                            let mw = row.width() - 71.0 - 14.0 - 81.4 - 14.0;
                            let mut job = egui::text::LayoutJob::single_section(s(c, "name").to_string(), egui::TextFormat { font_id: heading(15.0), color: TEXT, ..Default::default() });
                            job.wrap = egui::text::TextWrapping { max_width: mw, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                            let g = ui.painter().layout_job(job);
                            ui.painter().galley(pos2(mx, row.top() + 15.1 + (18.0 - g.size().y) / 2.0 + 0.5), g, TEXT);
                            let mut job = egui::text::LayoutJob::single_section(if n(c, "worlds") > 0 { format!("{} · {}", crate::native::i18n::tr(s(c, "label")), crate::native::i18n::tr(&plural(n(c, "worlds"), "world", "worlds"))) } else { crate::native::i18n::tr(s(c, "label")).into_owned() }, egui::TextFormat { font_id: body(12.5), color: FAINT, ..Default::default() });
                            job.wrap = egui::text::TextWrapping { max_width: mw, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                            let g = ui.painter().layout_job(job);
                            ui.painter().galley(pos2(mx, row.top() + 34.0 + (18.0 - g.size().y) / 2.0), g, FAINT);
                            let mut bc = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(row.left(), row.top() + 1.0), pos2(row.right() - 15.0, row.bottom() - 1.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
                            if btn("Import").primary().show(&mut bc).clicked() {
                                act = Some(("import", s(c, "path").to_string()));
                            }
                        }
                    });
                }
            }
        }
        // `.imp-foot`: tools on the left, Close on the right
        modal_foot(ui, |ui| {
            if btn("Close").ghost().show(ui).clicked() {
                act = Some(("close", String::new()));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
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
            });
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
    let closed = modal(ctx, "m_crash", 760.0, |ui| {
        // `.crash-head`: 52px icon + title/subtitle, gap 16
        let w = ui.available_width();
        let (hr, _) = ui.allocate_exact_size(vec2(w, 57.0), Sense::hover());
        let ir = Rect::from_min_size(pos2(hr.left(), hr.top() + 2.5), vec2(52.0, 52.0));
        ui.painter().rect_filled(ir, 12u8, rgba(255, 107, 134, 0.14));
        ui.painter().rect_stroke(ir, 12u8, egui::Stroke::new(1.0, rgba(255, 107, 134, 0.35)), egui::StrokeKind::Inside);
        paint_icon(ui, Rect::from_center_size(ir.center(), vec2(28.0, 28.0)), "alert", Color32::from_rgb(0xff, 0x6b, 0x86));
        let g = ui.painter().layout_no_wrap(super::super::i18n::tr("The game crashed").into_owned(), heading(24.0), TEXT);
        ui.painter().galley(pos2(hr.left() + 68.0, hr.top() + (36.0 - g.size().y) / 2.0), g, TEXT);
        let code = rep.get("code").and_then(|x| x.as_i64()).map(|c| if crate::native::i18n::is_polish() { format!(" · kod wyjścia {c}") } else { format!(" · exit code {c}") }).unwrap_or_default();
        let g = ui.painter().layout_no_wrap(format!("{}{code}", s(&c, "name")), body(14.0), MUTED);
        ui.painter().galley(pos2(hr.left() + 68.0, hr.top() + 36.0 + (21.0 - g.size().y) / 2.0), g, MUTED);
        let finds: Vec<Value> = rep["findings"].as_array().cloned().unwrap_or_default().into_iter().filter(|f| s(f, "id") != "report").collect();
        if finds.is_empty() {
            text_wrap(ui, "I could not find a specific cause. The end of the game log is below.", 14.0, MUTED);
        }
        // `.findings`: column, gap 12
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            for f in &finds {
                let fw = ui.available_width();
                let acts: Vec<Value> = f["actions"].as_array().cloned().unwrap_or_default();
                let det_h = {
                    let mut job = egui::text::LayoutJob::single_section(crate::native::i18n::tr(s(f, "detail")).into_owned(), egui::TextFormat { font_id: body(14.0), color: MUTED, line_height: Some(21.0), ..Default::default() });
                    job.wrap.max_width = fw - 38.0 + 4.0;
                    ui.painter().layout_job(job)
                };
                let body_h = 19.0 + 4.0 + det_h.size().y;
                let total = 16.0 + body_h + if acts.is_empty() { 0.0 } else { 12.0 + 43.0 } + 15.0;
                let (rect, _) = ui.allocate_exact_size(vec2(fw, total), Sense::hover());
                glass(ui.painter(), rect, 10.0);
                let bc = match s(f, "severity") { "error" => Color32::from_rgb(0xff, 0x6b, 0x86), "warn" => Color32::from_rgb(0xff, 0xa1, 0x61), _ => FAINT };
                {
                    let clip = ui.painter().with_clip_rect(Rect::from_min_size(rect.min, vec2(3.0, rect.height())));
                    clip.rect_stroke(rect, 10u8, egui::Stroke::new(3.0, bc), egui::StrokeKind::Inside);
                }
                let x = rect.left() + 19.0;
                let g = ui.painter().layout_no_wrap(super::super::i18n::tr(s(f, "title")).into_owned(), bold(14.0), TEXT);
                ui.painter().galley(pos2(x, rect.top() + 16.0 + (19.0 - g.size().y) / 2.0), g, TEXT);
                ui.painter().galley(pos2(x, rect.top() + 16.0 + 23.0), det_h, MUTED);
                if !acts.is_empty() {
                    let by = rect.top() + 16.0 + body_h + 12.0;
                    let mut ch = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, by), vec2(fw - 38.0, 43.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    ch.spacing_mut().item_spacing.x = 10.0;
                    for (i, a) in acts.iter().enumerate() {
                        let b_ = btn(s(a, "label"));
                        if (if i == 0 { b_.primary() } else { b_ }).show(&mut ch).clicked() {
                            doit = Some(a.clone());
                        }
                    }
                }
            }
        });
        if let Some(t) = rep["tail"].as_array().filter(|t| !t.is_empty()) {
            // `<details class="diff">`
            let open_id = ui.id().with("crash_log_open");
            let mut open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
            let txt: Vec<&str> = t.iter().filter_map(|x| x.as_str()).collect();
            let w = ui.available_width();
            let log_h = if open { 10.0 + (txt.len() as f32) * 17.0 + 24.0 } else { 0.0 };
            let (rect, _) = ui.allocate_exact_size(vec2(w, 47.0 + log_h), Sense::hover());
            ui.painter().rect_filled(rect, 10u8, white(0.04));
            ui.painter().rect_stroke(rect, 10u8, egui::Stroke::new(1.0, white(0.10)), egui::StrokeKind::Inside);
            let sr = Rect::from_min_size(pos2(rect.left() + 13.0, rect.top() + 5.0), vec2(w - 26.0, 37.0));
            let resp = ui.interact(sr, ui.id().with("crash_sum"), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                open = !open;
                ui.data_mut(|d| d.insert_temp(open_id, open));
            }
            let g = ui.painter().layout_no_wrap(super::super::i18n::tr("End of the game log").into_owned(), bold(14.0), TEXT);
            ui.painter().galley(pos2(sr.left(), sr.center().y - g.size().y / 2.0), g, TEXT);
            if open {
                let lr = Rect::from_min_size(pos2(rect.left() + 13.0, rect.top() + 47.0), vec2(w - 26.0, log_h - 10.0));
                ui.painter().rect_filled(lr, 8u8, Color32::from_rgb(0x0b, 0x0d, 0x1c));
                for (k, l) in txt.iter().enumerate() {
                    let g = ui.painter().layout_no_wrap(l.to_string(), egui::FontId::new(11.5, egui::FontFamily::Monospace), MUTED);
                    ui.painter().galley(pos2(lr.left() + 10.0, lr.top() + 12.0 + k as f32 * 17.0), g, MUTED);
                }
            }
        }
        modal_foot(ui, |ui| {
            if btn("Close").ghost().show(ui).clicked() {
                close = true;
            }
            if btn("Snapshots").icon("history").show(ui).clicked() {
                go_snap = true;
            }
            if btn("Copy report").icon("copy").show(ui).clicked() {
                doit = Some(json!({"kind": "copyReport"}));
            }
            if rep["findings"].as_array().map(|a| a.iter().any(|f| s(f, "id") == "report")).unwrap_or(false) && btn("Crash report").icon("folder").show(ui).clicked() {
                doit = Some(json!({"kind": "openCrash"}));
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
                app.sh.call(&format!("sf_repair:{id}"), "instance:repair", json!({"id": id}));
                close = true;
            }
            "addDeps" => {
                app.sh.call(&format!("fr_add:{id}"), "crash:addDeps", json!({"id": id, "deps": arg["deps"]}));
                close = true;
            }
            "restore" => {
                app.sh.call("xm_crash_do", "snapshot:restore", json!({"id": id, "snapshot": arg["snapshot"]}));
                close = true;
            }
            "copyReport" => app.sh.call("xm_report", "crash:text", json!({"id": id, "code": rep["code"]})),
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
    let closed = modal(ctx, "m_update", 520.0, |ui| {
        h2(ui, &format!("New version {}", s(&u, "latest")), 24.0);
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
