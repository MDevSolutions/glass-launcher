//! First run: language and account, memory, instances from other launchers, three packs to start with.
//! Also the settings panels that came with it: skin, shared game settings.
use std::collections::HashSet;
use std::sync::Arc;

use egui::{pos2, vec2, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, View};
use super::common::*;

#[derive(Default)]
pub struct Welcome {
    open: bool,
    checked: bool,
    step: usize,
    nick: String,
    nick_err: String,
    ram: f64,
    info: Option<Value>,
    import: HashSet<String>,
    pack: String,
    // settings → account: skin
    skin: Option<Value>,
    skin_pic: Option<Arc<[u8]>>,
    skin_busy: bool,
    skin_err: String,
    skin_of: String,
    slim: bool,
    // settings → game: shared options
    opt_inst: String,
}

const STEPS: [&str; 4] = ["Account", "Memory", "Import", "First pack"];

fn done(app: &mut GlassApp) {
    app.views.wel.open = false;
    super::settings::set_cfg(app, "welcomeDone", json!(true));
    super::settings::flush_cfg(app, true);
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("Error").to_string();
    let d = &v["data"];
    match key {
        "wel_info" => {
            let w = &mut app.views.wel;
            w.info = Some(if ok { d.clone() } else { json!({"import": [], "packs": []}) });
            if let Some(r) = d["ram"].as_f64() {
                w.ram = r;
            }
        }
        "wel_nick" => {
            if ok {
                app.sh.config = d.clone();
                app.views.wel.nick_err.clear();
                app.views.wel.step = 1;
            } else {
                app.views.wel.nick_err = err;
            }
        }
        "wel_import" => {
            if ok {
                app.sh.toast(format!("Imported “{}”.", s(&d["instance"], "name")), "ok");
            } else {
                app.sh.toast(err, "error");
            }
        }
        "wel_pack" => {
            if ok {
                app.sh.toast(format!("“{}” is ready to play.", s(&d["instance"], "name")), "ok");
                let id = s(&d["instance"], "id").to_string();
                super::safety::offer_missing(app, &id, &d["failures"]);
            } else {
                app.sh.toast(err, "error");
            }
        }
        "wel_skin" => {
            let w = &mut app.views.wel;
            w.skin_busy = false;
            if ok {
                use base64::Engine;
                w.skin_err.clear();
                w.slim = b(d, "slim");
                w.skin_pic = s(d, "preview").strip_prefix("data:image/png;base64,").and_then(|x| base64::engine::general_purpose::STANDARD.decode(x).ok()).map(|x| x.into());
                w.skin = Some(d.clone());
            } else {
                w.skin_err = err;
            }
        }
        "wel_opts" => {
            if ok {
                app.sh.config = d["config"].clone();
                match d["count"].as_u64() {
                    Some(n) => app.sh.toast(format!("Remembered {n} settings. Every new instance will start with them."), "ok"),
                    None => app.sh.toast("The instance has your game settings now.", "ok"),
                }
            } else {
                app.sh.toast(err, "error");
            }
        }
        _ => {}
    }
}

pub fn show(app: &mut GlassApp, ctx: &egui::Context) {
    if !app.sh.loaded {
        return;
    }
    if !app.views.wel.checked {
        app.views.wel.checked = true;
        let forced = std::env::var("GLASS_MODAL").ok().and_then(|m| m.strip_prefix("welcome").map(|n| n.parse::<usize>().unwrap_or(0)));
        let fresh = app.sh.instances.is_empty() && !b(&app.sh.config, "welcomeDone") && std::env::var_os("GLASS_DEMO_STATE").is_none() && std::env::var_os("GLASS_VIEW").is_none();
        if forced.is_some() || fresh {
            let w = &mut app.views.wel;
            w.open = true;
            w.step = forced.unwrap_or(0).min(3);
            w.ram = 4096.0;
            if app.sh.config.get("lang").and_then(|l| l.as_str()).is_none() {
                let l = if super::super::setup::sys_locale_is_polish() { "pl" } else { "en" };
                super::settings::set_cfg(app, "lang", json!(l));
            }
            app.sh.call("wel_info", "welcome:info", json!({}));
        }
    }
    if app.views.wel.open {
        wizard(app, ctx);
    }
}

fn wizard(app: &mut GlassApp, ctx: &egui::Context) {
    let step = app.views.wel.step;
    let mut go: Option<usize> = None;
    let mut finish = false;
    modal(ctx, "m_welcome", 640.0, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (i, t) in STEPS.iter().enumerate() {
                chip(ui, &format!("{}. {}", i + 1, crate::native::i18n::tr(t)), if i == step { ChipKind::Diamond } else { ChipKind::Plain });
            }
        });
        match step {
            0 => account(app, ui),
            1 => memory(app, ui),
            2 => import(app, ui),
            _ => pack(app, ui),
        }
        modal_foot(ui, |ui| {
            let last = step == 3;
            let label = match step {
                2 if !app.views.wel.import.is_empty() => "Import and continue",
                3 if !app.views.wel.pack.is_empty() => "Install and finish",
                3 => "Finish",
                _ => "Next",
            };
            if btn(label).primary().show(ui).clicked() {
                if last { finish = true } else { go = Some(step + 1) }
            }
            if step > 0 && btn("Back").show(ui).clicked() {
                go = Some(step - 1);
            }
            if !last && btn("Skip all").ghost().show(ui).clicked() {
                done(app);
            }
        });
    });
    if let Some(to) = go {
        if to > step {
            match step {
                0 => {
                    let nick = app.views.wel.nick.trim().to_string();
                    if !nick.is_empty() && s(&app.sh.config["account"], "type") != "microsoft" {
                        app.sh.call("wel_nick", "auth:offline", json!({"name": nick})); // moves on when the nick is fine
                        return;
                    }
                    app.views.ms = None;
                }
                1 => {
                    let r = app.views.wel.ram;
                    super::settings::set_cfg(app, "ram", json!(r as u64));
                    super::settings::flush_cfg(app, true);
                }
                _ => {
                    for p in std::mem::take(&mut app.views.wel.import) {
                        app.sh.call("wel_import", "transfer:import", json!({"path": p}));
                    }
                }
            }
        }
        app.views.wel.step = to;
    }
    if finish {
        let id = app.views.wel.pack.clone();
        if let Some(p) = app.views.wel.info.as_ref().and_then(|i| i["packs"].as_array()).and_then(|l| l.iter().find(|p| s(p, "id") == id)).cloned() {
            app.sh.call("wel_pack", "welcome:pack", json!({"id": id, "name": s(&p, "name")}));
        }
        done(app);
        app.sh.goto = Some(View::Library);
    }
}

fn account(app: &mut GlassApp, ui: &mut Ui) {
    h2(ui, "Welcome!", 26.0);
    text_wrap(ui, "A few short questions and you can play. Everything can be changed later in Settings.", 14.0, MUTED);
    let mut lang = if app.sh.lang_pl() { "pl".to_string() } else { "en".to_string() };
    if segmented(ui, &[("pl", "Polski".into()), ("en", "English".into())], &mut lang, false) {
        super::settings::set_cfg(app, "lang", json!(lang));
        super::settings::flush_cfg(app, true);
    }
    let acc = app.sh.config["account"].clone();
    if s(&acc, "type") == "microsoft" {
        notice_box(ui, "check", &format!("Signed in as {}.", s(&acc, "name")), false);
        return;
    }
    if app.views.ms.is_some() {
        super::settings::ms_card(app, ui);
        return;
    }
    if btn("Sign in with Microsoft").primary().show(ui).clicked() {
        super::settings::ms_begin(app);
    }
    text(ui, "or play offline (single-player) under a nick:", 13.5, MUTED);
    field(ui, &mut app.views.wel.nick, "Nick (3–16 characters)", 0.0);
    if !app.views.wel.nick_err.is_empty() {
        text(ui, app.views.wel.nick_err.clone(), 13.0, DANGER);
    }
}

fn memory(app: &mut GlassApp, ui: &mut Ui) {
    let total = app.sh.total_ram as f64;
    h2(ui, "Memory for the game", 24.0);
    text_wrap(ui, "The launcher has already chosen a good value for this computer. Too much is as bad as too little: the system needs memory as well.", 14.0, MUTED);
    let w = &mut app.views.wel;
    let max = total.clamp(2048.0, 32768.0);
    w.ram = w.ram.min(max);
    h2(ui, super::settings::fmt_gb(w.ram), 28.0);
    slider(ui, &mut w.ram, 1024.0, max, 512.0, 0.0);
    text(ui, format!("This computer has {} of memory.", super::settings::fmt_gb(total)), 13.0, FAINT);
}

fn import(app: &mut GlassApp, ui: &mut Ui) {
    h2(ui, "Bring your worlds and mods", 24.0);
    text_wrap(ui, "Instances found in other launchers. They are copied – the originals stay where they are and keep working.", 14.0, MUTED);
    let Some(info) = app.views.wel.info.clone() else {
        text(ui, "Looking for files to import…", 13.5, FAINT);
        return;
    };
    let list = info["import"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        empty_small(ui, true, "download", "Nothing to import", "No other launcher was found on this computer. You can also import later from the Library.", None);
        return;
    }
    egui::ScrollArea::vertical().id_salt("wel_imp").max_height(300.0).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        for c in &list {
            let p = s(c, "path").to_string();
            let mut on = app.views.wel.import.contains(&p);
            let sub = if n(c, "worlds") > 0 { format!("{} · {}", s(c, "label"), crate::native::i18n::tr(&plural(n(c, "worlds"), "world", "worlds"))) } else { s(c, "label").to_string() };
            if pick_row(ui, &p, s(c, "name"), &sub, on, true, |_, _| false) {
                on = !on;
                if on {
                    app.views.wel.import.insert(p);
                } else {
                    app.views.wel.import.remove(&p);
                }
            }
        }
    });
}

fn pack(app: &mut GlassApp, ui: &mut Ui) {
    h2(ui, "What would you like to play?", 24.0);
    text_wrap(ui, "Three packs that are good to start with. Thousands more wait in Discover.", 14.0, MUTED);
    let Some(info) = app.views.wel.info.clone() else {
        text(ui, "Loading…", 13.5, FAINT);
        return;
    };
    let list = info["packs"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        notice_box(ui, "info", "The recommended packs could not be loaded. You will find them in Discover when the connection is back.", false);
    }
    for p in &list {
        let id = s(p, "id").to_string();
        let on = app.views.wel.pack == id;
        let about = match s(p, "slug") {
            "fabulously-optimized" => "Ordinary Minecraft, but faster and prettier. Works on weak computers too.",
            "cobblemon-fabric" => "Minecraft with Pokémon: catch, train and battle.",
            "prominence-2-fabric" => "A big RPG adventure: bosses, classes, magic and a story. Needs a strong computer.",
            _ => s(p, "text"),
        };
        if pick_row(ui, &id, s(p, "name"), about, on, false, |ui, r| app.sh.image(ui, s(p, "icon"), r, 8.0, false)) {
            app.views.wel.pack = if on { String::new() } else { id };
        }
    }
}

/// A row that can be chosen; true when clicked. `icon` draws a picture and says whether it did.
fn pick_row(ui: &mut Ui, id: &str, name: &str, sub: &str, on: bool, check: bool, mut icon: impl FnMut(&Ui, Rect) -> bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - if check { 8.0 } else { 0.0 }, 62.0), Sense::click());
    let _ = id;
    ui.painter().rect_filled(r, 9u8, if on { rgba(77, 227, 208, 0.10) } else { rgba(22, 25, 49, 0.55) });
    ui.painter().rect_stroke(r, 9u8, egui::Stroke::new(1.0, if on { rgba(77, 227, 208, 0.7) } else if resp.hovered() { rgba(154, 123, 255, 0.5) } else { white(0.09) }), egui::StrokeKind::Inside);
    let ib = Rect::from_min_size(pos2(r.left() + 11.0, r.center().y - 20.0), vec2(40.0, 40.0));
    if check {
        paint_checkbox(ui, Rect::from_center_size(ib.center(), vec2(20.0, 20.0)), on, resp.hovered());
    } else if !icon(ui, ib) {
        sink(ui.painter(), ib, 7.0, FIELD_BG);
        paint_icon(ui, Rect::from_center_size(ib.center(), vec2(20.0, 20.0)), "cube", DIAMOND);
    }
    let (tx, tw) = (ib.right() + 14.0, r.width() - 82.0);
    let g = one_line(ui.painter(), name, bold(15.0), TEXT, tw);
    ui.painter().galley(pos2(tx, r.top() + 12.0), g, TEXT);
    let g = one_line(ui.painter(), &crate::native::i18n::tr(sub), body(12.5), MUTED, tw);
    ui.painter().galley(pos2(tx, r.top() + 34.0), g, MUTED);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

// ───────────────────────── settings panels ─────────────────────────

/// Skin and cape of the chosen Microsoft account.
pub fn skin_panel(app: &mut GlassApp, ui: &mut Ui) {
    let who = s(&app.sh.config["msProfile"], "uuid").to_string();
    if who.is_empty() {
        return;
    }
    if app.views.wel.skin_of != who {
        app.views.wel.skin_of = who;
        app.views.wel.skin = None;
        app.views.wel.skin_pic = None;
        app.views.wel.skin_err.clear();
    }
    let mut act: Option<(&str, Value)> = None;
    let w = &mut app.views.wel;
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Skin and cape", "Changes the look of your Microsoft account everywhere you play.");
        if !w.skin_err.is_empty() {
            text_wrap(ui, w.skin_err.clone(), 13.0, EMBER);
        }
        let Some(sk) = w.skin.clone() else {
            if btn(if w.skin_busy { "Loading…" } else { "Show my skin" }).icon("eye").enabled(!w.skin_busy).show(ui).clicked() {
                act = Some(("skin:get", json!({})));
            }
            return;
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 22.0;
            let (r, _) = ui.allocate_exact_size(vec2(112.0, 176.0), Sense::hover());
            sink(ui.painter(), r, 12.0, FIELD_BG);
            if let Some(p) = &w.skin_pic {
                egui::Image::from_bytes(format!("bytes://skin/{:x}.png", egui::Id::new(&p[..]).value()), egui::load::Bytes::Shared(p.clone())).texture_options(egui::TextureOptions::NEAREST).paint_at(ui, Rect::from_center_size(r.center(), vec2(76.0, 152.0)));
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                let mut v = if w.slim { "slim".to_string() } else { "classic".to_string() };
                clbl(ui, "Arms");
                if segmented(ui, &[("classic", "Classic".into()), ("slim", "Slim".into())], &mut v, false) {
                    w.slim = v == "slim";
                }
                if btn("Upload a skin…").icon("arrow-up").primary().enabled(!w.skin_busy).show(ui).clicked() {
                    act = Some(("skin:upload", json!({"slim": w.slim})));
                }
                let capes = sk["capes"].as_array().cloned().unwrap_or_default();
                if !capes.is_empty() {
                    let mut items: Vec<(&str, String)> = vec![("", "No cape".into())];
                    items.extend(capes.iter().map(|c| (s(c, "id"), s(c, "name").to_string())));
                    let mut cur = capes.iter().find(|c| b(c, "active")).map(|c| s(c, "id").to_string()).unwrap_or_default();
                    if dropdown(ui, "cape", &items, &mut cur, 260.0) {
                        act = Some(("skin:cape", json!({"cape": cur})));
                    }
                }
            });
        });
    });
    if let Some((ch, arg)) = act {
        app.views.wel.skin_busy = true;
        app.views.wel.skin_err.clear();
        app.sh.call("wel_skin", ch, arg);
    }
}

/// Settings of the game itself, shared by new instances.
pub fn options_panel(app: &mut GlassApp, ui: &mut Ui) {
    let saved = b(&app.sh.config, "sharedOptionsSaved");
    let insts = app.sh.instances.clone();
    if !insts.iter().any(|i| s(i, "id") == app.views.wel.opt_inst) {
        app.views.wel.opt_inst = insts.first().map(|i| s(i, "id").to_string()).unwrap_or_default();
    }
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Shared game settings", "Keys, volume, field of view, mouse and language. Set them once in the game, take them from that instance, and every new one starts with them.");
        if insts.is_empty() {
            text(ui, "First install or create an instance.", 13.5, FAINT);
            return;
        }
        let items: Vec<(&str, String)> = insts.iter().map(|i| (s(i, "id"), format!("{}\t{}", s(i, "name"), s(i, "mcVersion")))).collect();
        dropdown(ui, "opt_inst", &items, &mut app.views.wel.opt_inst, 0.0);
        let id = app.views.wel.opt_inst.clone();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if btn("Take settings from it").icon("download").show(ui).clicked() {
                app.sh.call("wel_opts", "gameopts:take", json!({"id": id}));
            }
            if btn("Give it my settings").icon("arrow-up").enabled(saved).show(ui).clicked() {
                app.sh.call("wel_opts", "gameopts:give", json!({"id": id}));
            }
        });
        if saved {
            let mut on = b(&app.sh.config, "sharedOptions");
            srow(ui, true, "Use in new instances", "In a modpack only your habits (keys, sound, mouse, language) replace the settings of the pack.", |ui| {
                if switch(ui, &mut on).changed() {
                    super::settings::set_cfg(app, "sharedOptions", json!(on));
                }
            });
        }
    });
}
