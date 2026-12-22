//! Console: installation log and game output with level filter, search and wrap.
use egui::{pos2, vec2, Color32, FontFamily, FontId, Rect, Sense, Ui};

use super::super::theme::*;
use super::super::widgets::*;
use super::super::GlassApp;
use super::page_head;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rank {
    Normal,
    Dim,
    Ok,
    Warn,
    Err,
}

fn classify(l: &str) -> Rank {
    let b = l.as_bytes();
    let has_prefix = b.len() > 9 && b[2] == b':' && b[5] == b':';
    if has_prefix {
        let lvl = &l[9..l.len().min(14)];
        if lvl.starts_with("ERROR") {
            return Rank::Err;
        }
        if lvl.starts_with("WARN") {
            return Rank::Warn;
        }
        if lvl.starts_with("DEBUG") {
            return Rank::Dim;
        }
        let rest = l[9..].trim_start_matches("INFO").trim_start();
        if rest.starts_with('✓') || rest.starts_with('▶') || rest.starts_with("===") {
            return Rank::Ok;
        }
    }
    if l.starts_with('✗') || l.contains("ERROR") || l.contains("FATAL") || l.contains("Exception") {
        return Rank::Err;
    }
    if l.starts_with('⚠') || l.contains("WARN") {
        return Rank::Warn;
    }
    if l.starts_with('✓') || l.starts_with('▶') {
        return Rank::Ok;
    }
    if l.starts_with("[installer]") || l.starts_with('■') {
        return Rank::Dim;
    }
    Rank::Normal
}

fn color(r: Rank) -> Color32 {
    match r {
        Rank::Err => Color32::from_rgb(0xff, 0x8d, 0xa1),
        Rank::Warn => Color32::from_rgb(0xff, 0xc0, 0x8f),
        Rank::Ok => Color32::from_rgb(0x82, 0xf0, 0xb8),
        Rank::Dim => Color32::from_rgb(0x7e, 0x86, 0xad),
        Rank::Normal => Color32::from_rgb(0xc8, 0xcc, 0xee),
    }
}

pub fn show(app: &mut GlassApp, ui: &mut Ui) {
    let mut open_logs = false;
    let mut copy = false;
    let mut clear = false;
    page_head(ui, "Console", "Installation log and game output. Useful when something goes wrong.", |ui| {
        if btn("Clear").icon("eraser").show(ui).clicked() {
            clear = true;
        }
        if btn("Copy").icon("copy").show(ui).clicked() {
            copy = true;
        }
        if btn("Logs folder").icon("folder").show(ui).clicked() {
            open_logs = true;
        }
    });
    if open_logs {
        app.sh.call("noop", "shell:openLogs", serde_json::Value::Null);
    }
    if clear {
        app.sh.logs.clear();
    }
    let mut copied = false;
    let v = &mut app.views;
    if v.log_level.is_empty() {
        v.log_level = "all".into();
        v.log_wrap = true;
    }
    ui.add_space(-6.0);
    let tools_rect = {
        let w = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(w, 49.0), Sense::hover());
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
        r.spacing_mut().item_spacing.x = 12.0;
        segmented(&mut r, &[("all", "All".into()), ("warn", "Warnings and errors".into()), ("err", "Errors".into())], &mut v.log_level, false);
        field_full(&mut r, &mut v.log_q, "Filter lines…", 240.0, false, None, 37.0, 14.0, 14.5);
        r.add_space(4.0);
        checkbox(&mut r, &mut v.log_wrap);
        r.add_space(-2.0);
        text(&mut r, "Wrap lines", 13.0, TEXT);
        row
    };
    ui.add_space(12.0 - ui.spacing().item_spacing.y);
    let q = v.log_q.trim().to_lowercase();
    let level = v.log_level.clone();
    let wrap = v.log_wrap;
    let rows: Vec<(&String, Rank)> = app
        .sh
        .logs
        .iter()
        .map(|l| (l, classify(l)))
        .filter(|(l, r)| (level == "all" || (level == "warn" && matches!(r, Rank::Warn | Rank::Err)) || (level == "err" && *r == Rank::Err)) && (q.is_empty() || l.to_lowercase().contains(&q)))
        .collect();
    if copy {
        let text: String = rows.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>().join("\n");
        ui.ctx().copy_text(text);
        copied = true;
    }
    let total_lines = app.sh.logs.len();
    let count_txt = if level != "all" || !q.is_empty() { format!("{} of {} lines", rows.len(), total_lines) } else { format!("{} {}", total_lines, if total_lines == 1 { "line" } else { "lines" }) };
    let cg = ui.painter().layout_no_wrap(crate::native::i18n::tr(&count_txt).into_owned(), bold(12.5), FAINT);
    let cp = pos2(tools_rect.right() - cg.size().x, tools_rect.center().y - cg.size().y / 2.0);
    ui.painter().galley(cp, cg, FAINT);

    let h = (ui.ctx().content_rect().height() - 290.0).max(280.0);
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    glass(ui.painter(), outer, 12.0);
    let inner = outer.shrink(6.0);
    sink(ui.painter(), inner, 8.0, Color32::from_rgb(0x0b, 0x0d, 0x1e));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink2(vec2(18.0, 14.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    let font = FontId::new(12.5, FontFamily::Monospace);
    egui::ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(true).show_rows(&mut child, 20.0, rows.len(), |ui, range| {
        for i in range {
            let (l, r) = &rows[i];
            let job = if wrap {
                let mut j = egui::text::LayoutJob::single_section((*l).clone(), egui::TextFormat::simple(font.clone(), color(*r)));
                j.wrap.max_width = ui.available_width();
                j
            } else {
                egui::text::LayoutJob::single_section((*l).clone(), egui::TextFormat::simple(font.clone(), color(*r)))
            };
            ui.add(egui::Label::new(job).selectable(true));
        }
    });
    let _ = Rect::ZERO;
    drop(rows);
    if copied {
        app.sh.toast("Log copied.", "ok");
    }
}
