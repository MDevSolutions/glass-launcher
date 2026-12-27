//! Shared content-source model (CurseForge and Modrinth): project cards, versions, search, links.
use serde::Serialize;
use serde_json::Value;

use crate::ctx::Ctx;
use crate::curseforge::{self, CurseForge};
use crate::error::{Error, Result};
use crate::{linfo, modrinth};

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub source: String,
    pub id: String,
    pub slug: String,
    pub name: String,
    pub summary: String,
    pub logo: String,
    pub author: String,
    pub downloads: u64,
    pub url: String,
    pub kind: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Ver {
    pub source: String,
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub file_name: String,
    pub date: String,
    pub release: String,
    pub mc_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub size: u64,
    pub url: Option<String>,
    pub sha1: Option<String>,
    /// Required dependencies (project ids in the same source).
    pub deps: Vec<String>,
    /// Changelog (Modrinth), trimmed to ~700 characters.
    pub changelog: String,
}

pub fn kind_folder(kind: &str) -> &'static str {
    match kind {
        "shader" => "shaderpacks",
        "resourcepack" => "resourcepacks",
        "datapack" => "datapacks",
        _ => "mods",
    }
}

pub fn valid_kind(k: &str) -> &'static str {
    match k {
        "modpack" => "modpack",
        "shader" => "shader",
        "resourcepack" => "resourcepack",
        "datapack" => "datapack",
        _ => "mod",
    }
}

fn cf_card(p: &curseforge::Project, kind: &str) -> Card {
    Card { source: "curseforge".into(), id: p.id.to_string(), slug: p.slug.clone(), name: p.name.clone(), summary: p.summary.clone(), logo: p.logo.clone(), author: p.author.clone(), downloads: p.downloads, url: p.url.clone(), kind: kind.into() }
}

pub fn cf_ver(f: &curseforge::FileInfo) -> Ver {
    Ver {
        source: "curseforge".into(),
        id: f.id.to_string(),
        project_id: f.mod_id.to_string(),
        name: f.name.clone(),
        version_number: String::new(),
        file_name: f.file_name.clone(),
        date: f.date.clone(),
        release: f.release.clone(),
        mc_versions: f.mc_versions.clone(),
        loaders: f.loaders.iter().map(|l| l.to_lowercase()).collect(),
        size: f.size,
        url: f.download_url.clone(),
        sha1: f.sha1.clone(),
        deps: f.deps.iter().map(|d| d.to_string()).collect(),
        changelog: String::new(),
    }
}

pub struct Search<'a> {
    pub source: &'a str,
    pub kind: &'a str,
    pub query: &'a str,
    pub offset: u32,
    pub limit: u32,
    pub mc: Option<&'a str>,
    pub loader: Option<&'a str>,
    pub sort: &'a str,
    /// GitHub repositories to look in (source "github").
    pub repos: &'a [String],
}

pub async fn search(ctx: &Ctx, cf_key: &str, q: &Search<'_>) -> Result<(Vec<Card>, u64)> {
    if q.source == "modrinth" {
        return modrinth::search(ctx, q.kind, q.query, q.offset, q.limit, q.mc, q.loader, q.sort).await;
    }
    if q.source == "github" {
        return crate::repo::search(ctx, q.repos, q).await;
    }
    let cf = CurseForge::new(cf_key);
    let (list, total) = cf.browse(ctx, q.kind, q.query, q.offset, q.limit, q.mc, q.loader, q.sort).await?;
    Ok((list.iter().map(|p| cf_card(p, q.kind)).collect(), total))
}

/// Result of recognising a pasted link.
pub struct Link {
    pub source: &'static str,
    pub kind: String,
    pub slug: String,
    pub id: Option<String>,
    pub version: Option<String>,
}

pub fn parse_link(input: &str) -> Option<Link> {
    let s = input.trim();
    let re_cf = regex::Regex::new(r"(?i)curseforge\.com/minecraft/(modpacks|mc-mods|texture-packs|customization|shaders|data-packs)/([^/?#\s]+)(?:/(?:files|download)/(\d+))?").unwrap();
    if let Some(m) = re_cf.captures(s) {
        let kind = match m[1].to_lowercase().as_str() {
            "modpacks" => "modpack",
            "mc-mods" => "mod",
            "texture-packs" => "resourcepack",
            "shaders" => "shader",
            "data-packs" => "datapack",
            _ => "mod",
        };
        return Some(Link { source: "curseforge", kind: kind.into(), slug: m[2].to_string(), id: None, version: m.get(3).map(|x| x.as_str().to_string()) });
    }
    let re_mr = regex::Regex::new(r"(?i)modrinth\.com/(modpack|mod|shader|resourcepack|datapack|plugin)/([^/?#\s]+)(?:/version/([^/?#\s]+))?").unwrap();
    if let Some(m) = re_mr.captures(s) {
        return Some(Link { source: "modrinth", kind: m[1].to_lowercase(), slug: m[2].to_string(), id: None, version: m.get(3).map(|x| x.as_str().to_string()) });
    }
    None
}

pub fn looks_like_url(s: &str) -> bool {
    let l = s.trim().to_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.contains("curseforge.com") || l.contains("modrinth.com")
}

pub async fn resolve_link(ctx: &Ctx, cf_key: &str, link: &Link) -> Result<Card> {
    match link.source {
        "modrinth" => modrinth::project(ctx, &link.slug).await,
        _ => {
            let cf = CurseForge::new(cf_key);
            let class = curseforge::class_for_kind(&link.kind);
            let p = cf.find_by_slug_class(ctx, &link.slug, class).await?;
            linfo!("CurseForge link → {} (id {})", p.name, p.id);
            Ok(cf_card(&p, &link.kind))
        }
    }
}

/// Project versions matched (optionally) to the instance's game version and loader. Newest first.
pub async fn versions(ctx: &Ctx, cf_key: &str, source: &str, kind: &str, project_id: &str, mc: Option<&str>, loader: Option<&str>) -> Result<Vec<Ver>> {
    let mut v = if source == "github" {
        crate::repo::pack(ctx, project_id).await?.versions
    } else if source == "modrinth" {
        let lf = modrinth::loader_filter(kind, loader);
        modrinth::versions(ctx, project_id, mc, &lf).await?
    } else {
        let id: u64 = project_id.parse().map_err(|_| Error::msg("Invalid CurseForge project identifier."))?;
        let l = if kind == "mod" { loader } else { None };
        let files = CurseForge::new(cf_key).list_files_filtered(ctx, id, mc, l).await?;
        files.iter().filter(|f| !f.server_pack && f.available).map(cf_ver).collect()
    };
    v.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(v)
}

/// The best version in the list (newest, preferably stable).
pub fn pick_best(list: &[Ver]) -> Option<&Ver> {
    list.iter().find(|v| v.release == "Release").or_else(|| list.iter().find(|v| v.release == "Beta")).or_else(|| list.first())
}

pub fn to_json<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}
