//! The player's own servers: list, creating, console, settings.
use std::collections::{HashMap, VecDeque};

use egui::{pos2, vec2, Rect, Sense, Ui, ViewportCommand};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, View};
use super::common::*;
use super::settings::fmt_gb;

/// Creating (`id` empty) or settings of an existing server.
struct Form {
    id: String,
    name: String,
    instance: String,
    world: String,
    ram: f64,
    port: String,
    online: bool,
    gamemode: String,
    difficulty: String,
    eula: bool,
    worlds: Vec<(String, String)>,
    asked: String,
    busy: bool,
    err: String,
}

#[derive(Default)]
pub struct HostedState {
    started: bool,
    list: Vec<Value>,
    lines: HashMap<String, VecDeque<String>>,
    form: Option<Form>,
    console: Option<String>,
    cmd: String,
    delete: Option<(String, String)>,
    close_ask: bool,
    hook: bool,
}

impl HostedState {
    pub fn on_event(&mut self, name: &str, p: &Value) {
        let id = s(p, "id");
        if name == "hosted:line" {
            let q = self.lines.entry(id.into()).or_default();
            q.push_back(s(p, "line").into());
            while q.len() > 400 {
                q.pop_front();
            }
        } else if let Some(h) = self.list.iter_mut().find(|h| s(h, "id") == id) {
            if b(p, "running") && !b(p, "ready") {
                self.lines.remove(id);
            }
            h["state"] = p.clone();
        }
    }
}

fn reload(app: &GlassApp) {
    app.sh.call("hs_list", "hosted:list", Value::Null);
}

pub fn open_create(app: &mut GlassApp, instance: &str) {
    let ms = app.sh.config["account"]["type"].as_str().is_some_and(|t| t != "offline");
    let used: Vec<i64> = app.views.host.list.iter().map(|h| n(h, "port")).collect();
    let port = (25565..25600).find(|p| !used.contains(p)).unwrap_or(25565);
    let instance = if instance.is_empty() { app.sh.instances.iter().max_by_key(|i| n(i, "lastPlayed")).map(|i| s(i, "id").to_string()).unwrap_or_default() } else { instance.to_string() };
    if instance.is_empty() {
        app.sh.toast("First create an instance.", "warn");
        return;
    }
    app.views.host.form = Some(Form { id: String::new(), name: String::new(), instance, world: String::new(), ram: (app.sh.total_ram as f64 / 4.0 / 512.0).floor().mul_add(512.0, 0.0).clamp(2048.0, 4096.0), port: port.to_string(), online: ms, gamemode: "survival".into(), difficulty: "normal".into(), eula: false, worlds: vec![], asked: String::new(), busy: false, err: String::new() });
}

fn open_settings(app: &mut GlassApp, h: &Value) {
    app.views.host.form = Some(Form { id: s(h, "id").into(), name: s(h, "name").into(), instance: s(h, "instance").into(), world: String::new(), ram: n(h, "ram") as f64, port: n(h, "port").to_string(), online: b(h, "onlineMode"), gamemode: String::new(), difficulty: String::new(), eula: true, worlds: vec![], asked: String::new(), busy: false, err: String::new() });
}

fn open_console(app: &mut GlassApp, id: &str) {
    app.views.host.console = Some(id.into());
    app.views.host.cmd.clear();
    app.sh.call(&format!("hs_lines:{id}"), "hosted:lines", json!({"id": id}));
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("").to_string();
    let d = &v["data"];
    let (kind, id) = key.split_once(':').unwrap_or((key, ""));
    match kind {
        "hs_list" if ok => app.views.host.list = d.as_array().cloned().unwrap_or_default(),
        "hs_lines" => {
            // a stopped server has no lines of its own any more: the last ones stay on screen
            if let Some(l) = d.as_array().filter(|l| !l.is_empty()) {
                app.views.host.lines.insert(id.into(), l.iter().filter_map(|x| x.as_str().map(String::from)).collect());
            }
        }
        "hs_worlds" => {
            if let Some(f) = app.views.host.form.as_mut().filter(|f| f.asked == id) {
                f.worlds = d["worlds"].as_array().into_iter().flatten().map(|w| (s(w, "folder").to_string(), s(w, "name").to_string())).collect();
            }
        }
        "hs_save" => {
            if ok {
                app.views.host.form = None;
                let l: Vec<&str> = d["skipped"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                if d["server"].is_object() {
                    app.sh.toast(if l.is_empty() { "The server is ready. Press Start.".to_string() } else { format!("The server is ready. Mods left out, because they only work in the game: {}.", l.len()) }, "ok");
                } else {
                    app.sh.toast("Saved.", "ok");
                }
                reload(app);
            } else if let Some(f) = app.views.host.form.as_mut() {
                f.busy = false;
                f.err = err;
            } else {
                app.sh.toast(err, "error");
            }
        }
        "hs_world" if ok => app.sh.toast(format!("World “{}” is in the instance now.", d.as_str().unwrap_or("")), "ok"),
        "hs_del" if ok => {
            app.sh.toast("The server was deleted.", "ok");
            reload(app);
        }
        _ => {
            if !ok {
                app.sh.toast(err, "error");
            }
            reload(app);
        }
    }
}

/// The section at the top of the Servers screen.
pub fn section(app: &mut GlassApp, ui: &mut Ui) {
    if !app.views.host.started {
        app.views.host.started = true;
        reload(app);
    }
    let list = app.views.host.list.clone();
    let mut create = false;
    panel(ui, 22.0, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width() - 210.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                h2(ui, "Your own server", 19.0);
                text_wrap(ui, if list.is_empty() { "Play together on your computer: the launcher sets up a server with the same mods as your instance. Friends in the same network just join." } else { "Runs on this computer. Closing the launcher saves the worlds and stops the servers." }, 13.5, MUTED);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                create = btn("Create a server").icon("plus").primary().show(ui).clicked();
            });
        });
        ui.spacing_mut().item_spacing.y = 10.0;
        for h in &list {
            row(app, ui, h);
        }
    });
    ui.add_space(26.0 - ui.spacing().item_spacing.y);
    if create {
        open_create(app, "");
    }
}

fn row(app: &mut GlassApp, ui: &mut Ui, h: &Value) {
    let id = s(h, "id").to_string();
    let st = &h["state"];
    let (run, ready, stopping) = (b(st, "running"), b(st, "ready"), b(st, "stopping"));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
    sink(ui.painter(), rect, 10.0, FIELD_BG);
    paint_icon(ui, Rect::from_center_size(pos2(rect.left() + 32.0, rect.center().y), vec2(24.0, 24.0)), "server", if ready { OK } else if run { EMBER } else { FAINT });
    let port = n(h, "port");
    let lan = format!("{}:{port}", if s(h, "ip").is_empty() { "localhost" } else { s(h, "ip") });
    let mut r = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(14.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    r.spacing_mut().item_spacing.x = 10.0;
    let more = btn("").icon("more").ghost().show(&mut r);
    let menu = ui.id().with(("hs_menu", &id));
    if more.clicked() {
        menu_open(ui.ctx(), menu, true);
    }
    if btn("Console").icon("console").show(&mut r).clicked() {
        open_console(app, &id);
    }
    if run {
        if btn("Stop").icon("stop").danger().enabled(!stopping).show(&mut r).clicked() {
            app.sh.call("hs_do", "hosted:stop", json!({"id": id}));
        }
        let free = app.sh.running.is_none() && app.sh.launching.is_none();
        if ready && inst_exists(app, h) && btn("Join").icon("play").primary().enabled(free).show(&mut r).clicked() {
            super::play(app, json!({"id": s(h, "instance"), "join": format!("localhost:{port}")}));
        }
    } else if btn("Start").icon("play").primary().show(&mut r).clicked() {
        app.sh.call("hs_do", "hosted:start", json!({"id": id}));
        open_console(app, &id);
        app.views.host.lines.remove(&id);
    }
    let (label, kind) = if stopping { ("stopping…", ChipKind::Warn) } else if ready { ("running", ChipKind::Ok) } else if run { ("starting…", ChipKind::Warn) } else { ("stopped", ChipKind::Plain) };
    let c = chip(&mut r, label, kind);
    let w = c.rect.left() - rect.left() - 60.0 - 12.0;
    let g = one_line(ui.painter(), s(h, "name"), heading(16.0), TEXT, w);
    ui.painter().galley(pos2(rect.left() + 60.0, rect.top() + 14.0), g, TEXT);
    let g = one_line(ui.painter(), &format!("{} · {} · {lan}", s(h, "mc"), loader_label(h)), body(12.5), MUTED, w);
    ui.painter().galley(pos2(rect.left() + 60.0, rect.top() + 39.0), g, MUTED);
    let items = [
        ("copy", "Copy the address".to_string(), false),
        ("sliders", "Server settings…".into(), false),
        ("arrow-down", "Copy the world to the instance".into(), false),
        ("folder", "Open the server folder".into(), false),
        ("trash", "Delete the server…".into(), true),
    ];
    match popup_menu(ui.ctx(), menu, more.rect, &items).map(|i| items[i].0) {
        Some("copy") => {
            ui.ctx().copy_text(lan);
            app.sh.toast("Address copied. It works in your home network.", "ok");
        }
        Some("folder") => app.sh.call("noop", "hosted:folder", json!({"id": id})),
        Some(_) if run => app.sh.toast("Stop the server first.", "warn"),
        Some("sliders") => open_settings(app, h),
        Some("arrow-down") => app.sh.call("hs_world", "hosted:worldOut", json!({"id": id})),
        Some("trash") => app.views.host.delete = Some((id, s(h, "name").into())),
        _ => {}
    }
}

fn inst_exists(app: &GlassApp, h: &Value) -> bool {
    app.sh.instances.iter().any(|i| s(i, "id") == s(h, "instance"))
}

pub fn show(app: &mut GlassApp, ctx: &egui::Context) {
    if app.sh.loaded && !app.views.host.hook {
        app.views.host.hook = true;
        match std::env::var("GLASS_MODAL").as_deref() {
            Ok("hostnew") => open_create(app, "fab"),
            Ok("hostlog") => open_console(app, "smp"),
            _ => {}
        }
    }
    // closing the window would end servers friends may be playing on
    if !app.views.safe.quit && ctx.input(|i| i.viewport().close_requested()) && app.sh.core.app.hosted.any() {
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        // with a running game the question about the game comes first
        app.views.host.close_ask = app.sh.running.is_none();
    }
    if app.views.host.close_ask {
        match ask_modal(ctx, "m_hs_close", "Stop the server and close?", &["Your server is running. Closing the launcher saves its world and disconnects everyone who plays on it.".to_string()], "Stop and close", true, Some("stop"), None, true) {
            Some(true) => {
                app.views.host.close_ask = false;
                app.views.safe.quit = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Some(false) => app.views.host.close_ask = false,
            None => {}
        }
    }
    form(app, ctx);
    console(app, ctx);
    if let Some((id, name)) = app.views.host.delete.clone() {
        if let Some(a) = ask_modal(ctx, "m_hs_del", &format!("Delete the server “{name}”?"), &["Its world and settings are deleted for good – this cannot be undone. If you want to keep the world, first use “Copy the world to the instance”.".to_string()], "Delete forever", true, Some("trash"), Some("I understand that the world of this server will be gone"), true) {
            if a {
                app.sh.call("hs_del", "hosted:delete", json!({"id": id}));
            }
            app.views.host.delete = None;
        }
    }
}

/// Two controls side by side, each with a label.
fn pair(ui: &mut Ui, a: &str, fa: impl FnOnce(&mut Ui), bl: &str, fb: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let w = (ui.available_width() - 16.0) / 2.0;
        let mut cell = |l: &str, f: Box<dyn FnOnce(&mut Ui) + '_>| {
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 0.0;
                clbl(ui, l);
                f(ui);
            });
        };
        cell(a, Box::new(fa));
        cell(bl, Box::new(fb));
    });
}

fn form(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(mut f) = app.views.host.form.take() else { return };
    let new = f.id.is_empty();
    if new && f.asked != f.instance {
        f.asked = f.instance.clone();
        f.world.clear();
        f.worlds.clear();
        app.sh.call(&format!("hs_worlds:{}", f.instance), "worlds:list", json!({"id": f.instance}));
    }
    let insts: Vec<(String, String)> = app.sh.instances.iter().map(|i| (s(i, "id").to_string(), format!("{} · {}", s(i, "name"), s(i, "mcVersion")))).collect();
    let max = (app.sh.total_ram as f64 * 0.75).clamp(2048.0, 32768.0);
    let mut act = 0;
    let closed = modal(ctx, "m_hosted", 760.0, |ui| {
        h2(ui, if new { "Create a server" } else { "Server settings" }, 24.0);
        // everything has to fit in the smallest window without scrolling much
        ui.spacing_mut().item_spacing.y = 11.0;
        let (name, inst, world, ram, port) = (&mut f.name, &mut f.instance, &mut f.world, &mut f.ram, &mut f.port);
        if new {
            pair(
                ui,
                "Same game and mods as",
                |ui| {
                    let items: Vec<(&str, String)> = insts.iter().map(|(i, l)| (i.as_str(), l.clone())).collect();
                    dropdown(ui, "hs_inst", &items, inst, 0.0);
                },
                "Server name",
                |ui| {
                    field(ui, name, "Name (optional)", 0.0);
                },
            );
            pair(
                ui,
                "World",
                |ui| {
                    let mut items: Vec<(&str, String)> = vec![("", "A new world".to_string())];
                    items.extend(f.worlds.iter().map(|(d, l)| (d.as_str(), format!("{}: {l}", super::super::i18n::tr("Copy of")))));
                    dropdown(ui, "hs_world", &items, world, 0.0);
                },
                "Difficulty",
                |ui| {
                    dropdown(ui, "hs_diff", &[("peaceful", "Peaceful".into()), ("easy", "Easy".into()), ("normal", "Normal".into()), ("hard", "Hard".into())], &mut f.difficulty, 0.0);
                },
            );
        } else {
            clbl(ui, "Server name");
            ui.add_space(-11.0);
            field(ui, name, "Name", 0.0);
        }
        let label = format!("Memory: {}", fmt_gb(*ram));
        pair(
            ui,
            &label,
            |ui| {
                ui.add_space(12.0);
                let w = ui.available_width();
                slider(ui, ram, 1024.0, max, 512.0, w);
            },
            "Port",
            |ui| {
                field(ui, port, "25565", 0.0);
            },
        );
        if new {
            segmented(ui, &[("survival", "Survival".into()), ("creative", "Creative".into()), ("adventure", "Adventure".into())], &mut f.gamemode, false);
        }
        srow(ui, true, "Only bought copies of Minecraft", if f.online { "Every player is checked by Microsoft, so nobody can pretend to be someone else." } else { "Careful: without this check anyone who knows the address can enter under any nickname, also yours. Fine at home, not for a server open to the internet." }, |ui| {
            switch(ui, &mut f.online);
        });
        if new {
            text_wrap(ui, "Friends in the same network join with the address shown on the list. Windows may ask whether Java can use the network – allow private networks. For friends from outside you need to open the port on your router; the launcher does not do that by itself.", 13.0, FAINT);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let w = measure(ui, btn("Read the EULA").icon("external").ghost());
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(ui.cursor().min, vec2(ui.available_width() - w - 12.0, 43.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                check_row(&mut c, &mut f.eula, "I accept the Minecraft EULA (Mojang requires it to run a server)");
                ui.add_space(ui.available_width() - w);
                if btn("Read the EULA").icon("external").ghost().show(ui).clicked() {
                    act = 3;
                }
            });
        }
        if !f.err.is_empty() {
            notice_box(ui, "alert", &f.err, true);
        }
        modal_foot(ui, |ui| {
            if btn(if f.busy { "Creating…" } else if new { "Create a server" } else { "Save" }).icon("check").primary().enabled(!f.busy && f.eula).show(ui).clicked() {
                act = 1;
            }
            if btn(if f.busy { "Close" } else { "Cancel" }).ghost().show(ui).clicked() {
                act = 2;
            }
        });
    });
    match act {
        1 => match f.port.trim().parse::<u16>().ok().filter(|p| *p >= 1024) {
            None => f.err = "The port must be a number from 1024 to 65535.".into(),
            Some(p) => {
                f.err.clear();
                f.busy = true;
                let mut a = json!({"id": f.id, "name": f.name, "ram": f.ram as u64, "port": p, "onlineMode": f.online});
                if new {
                    a["instance"] = json!(f.instance);
                    a["world"] = json!(f.world);
                    a["gamemode"] = json!(f.gamemode);
                    a["difficulty"] = json!(f.difficulty);
                    a["eula"] = json!(f.eula);
                }
                app.sh.call("hs_save", if new { "hosted:create" } else { "hosted:update" }, a);
            }
        },
        3 => app.sh.call("noop", "shell:external", json!({"url": "https://www.minecraft.net/eula"})),
        _ => {}
    }
    if act != 2 && !closed {
        app.views.host.form = Some(f);
    }
}

fn console(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(id) = app.views.host.console.clone() else { return };
    let Some(h) = app.views.host.list.iter().find(|h| s(h, "id") == id).cloned() else {
        if app.view != View::Servers {
            app.views.host.console = None;
        }
        return;
    };
    let run = b(&h["state"], "running");
    let lines = app.views.host.lines.get(&id).cloned().unwrap_or_default();
    let (mut send, mut close, mut toggle) = (false, false, false);
    let closed = modal(ctx, "m_hs_con", 760.0, |ui| {
        h2(ui, s(&h, "name"), 24.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 330.0), Sense::hover());
        sink(ui.painter(), r, 8.0, egui::Color32::from_rgb(0x0b, 0x0d, 0x1c));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(12.0)));
        c.set_clip_rect(r.shrink(4.0));
        if lines.is_empty() {
            text(&mut c, if run { "The server is starting…" } else { "Start the server to see what it does." }, 13.0, FAINT);
        } else {
            egui::ScrollArea::vertical().id_salt("hs_lines").stick_to_bottom(true).auto_shrink([false, false]).show(&mut c, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for l in &lines {
                    let col = if l.contains("ERROR") || l.contains("FATAL") { DANGER } else if l.contains("WARN") { EMBER } else { MUTED };
                    ui.add(egui::Label::new(egui::RichText::new(l).font(egui::FontId::new(11.5, egui::FontFamily::Monospace)).color(col)).wrap().selectable(true));
                }
            });
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let w = measure(ui, btn("Send"));
            let f = field(ui, &mut app.views.host.cmd, "Command, e.g. op Nickname or say Hello", ui.available_width() - w - 12.0);
            if f.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                send = true;
                f.request_focus();
            }
            send |= btn("Send").enabled(run).show(ui).clicked();
        });
        modal_foot(ui, |ui| {
            if btn("Close").ghost().show(ui).clicked() {
                close = true;
            }
            toggle = if run { btn("Stop").icon("stop").danger().enabled(!b(&h["state"], "stopping")).show(ui).clicked() } else { btn("Start").icon("play").primary().show(ui).clicked() };
        });
    });
    if send && run && !app.views.host.cmd.trim().is_empty() {
        let c = std::mem::take(&mut app.views.host.cmd);
        app.sh.call("noop", "hosted:command", json!({"id": id, "command": c}));
    }
    if toggle {
        app.sh.call("hs_do", if run { "hosted:stop" } else { "hosted:start" }, json!({"id": id}));
    }
    if close || closed {
        app.views.host.console = None;
    }
}
