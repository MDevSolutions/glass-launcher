//! Small helpers shared by the views.
use serde_json::Value;

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}
pub fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64()).unwrap_or(0)
}
pub fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(false)
}
pub fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
pub fn hue_of(id: &str) -> f32 {
    let mut x: u32 = 0;
    for c in id.chars() {
        x = (x.wrapping_mul(31).wrapping_add(c as u32)) % 360;
    }
    x as f32
}
pub fn accent_of(inst: &Value) -> f32 {
    inst.get("accent").and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or_else(|| hue_of(s(inst, "id")))
}
pub fn loader_label(inst: &Value) -> String {
    match inst.get("loader") {
        Some(l) if l.is_object() => {
            let t = s(l, "type");
            let name = match t {
                "forge" => "Forge",
                "neoforge" => "NeoForge",
                "fabric" => "Fabric",
                "quilt" => "Quilt",
                o => o,
            };
            format!("{name} {}", s(l, "version"))
        }
        _ => "Vanilla".to_string(),
    }
}
pub fn rel_time(ts: i64) -> String {
    if ts <= 0 {
        return "Never played".into();
    }
    let now = chrono::Utc::now().timestamp_millis();
    let days = (now - ts) / 86_400_000;
    match days {
        d if d <= 0 => "Played today".into(),
        1 => "Played yesterday".into(),
        d if d < 30 => format!("Played {d} days ago"),
        _ => format!("Played {}", chrono::DateTime::from_timestamp_millis(ts).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()),
    }
}
/// Name of a content source (cards in Discover).
pub fn source_label(o: &str) -> &'static str {
    match o {
        "modrinth" => "Modrinth",
        "github" => "GitHub",
        _ => "CurseForge",
    }
}
pub fn origin_label(o: &str) -> &'static str {
    match o {
        "modrinth" => "Modrinth",
        "github" => "GitHub",
        "custom" => "Custom instance",
        _ => "CurseForge",
    }
}

/// `fmtPlay` from the web UI.
pub fn fmt_play(sec: i64) -> String {
    if sec < 60 {
        return if sec > 0 { "less than a minute".into() } else { "0 min".into() };
    }
    let m = sec / 60;
    let h = m / 60;
    if h > 0 { format!("{} h {} min", h, m % 60) } else { format!("{m} min") }
}
