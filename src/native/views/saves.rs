//! Cloud saves: the Saves page and the GitHub panel (OAuth device flow or a token).
use std::time::{Duration, Instant};

use egui::{pos2, vec2, Color32, Rect, Sense, Ui};
use serde_json::{json, Value};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::{GlassApp, View};
use super::common::*;
use super::page_head;
use super::settings::fmt_bytes;

/// State of the "Sign in with GitHub" device flow.
#[derive(Default, Clone)]
pub struct GhFlow {
    pub user_code: String,
    pub uri: String,
    pub device_code: String,
    pub interval: f64,
    pub deadline: Option<Instant>,
    pub next_poll: Option<Instant>,
    pub status: String,
    pub failed: bool,
    pub public_repo: bool,
    pub busy: bool,
}

#[derive(Default)]
pub struct SavesState {
    pub started: bool,
    pub loading: bool,
    pub at: Option<Instant>,
    pub error: String,
    pub status: Option<Value>,
    pub local: Vec<Value>,
    pub repo: String,
    pub device: String,
    pub repo_loaded: bool,
    pub user: String,
    pub token: String,
    pub msg: String,
    pub pat_form: bool,
    pub flow: Option<GhFlow>,
    pub dlg: Option<Dlg>,
}

#[derive(Clone)]
pub enum Dlg {
    Conflict(Row),
    Replace(Row, bool),
    Force(Row),
    Delete(Row),
    Pick(Row, String),
}

fn nf(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.0)
}

fn connected(app: &GlassApp) -> bool {
    b(&app.sh.config, "githubConnected") && !s(&app.sh.config, "githubRepo").is_empty()
}

pub fn on_reply(app: &mut GlassApp, key: &str, v: &Value) {
    let ok = v["ok"].as_bool() == Some(true);
    let err = v["error"].as_str().unwrap_or("").to_string();
    let st = &mut app.views.sv;
    match key {
        "sv_local" => {
            if ok {
                st.local = v["data"].as_array().cloned().unwrap_or_default();
            }
        }
        "sv_status" => {
            st.loading = false;
            st.at = Some(Instant::now());
            if ok {
                st.status = Some(v["data"].clone());
                st.error.clear();
            } else {
                st.error = err;
            }
        }
        "sv_op" => {
            if !ok {
                app.sh.toast(err.replace("LOCAL_CHANGES: ", ""), "error");
            } else if let Some(r) = v["data"].as_object() {
                let n = r.get("pushed").and_then(|x| x.as_array()).map(|a| a.len()).unwrap_or(0);
                if n > 0 {
                    app.sh.toast(format!("Uploaded {n} world(s)."), "ok");
                } else {
                    app.sh.toast("Done.", "ok");
                }
            }
            refresh(app, false);
        }
        "gh_start" => {
            if let Some(f) = st.flow.as_mut() {
                f.busy = false;
                if ok {
                    let d = &v["data"];
                    f.user_code = s(d, "userCode").to_string();
                    f.uri = s(d, "verificationUri").to_string();
                    f.device_code = s(d, "deviceCode").to_string();
                    f.interval = d["interval"].as_f64().unwrap_or(5.0).max(1.0);
                    f.deadline = Some(Instant::now() + Duration::from_secs(d["expiresIn"].as_u64().unwrap_or(900)));
                    f.next_poll = Some(Instant::now() + Duration::from_secs_f64(f.interval));
                    f.status = "Waiting for you to approve the launcher on GitHub…".into();
                } else {
                    f.failed = true;
                    f.status = err;
                }
            }
        }
        "gh_poll" => {
            let mut connect = false;
            if let Some(f) = st.flow.as_mut() {
                f.busy = false;
                if !ok {
                    f.failed = true;
                    f.status = err;
                } else {
                    let d = &v["data"];
                    match s(d, "status") {
                        "ok" => {
                            if let Some(c) = d.get("config").filter(|c| c.is_object()) {
                                app.sh.config = c.clone();
                            }
                            f.status = "Signed in. Checking the repository…".into();
                            f.next_poll = None;
                            connect = true;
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
                            f.status = "Sign-in was cancelled on GitHub.".into();
                        }
                        _ => f.next_poll = Some(Instant::now() + Duration::from_secs_f64(f.interval)),
                    }
                }
            }
            if connect {
                do_connect(app, false, true);
            }
        }
        "gh_connect" => {
            st.msg.clear();
            if ok {
                if let Some(c) = v["data"].get("config").filter(|c| c.is_object()) {
                    app.sh.config = c.clone();
                }
                st.flow = None;
                st.status = None;
                st.started = false;
                st.token.clear();
                app.sh.toast("Connected – the repository is private ✓.", "ok");
            } else {
                let public = err.starts_with("PUBLIC_REPO:");
                st.msg = err.replace("PUBLIC_REPO: ", "");
                if let Some(f) = st.flow.as_mut() {
                    f.failed = true;
                    f.public_repo = public;
                    f.status = "Signed in, but the repository could not be set up.".into();
                } else {
                    st.flow = Some(GhFlow { failed: true, public_repo: public, status: String::new(), ..Default::default() });
                }
            }
        }
        "gh_disc" => {
            if ok {
                app.sh.config = v["data"].clone();
                st.status = None;
                app.sh.toast("Signed out. Worlds and the repository are unchanged.", "ok");
            }
        }
        _ => {}
    }
}

fn do_connect(app: &mut GlassApp, make_private: bool, oauth: bool) {
    let st = &app.views.sv;
    let user = if oauth { s(&app.sh.config, "githubUser").to_string() } else { st.user.clone() };
    let token = if oauth { String::new() } else { st.token.clone() };
    let arg = json!({"user": user, "repo": st.repo, "token": token, "deviceName": st.device, "makePrivate": make_private});
    app.sh.call("gh_connect", "sync:connect", arg);
}

pub fn refresh(app: &mut GlassApp, deep: bool) {
    app.views.sv.loading = true;
    app.views.sv.error.clear();
    if connected(app) {
        app.sh.call("sv_status", "sync:status", json!({"deep": deep}));
    } else {
        app.views.sv.loading = false;
    }
    app.sh.call("sv_local", "saves:list", Value::Null);
}

/// Called every frame from `views::show`: drives the device flow timers.
pub fn tick(app: &mut GlassApp, ctx: &egui::Context) {
    let mut poll: Option<String> = None;
    if let Some(f) = app.views.sv.flow.as_mut() {
        if !f.failed && !f.busy {
            if let Some(d) = f.deadline {
                if Instant::now() > d {
                    f.failed = true;
                    f.status = "The code expired. Start again.".into();
                }
            }
            if let Some(t) = f.next_poll {
                if Instant::now() >= t && !f.device_code.is_empty() {
                    f.busy = true;
                    poll = Some(f.device_code.clone());
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
    if let Some(dc) = poll {
        app.sh.call("gh_poll", "sync:authPoll", json!({"deviceCode": dc}));
    }
}

fn load_form(app: &mut GlassApp) {
    if !app.views.sv.repo_loaded {
        let c = app.sh.config.clone();
        let st = &mut app.views.sv;
        st.repo = if s(&c, "githubRepo").is_empty() { "glass-launcher-saves".into() } else { s(&c, "githubRepo").into() };
        st.device = s(&c, "deviceName").to_string();
        st.user = s(&c, "githubUser").to_string();
        st.repo_loaded = true;
    }
}

pub fn github_panel(app: &mut GlassApp, ui: &mut Ui) {
    load_form(app);
    let cfg = app.sh.config.clone();
    let con = connected(app);
    let oauth_ui = b(&cfg, "githubSignInAvailable") && !app.views.sv.pat_form && !(b(&cfg, "githubConnected") && !b(&cfg, "githubOauth"));
    panel(ui, 22.0, |ui| {
        panel_head(ui, "Save sync (GitHub)", if oauth_ui {
            "Worlds go to a PRIVATE repository on your account – the launcher creates it for you. Nothing to copy or paste: you just approve the launcher on GitHub. The launcher refuses to work with a public repository."
        } else {
            "Worlds go to a PRIVATE repository on your account. The launcher refuses to work with a public repository. The token is stored only in the launcher folder, encrypted."
        });
        if con {
            ui.horizontal_wrapped(|ui| {
                chip(ui, if oauth_ui { "Signed in with GitHub" } else { "Connected" }, ChipKind::Diamond);
                chip(ui, &format!("{}/{}", s(&cfg, "githubUser"), s(&cfg, "githubRepo")), ChipKind::Accent);
            });
        }
        if !oauth_ui {
            lbl(ui, "User");
            field(ui, &mut app.views.sv.user, "GitHub username", 0.0);
        }
        lbl(ui, if con { "Repository" } else { "Repository (created as private if it does not exist)" });
        field(ui, &mut app.views.sv.repo, "Repository name", 0.0);
        if !oauth_ui {
            lbl(ui, "Access token (PAT)");
            let hint = if con { "•••••••• saved (empty = unchanged)" } else { "Paste token (PAT)" };
            field_ex(ui, &mut app.views.sv.token, hint, 0.0, true, None);
        }
        lbl(ui, "Name of this computer (shown next to cloud versions)");
        field(ui, &mut app.views.sv.device, "Name of this computer, e.g. Home-PC", 0.0);
        if !app.views.sv.msg.is_empty() && app.views.sv.flow.as_ref().map(|f| f.code_hidden()).unwrap_or(true) {
            notice(ui, &app.views.sv.msg.clone(), true);
            if app.views.sv.msg.contains("public") && btn("Make private").show(ui).clicked() {
                do_connect(app, true, oauth_ui);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if con {
                if btn("Save and check").primary().show(ui).clicked() {
                    do_connect(app, false, oauth_ui);
                }
                if btn(if oauth_ui { "Sign out" } else { "Disconnect" }).show(ui).clicked() {
                    app.sh.call("gh_disc", "sync:disconnect", Value::Null);
                }
            } else if oauth_ui {
                if btn("Sign in with GitHub").icon("github").primary().big().show(ui).clicked() {
                    app.views.sv.msg.clear();
                    app.views.sv.flow = Some(GhFlow { busy: true, status: "Contacting GitHub…".into(), ..Default::default() });
                    app.sh.call("gh_start", "sync:authStart", Value::Null);
                }
            } else if btn("Connect").primary().show(ui).clicked() {
                do_connect(app, false, false);
            }
            if btn("Backups folder").icon("folder").show(ui).clicked() {
                app.sh.call("noop", "sync:openBackups", Value::Null);
            }
            if con && oauth_ui && btn("Revoke on GitHub").ghost().show(ui).clicked() {
                app.sh.call("noop", "shell:external", json!({"url": "https://github.com/settings/applications"}));
            }
        });
        flow_card(app, ui, oauth_ui);
        if !con && oauth_ui {
            ui.add_space(2.0);
            if btn("Use a personal access token instead").ghost().small().show(ui).clicked() {
                app.views.sv.pat_form = true;
            }
        }
        if !oauth_ui {
            text_bold(ui, "How do I get a token?", 13.5, TEXT);
            text_wrap(ui, "GitHub → Settings → Developer settings → Personal access tokens → Fine-grained tokens → Generate new token. Repository access: all repositories (the launcher creates the repo itself) or one empty PRIVATE repository. Permissions → Repository: Administration = Read and write, Contents = Read and write (classic token: the “repo” scope). Paste the token above and click Connect.", 13.0, MUTED);
        }
    });
}

impl GhFlow {
    fn code_hidden(&self) -> bool {
        self.user_code.is_empty()
    }
}

fn notice(ui: &mut Ui, msg: &str, err: bool) {
    let g = ui.painter().layout(msg.to_string(), bold(13.0), TEXT, ui.available_width() - 56.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y + 24.0), Sense::hover());
    let tint = if err { rgba(0xff, 0x5c, 0x7a, 0.1) } else { rgba(0xff, 0xb5, 0x4a, 0.1) };
    ui.painter().rect_filled(rect, 12u8, tint);
    ui.painter().rect_stroke(rect, 12u8, egui::Stroke::new(1.0, if err { rgba(0xff, 0x5c, 0x7a, 0.35) } else { rgba(0xff, 0xb5, 0x4a, 0.35) }), egui::StrokeKind::Inside);
    paint_icon(ui, Rect::from_min_size(pos2(rect.left() + 14.0, rect.top() + 12.0), vec2(20.0, 20.0)), "alert", if err { DANGER } else { EMBER });
    ui.painter().galley(pos2(rect.left() + 44.0, rect.top() + 12.0), g, TEXT);
}

fn flow_card(app: &mut GlassApp, ui: &mut Ui, _oauth: bool) {
    let Some(f) = app.views.sv.flow.clone() else { return };
    if f.user_code.is_empty() && !f.failed {
        text(ui, "Contacting GitHub…", 13.0, MUTED);
        return;
    }
    if f.user_code.is_empty() {
        notice(ui, &f.status, true);
        return;
    }
    let remaining = f.deadline.map(|d| d.saturating_duration_since(Instant::now()).as_secs()).unwrap_or(0);
    ui.add_space(4.0);
    text_bold(ui, "Sign in with GitHub", 16.0, TEXT);
    text_wrap(ui, "1. Click “Open GitHub” – the code below is copied for you.\n2. Paste the code on the GitHub page and approve “Glass Launcher”.\n3. Come back here – the launcher continues by itself.", 13.5, MUTED);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    sink(ui.painter(), rect, 12.0, FIELD_BG);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &f.user_code, egui::FontId::new(30.0, egui::FontFamily::Monospace), DIAMOND);
    if f.failed {
        notice(ui, &f.status, true);
    } else {
        text(ui, f.status.clone(), 13.0, MUTED);
        if !f.status.starts_with("Signed in") {
            text(ui, format!("The code is valid for {}:{:02}", remaining / 60, remaining % 60), 12.0, FAINT);
        }
    }
    if !app.views.sv.msg.is_empty() {
        notice(ui, &app.views.sv.msg.clone(), true);
        if f.public_repo && btn("Make private").show(ui).clicked() {
            do_connect(app, true, true);
        }
    }
    ui.horizontal_wrapped(|ui| {
        if btn("Copy code").icon("copy").show(ui).clicked() {
            ui.ctx().copy_text(f.user_code.clone());
            app.sh.toast("Code copied.", "ok");
        }
        if btn("Open GitHub").icon("external").primary().show(ui).clicked() {
            ui.ctx().copy_text(f.user_code.clone());
            app.sh.call("noop", "shell:external", json!({"url": f.uri}));
        }
        if f.failed && btn("Try again").icon("refresh").show(ui).clicked() {
            app.views.sv.flow = Some(GhFlow { busy: true, status: "Contacting GitHub…".into(), ..Default::default() });
            app.sh.call("gh_start", "sync:authStart", Value::Null);
        }
        if btn(if f.failed { "Close" } else { "Cancel" }).ghost().show(ui).clicked() {
            app.views.sv.flow = None;
        }
    });
}

// ------------------------------------------------------------------ the Saves page
#[derive(Clone)]
pub struct Row {
    key: String,
    name: String,
    inst_id: String,
    inst_name: String,
    inst_mc: String,
    state: String,
    lsize: f64,
    rsize: f64,
    lfiles: u64,
    push_files: u64,
    push_bytes: f64,
    pull_files: u64,
    pull_bytes: f64,
    device: String,
    last_synced: f64,
    bad: bool,
    rfiles: u64,
    meta_mc: String,
}

fn rows(app: &GlassApp) -> Vec<Row> {
    let st = &app.views.sv;
    if let Some(sv) = &st.status {
        return sv["worlds"].as_array().cloned().unwrap_or_default().iter().map(|w| Row {
            key: s(w, "key").into(),
            name: s(w, "name").into(),
            inst_id: s(w, "instanceId").into(),
            inst_name: if s(w, "instanceName").is_empty() { s(w, "slug").into() } else { s(w, "instanceName").into() },
            inst_mc: s(w, "instanceMc").into(),
            state: s(w, "state").into(),
            lsize: nf(w, "localSize"),
            rsize: nf(w, "remoteSize"),
            lfiles: nf(w, "localFiles") as u64,
            push_files: nf(&w["push"], "files") as u64,
            push_bytes: nf(&w["push"], "bytes"),
            pull_files: nf(&w["pull"], "files") as u64,
            pull_bytes: nf(&w["pull"], "bytes"),
            device: s(&w["remoteMeta"]["device"], "name").into(),
            last_synced: nf(w, "lastSynced"),
            bad: b(w, "bad"),
            rfiles: nf(w, "remoteFiles") as u64,
            meta_mc: s(&w["remoteMeta"], "mc").into(),
        }).collect();
    }
    st.local.iter().map(|w| Row {
        key: s(w, "key").into(),
        name: s(w, "name").into(),
        inst_id: s(w, "instanceId").into(),
        inst_name: s(w, "instanceName").into(),
        inst_mc: s(w, "mc").into(),
        state: "unknown".into(),
        lsize: nf(w, "size"),
        rsize: 0.0,
        lfiles: nf(w, "files") as u64,
        push_files: 0,
        push_bytes: 0.0,
        pull_files: 0,
        pull_bytes: 0.0,
        device: String::new(),
        last_synced: nf(w, "lastSynced"),
        bad: false,
        rfiles: 0,
        meta_mc: String::new(),
    }).collect()
}

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    dialogs(app, ui.ctx());
    let con = connected(app);
    if !app.views.sv.started {
        app.views.sv.started = true;
        refresh(app, false);
    } else if con && !app.views.sv.loading && app.views.sv.at.map(|t| t.elapsed().as_secs() > 30).unwrap_or(true) {
        refresh(app, false);
    }
    let all = rows(app);
    let up: Vec<&Row> = all.iter().filter(|r| r.state == "push" || r.state == "local_only").collect();
    let down: Vec<&Row> = all.iter().filter(|r| r.state == "pull" || r.state == "remote_only").collect();
    let bad = all.iter().filter(|r| r.state == "conflict").count();
    let mut do_refresh = false;
    page_head(ui, "Saves", "Your worlds from all instances. Upload them to a private GitHub repository and keep playing on another computer.", |ui| {
        if con && btn("Refresh").icon("refresh").show(ui).clicked() {
            do_refresh = true;
        }
    });
    if do_refresh {
        refresh(app, true);
    }
    let up_keys: Vec<String> = up.iter().map(|r| r.key.clone()).collect();
    let down_keys: Vec<(String, String)> = down.iter().filter(|r| !r.inst_id.is_empty() && !r.bad).map(|r| (r.key.clone(), r.inst_id.clone())).collect();
    let (nu, nd) = (up.len(), down.len());
    let mut go_settings = false;
    let (mut push_all, mut pull_all) = (false, false);
    panel(ui, 22.0, |ui| {
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(vec2(54.0, 54.0), Sense::hover());
            gradient_rrect(ui.painter(), ir, 16.0, 135.0, &[(0.0, rgba(0x7a, 0x5c, 0xff, 0.35)), (1.0, rgba(0x4d, 0xe3, 0xd0, 0.25))]);
            let st = &app.views.sv;
            let ic = if !con { "cloud-up" } else if !st.error.is_empty() { "alert" } else if nu + nd + bad > 0 { "cloud-sync" } else { "check" };
            paint_icon(ui, Rect::from_center_size(ir.center(), vec2(26.0, 26.0)), ic, DIAMOND);
            ui.vertical(|ui| {
                let (title, sub) = if !con {
                    ("Sync is turned off", "Sign in with GitHub – the launcher creates a private repository for your worlds.".to_string())
                } else if !st.error.is_empty() {
                    ("Could not check the cloud", st.error.clone())
                } else if st.loading && st.status.is_none() {
                    ("Checking the cloud…", "Comparing worlds with the repository.".into())
                } else if st.status.is_none() {
                    ("Saves", "Click Refresh to compare with the cloud.".into())
                } else if nu + nd + bad == 0 {
                    ("Everything is in sync", "You can safely switch to your other computer.".into())
                } else if bad > 0 {
                    ("Some worlds need a decision", "Below you can see what will be uploaded or downloaded.".into())
                } else {
                    ("Sync pending", "Below you can see what will be uploaded or downloaded. Each world is synced with one click.".into())
                };
                h2(ui, title, 19.0);
                text_wrap(ui, sub, 13.5, MUTED);
                if con {
                    ui.horizontal_wrapped(|ui| {
                        chip(ui, &format!("{}/{}", s(&app.sh.config, "githubUser"), s(&app.sh.config, "githubRepo")), ChipKind::Accent);
                        chip(ui, "private ✓", ChipKind::Diamond);
                        if nu > 0 {
                            chip(ui, &format!("↑ {nu} to upload"), ChipKind::Accent);
                        }
                        if nd > 0 {
                            chip(ui, &format!("↓ {nd} to download"), ChipKind::Diamond);
                        }
                    });
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !con {
                    if btn("Set up").primary().show(ui).clicked() {
                        go_settings = true;
                    }
                } else {
                    if nu > 0 && btn(&format!("Upload all ({nu})")).icon("arrow-up").primary().show(ui).clicked() {
                        push_all = true;
                    }
                    if nd > 0 && btn(&format!("Download all ({nd})")).icon("arrow-down").show(ui).clicked() {
                        pull_all = true;
                    }
                }
            });
        });
    });
    if go_settings {
        app.views.settings_tab = "sync".into();
        app.sh.goto = Some(View::Settings);
    }
    let blocked = app.sh.running.is_some();
    if blocked && con {
        notice(ui, "The game is running – sync is blocked until you close it.", false);
    }
    if push_all {
        app.sh.call("sv_op", "sync:push", json!({"keys": up_keys, "force": []}));
    }
    if pull_all {
        for (k, i) in down_keys {
            app.sh.call("sv_op", "sync:pull", json!({"key": k, "instId": i, "mode": "replace", "confirmOverwrite": false, "allowVersionMismatch": false}));
        }
    }
    if all.is_empty() {
        if !app.views.sv.loading {
            panel(ui, 30.0, |ui| {
                ui.vertical_centered(|ui| {
                    h2(ui, "No worlds yet", 20.0);
                    text(ui, "Play in any instance – the world will show up here and can then be uploaded to the cloud.", 13.5, MUTED);
                });
            });
        }
        return;
    }
    let order = |st: &str| match st { "conflict" => 0, "pull" | "remote_only" => 1, "push" | "local_only" => 2, "unknown" => 3, _ => 4 };
    let mut groups: Vec<(String, Vec<&Row>)> = Vec::new();
    for r in &all {
        let k = if r.inst_name.is_empty() { "—".to_string() } else { r.inst_name.clone() };
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(r),
            None => groups.push((k, vec![r])),
        }
    }
    let mut ops: Vec<(String, Value)> = Vec::new();
    let mut dlg: Option<Dlg> = None;
    for (name, mut list) in groups {
        list.sort_by_key(|r| order(&r.state));
        ui.horizontal(|ui| {
            h2(ui, &name, 17.0);
            text(ui, format!(" · {} {}", list.len(), plural(list.len() as i64, "world", "worlds")), 13.0, FAINT);
        });
        for r in list {
            let (dir, text_s, label): (&str, String, &str) = match r.state.as_str() {
                "local_only" => ("up", format!("New world – not in the cloud yet · {}", fmt_bytes(r.lsize)), "Upload"),
                "push" => ("up", format!("{} changed {} ({}) to upload", r.push_files, plural(r.push_files as i64, "file", "files"), fmt_bytes(r.push_bytes)), "Upload"),
                "pull" => ("down", format!("Newer version from {}{} · {} {} ({})", if r.device.is_empty() { "the cloud" } else { &r.device }, "", r.pull_files, plural(r.pull_files as i64, "file", "files"), fmt_bytes(r.pull_bytes)), "Download"),
                "remote_only" => ("down", format!("Only in the cloud · {}", fmt_bytes(r.rsize)), "Download"),
                "conflict" => ("conflict", "Changed on both computers – choose which version to keep".into(), "Resolve"),
                "synced" => ("ok", if r.last_synced > 0.0 { "Up to date".into() } else { "Up to date".to_string() }, ""),
                _ => ("none", format!("{} · {} {}", fmt_bytes(r.lsize), r.lfiles, plural(r.lfiles as i64, "file", "files")), ""),
            };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::hover());
            glass(ui.painter(), rect, 14.0);
            let icon_name = match dir { "up" => "arrow-up", "down" => "arrow-down", "conflict" => "alert", "ok" => "check", _ => "cloud-sync" };
            let col = match dir { "up" => AMETHYST, "down" => DIAMOND, "conflict" => EMBER, "ok" => OK, _ => FAINT };
            let ib = Rect::from_min_size(pos2(rect.left() + 14.0, rect.center().y - 19.0), vec2(38.0, 38.0));
            ui.painter().rect_filled(ib, 11u8, white(0.05));
            paint_icon(ui, Rect::from_center_size(ib.center(), vec2(20.0, 20.0)), icon_name, col);
            let sub = [r.inst_name.as_str(), r.inst_mc.as_str()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
            let g1 = ui.painter().layout_no_wrap(r.name.clone(), bold(14.5), TEXT);
            ui.painter().galley(pos2(ib.right() + 14.0, rect.top() + 11.0), g1, TEXT);
            let line2 = if r.bad { "The cloud contains files with unsafe names – download blocked.".to_string() } else { text_s };
            let g2 = ui.painter().layout_no_wrap(crate::native::i18n::tr(&format!("{}{}{}", sub, if sub.is_empty() { "" } else { " · " }, line2)).into_owned(), bold(12.5), MUTED);
            ui.painter().galley(pos2(ib.right() + 14.0, rect.top() + 34.0), g2, MUTED);
            if !label.is_empty() && !r.bad && !blocked {
                let br = Rect::from_min_size(pos2(rect.right() - 130.0, rect.center().y - 18.0), vec2(116.0, 36.0));
                let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br).layout(egui::Layout::right_to_left(egui::Align::Center)));
                let clicked = btn(label).icon(icon_name).small().primary().show(&mut bui).clicked();
                if clicked {
                    if dir == "conflict" {
                        dlg = Some(Dlg::Conflict(r.clone()));
                    } else if dir == "up" {
                        if r.push_bytes.max(r.lsize) > 1.0e9 {
                            dlg = Some(Dlg::Force(r.clone()));
                        } else {
                            ops.push(("sync:push".into(), json!({"keys": [r.key], "force": []})));
                        }
                    } else if !r.inst_id.is_empty() {
                        ops.push(("sync:pull".into(), json!({"key": r.key, "instId": r.inst_id, "mode": "replace", "confirmOverwrite": false, "allowVersionMismatch": false})));
                    } else {
                        let first = app.sh.instances.first().map(|i| s(i, "id").to_string()).unwrap_or_default();
                        dlg = Some(Dlg::Pick(r.clone(), first));
                    }
                }
            }
            if r.rfiles > 0 && !blocked {
                let dr = Rect::from_min_size(pos2(rect.right() - if label.is_empty() { 44.0 } else { 172.0 }, rect.center().y - 16.0), vec2(32.0, 32.0));
                let mut dui = ui.new_child(egui::UiBuilder::new().max_rect(dr));
                if btn("").icon("trash").ghost().small().show(&mut dui).on_hover_text(crate::native::i18n::tr("Delete from cloud")).clicked() {
                    dlg = Some(Dlg::Delete(r.clone()));
                }
            }
            ui.add_space(6.0);
        }
    }
    if dlg.is_some() {
        app.views.sv.dlg = dlg;
    }
    for (ch, arg) in ops {
        app.sh.call("sv_op", &ch, arg);
    }
}

#[allow(dead_code)]
fn unused(_: Color32) {}


fn dialogs(app: &mut GlassApp, ctx: &egui::Context) {
    let Some(d) = app.views.sv.dlg.take() else { return };
    let mut next: Option<Option<Dlg>> = None; // Some(None) = close
    let mut ops: Vec<(String, Value)> = Vec::new();
    let mut keep = true;
    match &d {
        Dlg::Conflict(r) => {
            let closed = modal(ctx, "sv_conflict", 600.0, |ui| {
                h2(ui, &format!("Conflict: {}", r.name), 20.0);
                text_wrap(ui, "This world was changed both on this computer and in the cloud (or it is unclear which version is newer). The launcher never merges two versions of a world automatically – choose what to keep. No option deletes data without a backup.", 13.5, MUTED);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        text_bold(ui, "This computer", 14.0, TEXT);
                        text(ui, format!("{} {} · {}", r.lfiles, plural(r.lfiles as i64, "file", "files"), fmt_bytes(r.lsize)), 13.0, MUTED);
                    });
                    ui.add_space(40.0);
                    ui.vertical(|ui| {
                        text_bold(ui, "GitHub", 14.0, TEXT);
                        text(ui, format!("{} {} · {}", r.rfiles, plural(r.rfiles as i64, "file", "files"), fmt_bytes(r.rsize)), 13.0, MUTED);
                        if !r.device.is_empty() {
                            text(ui, format!("From the computer “{}”", r.device), 12.5, FAINT);
                        }
                    });
                });
                ui.add_space(8.0);
                if btn("Keep both versions").icon("copy").primary().show(ui).clicked() {
                    ops.push(("sync:pull".into(), json!({"key": r.key, "instId": r.inst_id, "mode": "copy", "confirmOverwrite": false, "allowVersionMismatch": false})));
                    next = Some(None);
                }
                text_wrap(ui, format!("I will download the cloud version as a separate world “{} (GitHub …)”. Your local one stays untouched. You then decide which one to upload.", r.name), 12.5, FAINT);
                ui.add_space(6.0);
                if btn("Use the cloud version").icon("arrow-down").show(ui).clicked() {
                    next = Some(Some(Dlg::Replace(r.clone(), false)));
                }
                text_wrap(ui, "The local version is backed up and replaced with the GitHub version.", 12.5, FAINT);
                ui.add_space(6.0);
                if btn("Use the version from this computer").icon("arrow-up").show(ui).clicked() {
                    next = Some(Some(Dlg::Force(r.clone())));
                }
                text_wrap(ui, "I will upload it to GitHub as a new commit. The cloud version stays in the repository history (it can be recovered).", 12.5, FAINT);
                ui.add_space(8.0);
                if btn("Close").ghost().show(ui).clicked() {
                    next = Some(None);
                }
            });
            if closed {
                keep = false;
            }
        }
        Dlg::Replace(r, ack) => {
            let mismatch = !r.meta_mc.is_empty() && !r.inst_mc.is_empty() && r.meta_mc != r.inst_mc;
            let mut ack = *ack;
            let closed = modal(ctx, "sv_replace", 480.0, |ui| {
                h2(ui, "Replace the local world?", 20.0);
                text_wrap(ui, format!("The local version of “{}” will be backed up ({}) and the GitHub version downloaded in its place.", r.name, fmt_bytes(r.lsize)), 13.5, MUTED);
                if mismatch {
                    text_wrap(ui, format!("The world was saved in Minecraft {}, but the instance is {}.", r.meta_mc, r.inst_mc), 13.0, EMBER);
                    ui.horizontal(|ui| {
                        checkbox(ui, &mut ack);
                        text(ui, "I understand the risk of a version mismatch", 13.0, TEXT);
                    });
                }
                ui.horizontal(|ui| {
                    let go = btn("Replace").danger().show(ui);
                    if go.clicked() && (!mismatch || ack) {
                        ops.push(("sync:pull".into(), json!({"key": r.key, "instId": r.inst_id, "mode": "replace", "confirmOverwrite": true, "allowVersionMismatch": mismatch})));
                        next = Some(None);
                    }
                    if btn("Cancel").ghost().show(ui).clicked() {
                        next = Some(None);
                    }
                });
            });
            if closed {
                keep = false;
            } else if next.is_none() {
                next = Some(Some(Dlg::Replace(r.clone(), ack)));
            }
        }
        Dlg::Force(r) => {
            let closed = modal(ctx, "sv_force", 480.0, |ui| {
                h2(ui, "Upload this version?", 20.0);
                text_wrap(ui, format!("“{}” ({}) will be uploaded to GitHub. It can take a while, and GitHub limits repository sizes. Older cloud versions stay in the repository history.", r.name, fmt_bytes(r.lsize.max(r.push_bytes))), 13.5, MUTED);
                ui.horizontal(|ui| {
                    if btn("Upload").icon("arrow-up").primary().show(ui).clicked() {
                        let force = if r.state == "conflict" { json!([r.key]) } else { json!([]) };
                        ops.push(("sync:push".into(), json!({"keys": [r.key], "force": force})));
                        next = Some(None);
                    }
                    if btn("Cancel").ghost().show(ui).clicked() {
                        next = Some(None);
                    }
                });
            });
            if closed {
                keep = false;
            }
        }
        Dlg::Delete(r) => {
            let closed = modal(ctx, "sv_delete", 480.0, |ui| {
                h2(ui, "Delete from cloud?", 20.0);
                text_wrap(ui, format!("“{}” will be removed from the GitHub repository (it stays in its history). The local world is not touched.", r.name), 13.5, MUTED);
                ui.horizontal(|ui| {
                    if btn("Delete").danger().show(ui).clicked() {
                        ops.push(("sync:deleteRemote".into(), json!({"key": r.key})));
                        next = Some(None);
                    }
                    if btn("Cancel").ghost().show(ui).clicked() {
                        next = Some(None);
                    }
                });
            });
            if closed {
                keep = false;
            }
        }
        Dlg::Pick(r, sel) => {
            let items: Vec<(String, String)> = app.sh.instances.iter().map(|i| (s(i, "id").to_string(), s(i, "name").to_string())).collect();
            let mut sel = sel.clone();
            let closed = modal(ctx, "sv_pick", 480.0, |ui| {
                h2(ui, "Choose an instance", 20.0);
                text_wrap(ui, format!("Where should “{}” be downloaded to?", r.name), 13.5, MUTED);
                let its: Vec<(&str, String)> = items.iter().map(|(i, n)| (i.as_str(), n.clone())).collect();
                dropdown(ui, "sv_pick_dd", &its, &mut sel, 380.0);
                ui.horizontal(|ui| {
                    if btn("Download").icon("arrow-down").primary().show(ui).clicked() && !sel.is_empty() {
                        ops.push(("sync:pull".into(), json!({"key": r.key, "instId": sel, "mode": "replace", "confirmOverwrite": false, "allowVersionMismatch": false})));
                        next = Some(None);
                    }
                    if btn("Cancel").ghost().show(ui).clicked() {
                        next = Some(None);
                    }
                });
            });
            if closed {
                keep = false;
            } else if next.is_none() {
                next = Some(Some(Dlg::Pick(r.clone(), sel)));
            }
        }
    }
    match next {
        Some(n) => app.views.sv.dlg = n,
        None => {
            if keep {
                app.views.sv.dlg = Some(d);
            }
        }
    }
    for (ch, arg) in ops {
        app.sh.call("sv_op", &ch, arg);
    }
}
