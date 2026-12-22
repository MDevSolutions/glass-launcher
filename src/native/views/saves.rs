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
    /// "Download the world?" / "Download and replace?" (row, instance id)
    Pull(Row, String),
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
                            // GitHub cannot send the browser back to the launcher, so the launcher comes to the front itself
                            #[cfg(windows)]
                            crate::native::win::raise();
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
            "Worlds go to a PRIVATE repository on your account. The launcher refuses to work with a public repository. The token is stored only in the launcher folder (encrypted with your Windows account)."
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
            help_box(ui, "pat", "How do I get a token?", |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let steps = [
                    "GitHub → Settings → Developer settings → Personal access tokens → Fine-grained tokens → Generate new token.",
                    "Repository access: “All repositories” (the launcher creates the repo itself) or “Only select repositories” – then first create an empty PRIVATE repository and select it.",
                    "Permissions → Repository: Administration = Read and write, Contents = Read and write. (Classic token: the “repo” scope.)",
                    "Paste the token above and click “Connect”. On your other computer do the same with the same user and repository.",
                ];
                for (i, st) in steps.iter().enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.25), Sense::hover());
                        let g = ui.painter().layout_no_wrap(format!("{}.", i + 1), body(13.5), MUTED);
                        ui.painter().galley(pos2(r.right() - g.size().x - 4.0, r.center().y - g.size().y / 2.0), g, MUTED);
                        text_wrap(ui, *st, 13.5, MUTED);
                    });
                }
                ui.add_space(8.0);
                if btn("Create a token on GitHub").icon("external").small().show(ui).clicked() {
                    app.sh.call("noop", "shell:external", json!({"url": "https://github.com/settings/personal-access-tokens/new"}));
                }
            });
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
    meta_time: f64,
    local: bool,
    remote: bool,
    lmtime: f64,
    valid: Option<bool>,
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
            meta_time: chrono::DateTime::parse_from_rfc3339(s(&w["remoteMeta"], "time")).map(|d| d.timestamp_millis() as f64).unwrap_or(0.0),
            local: b(w, "local"),
            remote: b(w, "remote"),
            lmtime: nf(w, "localMtime"),
            valid: None,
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
        meta_time: 0.0,
        local: true,
        remote: false,
        lmtime: nf(w, "mtime"),
        valid: w.get("valid").and_then(|x| x.as_bool()),
    }).collect()
}

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    dialogs(app, ui.ctx());
    let con = b(&app.sh.config, "githubConnected");
    if !app.views.sv.started {
        app.views.sv.started = true;
        refresh(app, false);
    } else if con && !app.views.sv.loading && app.views.sv.at.map(|t| t.elapsed().as_secs() > 30).unwrap_or(true) {
        refresh(app, false);
    }
    if con {
        ui.ctx().request_repaint_after(Duration::from_secs(5)); // the periodic check above
    }
    let all = rows(app);
    let up: Vec<Row> = all.iter().filter(|r| r.state == "push" || r.state == "local_only").cloned().collect();
    let down: Vec<Row> = all.iter().filter(|r| r.state == "pull" || r.state == "remote_only").cloned().collect();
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
    let (nu, nd) = (up.len(), down.len());
    let mut go_settings = false;
    let (mut push_all, mut pull_all) = (false, false);
    let hero_h;
    {
        // `.sync-hero`: padding 22 24, icon 54, text column (grow), buttons on the right
        let st = &app.views.sv;
        let (kind, title, sub): (&str, &str, String) = if !con {
            ("", "Sync is turned off", "Connect GitHub and the launcher creates a private repository for your worlds.".into())
        } else if !st.error.is_empty() {
            ("bad", "Could not check the cloud", st.error.clone())
        } else if st.loading && st.status.is_none() {
            ("", "Checking the cloud…", "Comparing worlds with the repository.".into())
        } else if st.status.is_none() {
            ("", "Saves", "Click Refresh to compare with the cloud.".into())
        } else if nu + nd + bad == 0 {
            ("", "Everything is in sync", "You can safely switch to your other computer.".into())
        } else {
            ("attn", if bad > 0 { "Some worlds need a decision" } else { "Sync pending" }, "Below you can see what will be uploaded or downloaded. Each world is synced with one click.".into())
        };
        let ic = if st.loading { "refresh" } else if kind == "bad" { "alert" } else if !kind.is_empty() { "cloud-sync" } else if !con { "cloud-up" } else { "check" };
        let ic_col = match kind { "attn" => EMBER, "bad" => DANGER, _ => DIAMOND };
        // right-hand buttons width
        let mut bw = 0.0;
        let mut labels: Vec<(String, bool)> = vec![];
        if !con {
            labels.push(("Set up".into(), true));
        } else {
            if nd > 0 { labels.push((format!("Download all ({nd})"), false)); }
            if nu > 0 { labels.push((format!("Upload all ({nu})"), true)); }
        }
        for (l, _) in &labels {
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(l).into_owned(), bold(14.0), TEXT);
            bw += g.size().x + 36.0 + if l == "Set up" { 0.0 } else { 26.0 };
        }
        if labels.len() > 1 { bw += 12.0 * (labels.len() as f32 - 1.0); }
        let full_w = ui.available_width();
        let grow_w = (full_w - 2.0 - 48.0 - 54.0 - 20.0 - if labels.is_empty() { 0.0 } else { 20.0 + bw }).max(260.0);
        // text column height
        let gp = ui.painter().layout(crate::native::i18n::tr(&sub).into_owned(), body(14.0), MUTED, grow_w);
        let nlines = (gp.size().y / gp.rows.first().map(|r| r.height()).unwrap_or(18.0)).round().max(1.0);
        let sub_h = nlines * 21.0;
        let mut chips: Vec<(String, ChipKind)> = vec![];
        if con {
            chips.push((format!("{}/{}", s(&app.sh.config, "githubUser"), s(&app.sh.config, "githubRepo")), ChipKind::Accent));
            chips.push(("private ✓".into(), ChipKind::Diamond));
            let dn = s(&app.sh.config, "deviceName");
            chips.push((format!("Computer: {}", if dn.is_empty() { crate::native::i18n::tr("this one").into_owned() } else { dn.to_string() }), ChipKind::Plain));
            if nu > 0 { chips.push((format!("↑ {nu} to upload"), ChipKind::Accent)); }
            if nd > 0 { chips.push((format!("↓ {nd} to download"), ChipKind::Diamond)); }
            if bad > 0 { chips.push((plural_n(bad as i64, "conflict", "conflicts"), ChipKind::Warn)); }
        }
        // lay chips out in rows
        let mut rows_c: Vec<Vec<(String, ChipKind, f32)>> = vec![vec![]];
        let mut x = 0.0;
        for (l, k) in &chips {
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(l).into_owned(), bold(12.0), TEXT);
            let w = g.size().x + 22.0;
            if x > 0.0 && x + w > grow_w { rows_c.push(vec![]); x = 0.0; }
            rows_c.last_mut().unwrap().push((l.clone(), *k, w));
            x += w + 6.0;
        }
        let chips_h = if chips.is_empty() { 0.0 } else { 10.0 + rows_c.len() as f32 * 26.0 + (rows_c.len() as f32 - 1.0) * 6.0 };
        let text_h = 31.5 + 2.0 + sub_h + chips_h;
        let inner_h = text_h.max(54.0);
        hero_h = inner_h + 2.0 * 23.0;
        let (rect, _) = ui.allocate_exact_size(vec2(full_w, hero_h), Sense::hover());
        glass(ui.painter(), rect, 12.0);
        if kind == "attn" {
            ui.painter().rect_filled(rect, 12u8, rgba(255, 161, 97, 0.05));
        }
        let cy = rect.center().y;
        let ib = Rect::from_min_size(pos2(rect.left() + 25.0, cy - 27.0), vec2(54.0, 54.0));
        sink(ui.painter(), ib, 12.0, FIELD_BG);
        paint_icon(ui, Rect::from_center_size(ib.center(), vec2(28.0, 28.0)), ic, ic_col);
        let tx = ib.right() + 20.0;
        let ty = rect.top() + 23.0 + (inner_h - text_h) / 2.0;
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(title).into_owned(), heading(21.0), TEXT);
        ui.painter().galley(pos2(tx, ty + (31.5 - g.size().y) / 2.0), g, TEXT);
        let g = ui.painter().layout(crate::native::i18n::tr(&sub).into_owned(), body(14.0), MUTED, grow_w, );
        let lh = g.rows.first().map(|r| r.height()).unwrap_or(21.0);
        let _ = lh;
        let mut yy = ty + 31.5 + 2.0;
        // paint line by line to get a 21px line box
        let tr_sub = crate::native::i18n::tr(&sub).into_owned();
        let lines = wrap_lines(ui, &tr_sub, 14.0, grow_w, false);
        for l in lines.iter() {
            let g = ui.painter().layout_no_wrap(l.clone(), body(14.0), MUTED);
            ui.painter().galley(pos2(tx, yy + (21.0 - g.size().y) / 2.0), g, MUTED);
            yy += 21.0;
        }
        yy = ty + 31.5 + 2.0 + sub_h + 10.0;
        for row in &rows_c {
            let mut cx = tx;
            for (l, k, w) in row {
                let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(cx, yy), vec2(*w, 26.0))));
                chip(&mut cui, l, *k);
                cx += w + 6.0;
            }
            yy += 32.0;
        }
        if !labels.is_empty() {
            let br = Rect::from_min_max(pos2(rect.right() - 25.0 - bw, cy - 21.5), pos2(rect.right() - 25.0, cy + 21.5));
            let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br).layout(egui::Layout::right_to_left(egui::Align::Center)));
            bui.spacing_mut().item_spacing.x = 12.0;
            for (l, prim) in labels.iter().rev() {
                let mut bt = btn(l);
                if *prim { bt = bt.primary(); }
                if l.starts_with("Upload") { bt = bt.icon("arrow-up"); }
                if l.starts_with("Download") { bt = bt.icon("arrow-down"); }
                if bt.show(&mut bui).clicked() {
                    if l == "Set up" { go_settings = true; } else if *prim { push_all = true; } else { pull_all = true; }
                }
            }
        }
    }
    let _ = hero_h;
    if go_settings {
        app.views.settings_tab = "sync".into();
        app.sh.goto = Some(View::Settings);
    }
    if con {
        ui.add_space(16.0 - ui.spacing().item_spacing.y);
        let mut on = b(&app.sh.config["extra"], "autoCloud") || b(&app.sh.config, "autoCloud");
        let was = on;
        panel(ui, 18.0, |ui| {
            srow(ui, true, "Automatic cloud", "Before a game the launcher downloads newer worlds, after it uploads the changes. When a world changed on both sides, it asks. Worlds over 1.5 GB and changes over 300 MB wait for you.", |ui| {
                switch(ui, &mut on);
            });
        });
        if on != was {
            super::settings::set_cfg(app, "autoCloud", json!(on));
        }
    }
    let blocked = app.sh.running.is_some();
    if blocked && con {
        ui.add_space(16.0 - ui.spacing().item_spacing.y);
        notice(ui, "The game is running – sync is blocked until you close it.", false);
    }
    if push_all {
        let keys: Vec<String> = up.iter().map(|r| r.key.clone()).collect();
        let bytes: f64 = up.iter().map(|r| if r.push_bytes > 0.0 { r.push_bytes } else { r.lsize }).sum();
        if bytes > 500.0 * 1048576.0 {
            app.views.sv.dlg = Some(Dlg::Force(Row { key: keys.join("\u{1}"), name: format!("{} worlds", keys.len()), lsize: bytes, state: "bulk".into(), ..up[0].clone() }));
        } else {
            app.sh.call("sv_op", "sync:push", json!({"keys": keys, "force": []}));
        }
    }
    if pull_all {
        for r in down.iter().filter(|r| !r.inst_id.is_empty() && !r.bad) {
            app.sh.call("sv_op", "sync:pull", json!({"key": r.key, "instId": r.inst_id, "mode": "replace", "confirmOverwrite": false, "allowVersionMismatch": false}));
        }
    }
    if all.is_empty() {
        if !app.views.sv.loading {
            ui.add_space(16.0 - ui.spacing().item_spacing.y);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
            glass(ui.painter(), rect, 12.0);
            let c = rect.center();
            let gem = Rect::from_center_size(pos2(c.x, rect.top() + 70.0), vec2(80.0, 80.0));
            sink(ui.painter(), gem, 18.0, FIELD_BG);
            paint_icon(ui, Rect::from_center_size(gem.center(), vec2(38.0, 38.0)), "cloud-up", DIAMOND);
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("No worlds yet").into_owned(), heading(21.0), TEXT);
            ui.painter().galley(pos2(c.x - g.size().x / 2.0, rect.top() + 126.0), g, TEXT);
            let g = ui.painter().layout_no_wrap(crate::native::i18n::tr("Play in any instance – the world will show up here and can then be synced.").into_owned(), body(14.0), MUTED);
            ui.painter().galley(pos2(c.x - g.size().x / 2.0, rect.top() + 164.0), g, MUTED);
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
    let pl = app.sh.lang_pl();
    ui.add_space(-ui.spacing().item_spacing.y);
    ui.spacing_mut().item_spacing.y = 0.0;
    for (name, mut list) in groups {
        list.sort_by(|a, b| order(&a.state).cmp(&order(&b.state)).then(b.lmtime.partial_cmp(&a.lmtime).unwrap_or(std::cmp::Ordering::Equal)));
        // `.sv-group`: 13px uppercase, 800, letter-spacing .08em, margin 22 4 10
        ui.add_space(22.0);
        let (gr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 19.5), Sense::hover());
        let mut x = gr.left() + 4.0;
        for ch in crate::native::i18n::tr(&name).to_uppercase().chars() {
            let g = ui.painter().layout_no_wrap(ch.to_string(), bold(13.0), FAINT);
            let gw = g.size().x;
            ui.painter().galley(pos2(x, gr.center().y - g.size().y / 2.0), g, FAINT);
            x += gw + 1.04;
        }
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(&format!(" · {}", plural(list.len() as i64, "world", "worlds"))).into_owned(), body(12.5), MUTED);
        ui.painter().galley(pos2(x + 12.0, gr.center().y - g.size().y / 2.0), g, MUTED);
        ui.add_space(10.0);
        for (i, r) in list.iter().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
            }
            let (dir, text_s, label) = row_plan(r, pl);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 88.5), Sense::hover());
            glass(ui.painter(), rect, 12.0);
            let icon_name = match dir { "up" => "arrow-up", "down" => "arrow-down", "conflict" => "alert", "ok" => "check", _ => "cloud-sync" };
            let col = match dir { "up" => Color32::from_rgb(0xc7, 0xb8, 0xff), "down" => DIAMOND, "conflict" => EMBER, "ok" => OK, _ => MUTED };
            let bar_col = match dir { "up" => AMETHYST, "down" => DIAMOND, "conflict" => EMBER, "ok" => OK, _ => white(0.12) };
            ui.painter().with_clip_rect(Rect::from_min_size(rect.min, vec2(4.0, rect.height()))).rect_filled(rect, 12u8, bar_col);
            let ib = Rect::from_min_size(pos2(rect.left() + 19.0, rect.center().y - 19.0), vec2(38.0, 38.0));
            sink(ui.painter(), ib, 10.0, FIELD_BG);
            paint_icon(ui, Rect::from_center_size(ib.center(), vec2(20.0, 20.0)), icon_name, col);
            // right side: [action] [more]
            let more = Rect::from_min_size(pos2(rect.right() - 17.0 - 40.0, rect.center().y - 20.0), vec2(40.0, 40.0));
            let mut right_edge = more.left() - 8.0;
            let sub = [r.inst_name.as_str(), r.inst_mc.as_str()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
            let warn = if r.bad { "The cloud contains files with unsafe names – download blocked." } else if r.local && r.valid == Some(false) { "No level.dat file – this may not be a world." } else { "" };
            let line3 = if warn.is_empty() { text_s } else { warn.to_string() };
            if !label.is_empty() && !r.bad && !blocked {
                let w = {
                    let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(label).into_owned(), bold(13.0), TEXT);
                    g.size().x + 26.0 + 16.0 + 8.0
                };
                let br = Rect::from_min_size(pos2(right_edge - w, rect.center().y - 17.75), vec2(w, 35.5));
                let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(br));
                let mut bt = btn(label).icon(icon_name).small();
                bt = if dir == "conflict" { bt.warn() } else { bt.primary() };
                if bt.show(&mut bui).clicked() {
                    if dir == "conflict" {
                        dlg = Some(Dlg::Conflict((*r).clone()));
                    } else if dir == "up" {
                        if r.push_bytes.max(r.lsize) > 500.0 * 1048576.0 {
                            dlg = Some(Dlg::Force((*r).clone()));
                        } else {
                            ops.push(("sync:push".into(), json!({"keys": [r.key], "force": []})));
                        }
                    } else if !r.inst_id.is_empty() {
                        if !r.meta_mc.is_empty() && !r.inst_mc.is_empty() && r.meta_mc != r.inst_mc {
                            dlg = Some(Dlg::Pull((*r).clone(), r.inst_id.clone()));
                        } else {
                            ops.push(("sync:pull".into(), json!({"key": r.key, "instId": r.inst_id, "mode": "replace", "confirmOverwrite": false, "allowVersionMismatch": false})));
                        }
                    } else {
                        let first = app.sh.instances.first().map(|i| s(i, "id").to_string()).unwrap_or_default();
                        dlg = Some(Dlg::Pick((*r).clone(), first));
                    }
                }
                right_edge -= w + 8.0;
            }
            // more menu
            let mut items: Vec<(&str, String, bool)> = vec![];
            let mut idx: Vec<u8> = vec![];
            if !r.inst_id.is_empty() { items.push(("folder", "Open saves folder".into(), false)); idx.push(0); }
            if r.local && r.remote && r.state != "conflict" { items.push(("cloud-up", "Force upload of my version".into(), false)); idx.push(1); }
            if r.remote { items.push(("trash", "Delete from cloud…".into(), true)); idx.push(2); }
            if !items.is_empty() {
                let menu_id = ui.id().with(("svmenu", &r.key));
                let mr = ui.interact(more, ui.id().with(("svmore", &r.key)), Sense::click());
                if mr.hovered() {
                    ui.painter().rect_filled(more, 7u8, white(0.07));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                paint_icon(ui, Rect::from_center_size(more.center(), vec2(18.0, 18.0)), "more", if mr.hovered() { Color32::WHITE } else { MUTED });
                if mr.clicked() {
                    menu_open(ui.ctx(), menu_id, true);
                }
                if let Some(i) = popup_menu(ui.ctx(), menu_id, more, &items) {
                    match idx[i] {
                        0 => app.sh.call("noop", "instance:folder", json!({"id": r.inst_id, "sub": "saves"})),
                        1 => dlg = Some(Dlg::Force(Row { state: "force".into(), ..(*r).clone() })),
                        _ => dlg = Some(Dlg::Delete((*r).clone())),
                    }
                }
            }
            // text (clipped before the buttons)
            let tx = ib.right() + 16.0;
            let clip = Rect::from_min_max(pos2(tx, rect.top()), pos2(right_edge - 8.0, rect.bottom()));
            let pp = ui.painter().with_clip_rect(clip);
            let g = pp.layout_no_wrap(r.name.clone(), heading(16.0), TEXT);
            pp.galley(pos2(tx, rect.top() + 15.0 + (19.0 - g.size().y) / 2.0), g, TEXT);
            let g = pp.layout_no_wrap(crate::native::i18n::tr(&sub).into_owned(), body(12.5), MUTED);
            pp.galley(pos2(tx, rect.top() + 34.0 + (18.8 - g.size().y) / 2.0), g, MUTED);
            let g = pp.layout_no_wrap(crate::native::i18n::tr(&line3).into_owned(), bold(12.5), TEXT);
            pp.galley(pos2(tx, rect.top() + 54.7 + (18.8 - g.size().y) / 2.0), g, TEXT);
        }
    }
    if dlg.is_some() {
        app.views.sv.dlg = dlg;
    }
    for (ch, arg) in ops {
        app.sh.call("sv_op", &ch, arg);
    }
}

fn plural_n(n: i64, one: &str, many: &str) -> String {
    plural(n, one, many)
}

/// Greedy word wrap into lines that fit `width` at `size` px.
fn wrap_lines(ui: &Ui, s: &str, size: f32, width: f32, bold_f: bool) -> Vec<String> {
    let font = if bold_f { bold(size) } else { body(size) };
    let mut out: Vec<String> = vec![];
    let mut cur = String::new();
    for w in s.split(' ') {
        let cand = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
        let g = ui.painter().layout_no_wrap(cand.clone(), font.clone(), TEXT);
        if g.size().x > width && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            cur = w.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn fmt_when(ms: f64, pl: bool) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let Some(d) = Local.timestamp_millis_opt(ms as i64).single() else { return "—".into() };
    let mon_en = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mon_pl = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];
    let m = if pl { mon_pl } else { mon_en }[d.month0() as usize];
    format!("{} {} {}, {}", d.day(), m, d.year(), d.format("%H:%M"))
}

/// (direction, line text, button label) like `svPlan` in the web UI.
fn row_plan(r: &Row, pl: bool) -> (&'static str, String, &'static str) {
    let who = if r.device.is_empty() { "the cloud".to_string() } else { format!("“{}”", r.device) };
    let when = if r.meta_time > 0.0 { fmt_when(r.meta_time, pl) } else { String::new() };
    match r.state.as_str() {
        "local_only" => ("up", format!("New world – not in the cloud yet · {}", fmt_bytes(r.lsize)), "Upload"),
        "push" => ("up", format!("{} changed {} ({}) to upload", r.push_files, if r.push_files == 1 { "file" } else { "files" }, fmt_bytes(r.push_bytes)), "Upload"),
        "pull" => ("down", format!("Newer version from {}{} · {} {} ({})", who, if when.is_empty() { String::new() } else { format!(", {when}") }, r.pull_files, if r.pull_files == 1 { "file" } else { "files" }, fmt_bytes(r.pull_bytes)), "Download"),
        "remote_only" => ("down", format!("Only in the cloud · {}{}", fmt_bytes(r.rsize), if r.device.is_empty() { String::new() } else { format!(" · from {who}") }), "Download"),
        "conflict" => ("conflict", "Changed on both computers – choose which version to keep".into(), "Resolve"),
        "synced" => ("ok", format!("Up to date{}", if r.last_synced > 0.0 { format!(" · synced {}", fmt_when(r.last_synced, pl)) } else { String::new() }), ""),
        _ => ("none", if r.local { format!("{} · {} {}", fmt_bytes(r.lsize), r.lfiles, if r.lfiles == 1 { "file" } else { "files" }) } else { String::new() }, ""),
    }
}

/// `.opt` button of the conflict dialog: border, title 14/700 and a 13px description.
fn opt_btn(ui: &mut Ui, title: &str, desc: &str, rec: bool) -> bool {
    let w = ui.available_width();
    let mut job = egui::text::LayoutJob::single_section(crate::native::i18n::tr(desc).into_owned(), egui::TextFormat { font_id: body(13.0), color: MUTED, line_height: Some(19.5), ..Default::default() });
    job.wrap.max_width = w - 34.0 + 4.0;
    let g = ui.painter().layout_job(job);
    let h = 2.0 + 28.0 + 21.0 + 4.0 + g.size().y;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let hov = resp.hovered();
    glass(ui.painter(), rect, 8.0);
    if hov {
        gradient_rrect(ui.painter(), rect, 8.0, 145.0, &[(0.0, rgba(154, 123, 255, 0.14)), (1.0, white(0.03))]);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bd = if hov { rgba(154, 123, 255, 0.6) } else if rec { rgba(77, 227, 208, 0.45) } else { white(0.10) };
    ui.painter().rect_stroke(rect, 8u8, egui::Stroke::new(1.0, bd), egui::StrokeKind::Inside);
    let t = ui.painter().layout_no_wrap(crate::native::i18n::tr(title).into_owned(), bold(14.0), TEXT);
    ui.painter().galley(pos2(rect.left() + 17.0, rect.top() + 15.0 + (21.0 - t.size().y) / 2.0), t, TEXT);
    ui.painter().galley(pos2(rect.left() + 17.0, rect.top() + 15.0 + 25.0), g, MUTED);
    resp.clicked()
}

fn side_box(ui: &mut Ui, rect: Rect, title: &str, lines: &[String]) {
    sink(ui.painter(), rect, 8.0, Color32::from_rgb(0x0f, 0x12, 0x26));
    let t = ui.painter().layout_no_wrap(crate::native::i18n::tr(title).into_owned(), bold(14.0), TEXT);
    ui.painter().galley(pos2(rect.left() + 14.0, rect.top() + 14.0 + (21.0 - t.size().y) / 2.0), t, TEXT);
    for (k, l) in lines.iter().enumerate() {
        let g = ui.painter().layout_no_wrap(crate::native::i18n::tr(l).into_owned(), body(13.0), MUTED);
        ui.painter().galley(pos2(rect.left() + 14.0, rect.top() + 14.0 + 21.0 + 4.0 + k as f32 * 23.5 + (19.5 - g.size().y) / 2.0), g, MUTED);
    }
}

fn mismatch_of(app: &GlassApp, r: &Row) -> (bool, String) {
    let inst_mc = app.sh.instances.iter().find(|i| s(i, "id") == r.inst_id).map(|i| s(i, "mcVersion").to_string()).filter(|m| !m.is_empty()).unwrap_or_else(|| r.inst_mc.clone());
    (!r.meta_mc.is_empty() && !inst_mc.is_empty() && r.meta_mc != inst_mc, inst_mc)
}

fn dialogs(app: &mut GlassApp, ctx: &egui::Context) {
    // screenshot hook: GLASS_SV_DLG=conflict|replace|force|bigup|delete|pull|pick
    if app.views.sv.dlg.is_none() {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if let Ok(k) = std::env::var("GLASS_SV_DLG") {
            if !DONE.load(std::sync::atomic::Ordering::Relaxed) {
                let all = rows(app);
                let pick = |st: &str| all.iter().find(|r| r.state == st).cloned();
                let d = match k.as_str() {
                    "conflict" => pick("conflict").map(Dlg::Conflict),
                    "replace" => pick("conflict").map(|r| Dlg::Replace(r, false)),
                    "force" => pick("conflict").map(|r| Dlg::Force(Row { state: "force".into(), ..r })),
                    "bigup" => pick("push").map(|r| Dlg::Force(Row { lsize: 900.0 * 1048576.0, ..r })),
                    "delete" => pick("synced").map(Dlg::Delete),
                    "pull" => pick("pull").map(|r| { let i = r.inst_id.clone(); Dlg::Pull(r, i) }),
                    "pick" => pick("pull").map(|r| Dlg::Pick(r, String::new())),
                    _ => None,
                };
                if let Some(d) = d {
                    DONE.store(true, std::sync::atomic::Ordering::Relaxed);
                    app.views.sv.dlg = Some(d);
                }
            }
        }
    }
    let Some(d) = app.views.sv.dlg.take() else { return };
    let pl = app.sh.lang_pl();
    let mut next: Option<Option<Dlg>> = None; // Some(None) = close
    let mut ops: Vec<(String, Value)> = Vec::new();
    let mut keep = true;
    match &d {
        Dlg::Conflict(r) => {
            let closed = modal(ctx, "sv_conflict", 520.0, |ui| {
                h2(ui, &format!("Conflict: {}", r.name), 24.0);
                text_wrap(ui, "This world was changed both on this computer and in the cloud (or it is unclear which version is newer). The launcher never merges two versions of a world automatically – choose what to keep. No option deletes data permanently.", 14.0, MUTED);
                // `.sides`: two equal boxes, gap 12
                let w = ui.available_width();
                let l1 = vec![format!("{} · {}", plural(r.lfiles as i64, "file", "files"), fmt_bytes(r.lsize)), format!("Changed: {}", fmt_when(r.lmtime, pl))];
                let mut l2 = vec![format!("{} · {}", plural(r.rfiles as i64, "file", "files"), fmt_bytes(r.rsize))];
                if r.meta_time > 0.0 || !r.device.is_empty() {
                    l2.push(format!("From the computer “{}”", if r.device.is_empty() { "?" } else { &r.device }));
                    if r.meta_time > 0.0 {
                        l2.push(fmt_when(r.meta_time, pl));
                    }
                }
                let n = l1.len().max(l2.len()) as f32;
                let h = 28.0 + 21.0 + n * 23.5;
                let (sr, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                let cw = (w - 12.0) / 2.0;
                side_box(ui, Rect::from_min_size(sr.min, vec2(cw, h)), "This computer", &l1);
                side_box(ui, Rect::from_min_size(pos2(sr.left() + cw + 12.0, sr.top()), vec2(cw, h)), "GitHub", &l2);
                if opt_btn(ui, "Keep both versions", &format!("I will download the cloud version as a separate world “{} (GitHub …)”. Your local one stays untouched. You then decide which one to upload.", r.name), true) {
                    ops.push(("sync:pull".into(), json!({"key": r.key, "instId": r.inst_id, "mode": "copy", "confirmOverwrite": false, "allowVersionMismatch": false})));
                    next = Some(None);
                }
                if opt_btn(ui, "Use the cloud version", "The local version is backed up and replaced with the GitHub version.", false) {
                    next = Some(Some(Dlg::Replace(r.clone(), false)));
                }
                if opt_btn(ui, "Use the version from this computer", "I will upload it to GitHub as a new commit. The cloud version stays in the repository history (it can be recovered).", false) {
                    next = Some(Some(Dlg::Force(r.clone())));
                }
                modal_foot(ui, |ui| {
                    if btn("Close").ghost().show(ui).clicked() {
                        next = Some(None);
                    }
                });
            });
            if closed {
                keep = false;
            }
        }
        Dlg::Replace(r, _) => {
            let (mismatch, inst_mc) = mismatch_of(app, r);
            let body = format!("The local version of “{}” will be backed up ({}) and the GitHub version downloaded in its place.", r.name, fmt_bytes(r.lsize));
            let note = format!("The world was saved in Minecraft {}, but the instance is {}.", r.meta_mc, inst_mc);
            match ask_modal_n(ctx, "sv_replace", "Replace the local world?", &[body], if mismatch { Some(note.as_str()) } else { None }, "Replace", true, None, if mismatch { Some("I understand the risk of a version mismatch") } else { None }, true) {
                Some(true) => {
                    ops.push(("sync:pull".into(), json!({"key": r.key, "instId": r.inst_id, "mode": "replace", "confirmOverwrite": true, "allowVersionMismatch": mismatch})));
                    next = Some(None);
                }
                Some(false) => keep = false,
                None => {}
            }
        }
        Dlg::Force(r) => {
            let big = r.state != "force" && r.state != "conflict";
            let (title, body, confirm) = if big {
                let bytes = fmt_bytes(r.lsize.max(r.push_bytes));
                if r.state == "bulk" {
                    ("Large upload", format!("To upload: {bytes}. This may take a while. Continue?"), "Upload")
                } else {
                    ("Large upload", format!("To upload: {bytes}. GitHub limits repository sizes (a few GB is recommended) and the upload may take a while. Continue?"), "Upload")
                }
            } else if r.state == "conflict" {
                ("Overwrite the cloud version?", "The GitHub version will be replaced with the version from this computer. The old version stays in the repository’s commit history.".to_string(), "Upload and overwrite")
            } else {
                ("Overwrite the cloud version?", "The GitHub version will be replaced with the version from this computer. The old one stays in the commit history.".to_string(), "Upload and overwrite")
            };
            match ask_modal(ctx, "sv_force", title, &[body], confirm, false, None, None, true) {
                Some(true) => {
                    let keys: Vec<String> = r.key.split('\u{1}').map(String::from).collect();
                    let force = if big { json!([]) } else { json!(keys) };
                    ops.push(("sync:push".into(), json!({"keys": keys, "force": force})));
                    next = Some(None);
                }
                Some(false) => keep = false,
                None => {}
            }
        }
        Dlg::Delete(r) => {
            let body = format!("“{}” will disappear from the current version of the repository. Your local copy stays, and the data remains in the commit history on GitHub.", r.name);
            match ask_modal(ctx, "sv_delete", "Delete the world from GitHub?", &[body], "Delete from cloud", true, None, None, true) {
                Some(true) => {
                    ops.push(("sync:deleteRemote".into(), json!({"key": r.key})));
                    next = Some(None);
                }
                Some(false) => keep = false,
                None => {}
            }
        }
        Dlg::Pick(r, sel) => {
            let items: Vec<(String, String)> = app.sh.instances.iter().map(|i| (s(i, "id").to_string(), format!("{}\tMinecraft {}", s(i, "name"), s(i, "mcVersion")))).collect();
            let mut sel = sel.clone();
            let closed = modal(ctx, "sv_pick", 520.0, |ui| {
                h2(ui, "Which instance?", 24.0);
                text_wrap(ui, format!("The world “{}” has no place on this computer yet. Choose the instance you want to play it in.", r.name), 14.0, MUTED);
                if !r.meta_mc.is_empty() {
                    text_wrap(ui, format!("Saved in Minecraft {}.", r.meta_mc), 14.0, MUTED);
                }
                let its: Vec<(&str, String)> = items.iter().map(|(i, n)| (i.as_str(), n.clone())).collect();
                dropdown(ui, "sv_pick_dd", &its, &mut sel, 0.0);
                modal_foot(ui, |ui| {
                    if btn("Continue").primary().show(ui).clicked() && !sel.is_empty() {
                        let mut r2 = r.clone();
                        r2.inst_id = sel.clone();
                        next = Some(Some(Dlg::Pull(r2, sel.clone())));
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
        Dlg::Pull(r, inst_id) => {
            let inst = app.sh.instances.iter().find(|i| s(i, "id") == *inst_id).cloned();
            let inst_name = inst.as_ref().map(|i| s(i, "name").to_string()).unwrap_or_else(|| r.inst_name.clone());
            let mut r2 = r.clone();
            r2.inst_id = inst_id.clone();
            let (mismatch, inst_mc) = mismatch_of(app, &r2);
            let replacing = r.local;
            let (nf, nb) = if r.pull_files > 0 { (r.pull_files, r.pull_bytes) } else { (r.rfiles, r.rsize) };
            let mut body = vec![
                format!("I will download {} ({}) into the instance “{}”.", plural(nf as i64, "file", "files"), fmt_bytes(nb), inst_name),
                if replacing { "The current version of this world will be replaced with the cloud version. Anything that would disappear or change is first copied to a backup in the launcher’s data folder (Settings → Cloud saves → backups folder).".to_string() } else { "The world will be added to the instance. Nothing on this computer will be overwritten.".to_string() },
            ];
            if r.meta_time > 0.0 {
                body.push(format!("Last uploaded from the computer “{}”, {}.", if r.device.is_empty() { "?" } else { &r.device }, fmt_when(r.meta_time, pl)));
            }
            let note = format!("This world was saved in Minecraft {}, but the instance “{}” is {}. Opening a world in an older version can corrupt it.", r.meta_mc, inst_name, inst_mc);
            let title = if replacing { "Download and replace?" } else { "Download the world?" };
            match ask_modal_n(ctx, "sv_pull", title, &body, if mismatch { Some(note.as_str()) } else { None }, "Download", false, None, if mismatch { Some("I understand the risk and want to download anyway") } else { None }, true) {
                Some(true) => {
                    ops.push(("sync:pull".into(), json!({"key": r.key, "instId": inst_id, "mode": "replace", "confirmOverwrite": false, "allowVersionMismatch": mismatch})));
                    next = Some(None);
                }
                Some(false) => keep = false,
                None => {}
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
