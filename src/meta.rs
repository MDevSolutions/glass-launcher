//! Listy wersji Minecrafta i loaderów (do kreatora własnych instancji).
use serde::Serialize;
use serde_json::Value;

use crate::ctx::Ctx;
use crate::error::{Error, Result};

#[derive(Serialize, Clone, Debug)]
pub struct McVersion {
    pub id: String,
    /// "release" | "snapshot" | "old"
    #[serde(rename = "type")]
    pub kind: String,
    pub date: String,
}

pub async fn mc_versions(ctx: &Ctx) -> Result<Vec<McVersion>> {
    let m = crate::mojang::get_manifest(ctx).await?;
    Ok(m["versions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    let kind = match v["type"].as_str()? {
                        "release" => "release",
                        "snapshot" => "snapshot",
                        _ => "old",
                    };
                    Some(McVersion { id: v["id"].as_str()?.to_string(), kind: kind.into(), date: v["releaseTime"].as_str().unwrap_or("").to_string() })
                })
                .collect()
        })
        .unwrap_or_default())
}

#[derive(Serialize, Clone, Debug)]
pub struct LoaderVer {
    pub version: String,
    pub stable: bool,
    pub recommended: bool,
}

fn num_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(0)).collect()
}

fn fill(ep: &str, mc: &str) -> String {
    ep.replace("{mc}", mc)
}

fn neo_prefix(mc: &str) -> Option<String> {
    // 1.21 → "21.0.", 1.21.1 → "21.1.", 1.20.4 → "20.4."
    let mut p = mc.split('.');
    if p.next()? != "1" {
        return None;
    }
    let major = p.next()?;
    let minor = p.next().unwrap_or("0");
    Some(format!("{major}.{minor}."))
}

/// Wersje loadera dla danej wersji gry, najlepsze (stabilne, najnowsze) pierwsze.
pub async fn loader_versions(ctx: &Ctx, ty: &str, mc: &str) -> Result<Vec<LoaderVer>> {
    let mut out: Vec<LoaderVer> = vec![];
    match ty {
        "fabric" | "quilt" => {
            let ep = if ty == "fabric" { &ctx.ep.fabric_loaders } else { &ctx.ep.quilt_loaders };
            let r = ctx.http.get_json(ctx, &fill(ep, mc), &[]).await?;
            for e in r.as_array().cloned().unwrap_or_default() {
                let Some(v) = e["loader"]["version"].as_str() else { continue };
                let stable = e["loader"]["stable"].as_bool().unwrap_or(!v.contains('-'));
                out.push(LoaderVer { version: v.into(), stable, recommended: false });
            }
            if let Some(first) = out.iter_mut().find(|l| l.stable) {
                first.recommended = true;
            }
        }
        "forge" => {
            let r = ctx.http.get_json(ctx, &ctx.ep.forge_promos, &[]).await?;
            let promos = r["promos"].as_object().cloned().unwrap_or_default();
            let rec = promos.get(&format!("{mc}-recommended")).and_then(Value::as_str).map(String::from);
            let latest = promos.get(&format!("{mc}-latest")).and_then(Value::as_str).map(String::from);
            if let Some(l) = &latest {
                out.push(LoaderVer { version: l.clone(), stable: rec.as_deref() == Some(l), recommended: rec.as_deref() == Some(l) });
            }
            if let Some(r) = rec {
                if latest.as_deref() != Some(&r) {
                    out.push(LoaderVer { version: r, stable: true, recommended: true });
                }
            }
        }
        "neoforge" => {
            let legacy_prefix = format!("{mc}-");
            let mut list: Vec<String> = vec![];
            if let Some(prefix) = neo_prefix(mc) {
                if let Ok(r) = ctx.http.get_json(ctx, &ctx.ep.neoforge_versions, &[]).await {
                    list.extend(r["versions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|v| v.starts_with(&prefix)).map(String::from));
                }
            }
            if list.is_empty() {
                // 1.20.1 miało osobny artefakt „forge” pod namespace NeoForged
                if let Ok(r) = ctx.http.get_json(ctx, &ctx.ep.neoforge_legacy_versions, &[]).await {
                    list.extend(r["versions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter_map(|v| v.strip_prefix(&legacy_prefix)).map(String::from));
                }
            }
            list.sort_by_key(|v| std::cmp::Reverse((!v.contains('-'), num_key(v))));
            out = list.into_iter().map(|v| LoaderVer { stable: !v.contains('-'), version: v, recommended: false }).collect();
            if let Some(first) = out.iter_mut().find(|l| l.stable) {
                first.recommended = true;
            }
        }
        other => return Err(Error::msg(format!("Nieznany loader: {other}"))),
    }
    Ok(out)
}

pub async fn default_loader_version(ctx: &Ctx, ty: &str, mc: &str) -> Result<String> {
    let list = loader_versions(ctx, ty, mc).await?;
    list.iter().find(|l| l.recommended).or_else(|| list.first()).map(|l| l.version.clone()).ok_or_else(|| Error::msg(format!("Brak wersji loadera {ty} dla Minecrafta {mc}.")))
}
