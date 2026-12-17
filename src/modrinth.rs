//! Modrinth API (v2) client: search, project versions, `.mrpack` files.
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::providers::{Card, Ver};

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

pub fn project_type_for(kind: &str) -> &'static str {
    match kind {
        "modpack" => "modpack",
        "resourcepack" => "resourcepack",
        "shader" => "shader",
        _ => "mod", // mods and datapacks (the latter is told apart by category)
    }
}

pub fn kind_of(project_type: &str, categories: &[String], loaders: &[String]) -> &'static str {
    match project_type {
        "modpack" => "modpack",
        "resourcepack" => "resourcepack",
        "shader" => "shader",
        _ if categories.iter().chain(loaders.iter()).any(|c| c == "datapack") && !categories.iter().chain(loaders.iter()).any(|c| matches!(c.as_str(), "fabric" | "forge" | "quilt" | "neoforge")) => "datapack",
        _ => "mod",
    }
}

fn arr_str(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn card_from(p: &Value) -> Card {
    let id = p["project_id"].as_str().or(p["id"].as_str()).unwrap_or("").to_string();
    let slug = s(p, "slug");
    let ptype = s(p, "project_type");
    let cats = arr_str(&p["categories"]);
    let kind = kind_of(&ptype, &cats, &[]);
    Card {
        source: "modrinth".into(),
        id,
        url: format!("https://modrinth.com/{}/{}", if ptype.is_empty() { "mod" } else { &ptype }, slug),
        slug,
        name: s(p, "title"),
        summary: s(p, "description"),
        logo: s(p, "icon_url"),
        author: p["author"].as_str().map(String::from).unwrap_or_default(),
        downloads: p["downloads"].as_u64().unwrap_or(0),
        kind: kind.into(),
    }
}

pub fn ver_from(v: &Value) -> Ver {
    let files = v["files"].as_array().cloned().unwrap_or_default();
    let f = files.iter().find(|f| f["primary"].as_bool() == Some(true)).or(files.first());
    let loaders = arr_str(&v["loaders"]);
    Ver {
        source: "modrinth".into(),
        id: s(v, "id"),
        project_id: s(v, "project_id"),
        name: v["name"].as_str().filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| s(v, "version_number")),
        file_name: f.map(|f| s(f, "filename")).unwrap_or_default(),
        date: s(v, "date_published"),
        release: match v["version_type"].as_str() {
            Some("beta") => "Beta",
            Some("alpha") => "Alpha",
            _ => "Release",
        }
        .into(),
        mc_versions: arr_str(&v["game_versions"]),
        loaders,
        size: f.and_then(|f| f["size"].as_u64()).unwrap_or(0),
        url: f.and_then(|f| f["url"].as_str()).map(String::from),
        sha1: f.and_then(|f| f["hashes"]["sha1"].as_str()).map(String::from),
        deps: v["dependencies"]
            .as_array()
            .map(|a| a.iter().filter(|d| d["dependency_type"].as_str() == Some("required")).filter_map(|d| d["project_id"].as_str().map(String::from)).collect())
            .unwrap_or_default(),
        version_number: s(v, "version_number"),
        changelog: s(v, "changelog").trim().chars().take(700).collect(),
    }
}

/// Modrinth loaders compatible with the instance loader (Quilt also runs Fabric mods).
pub fn loader_filter(kind: &str, loader: Option<&str>) -> Vec<String> {
    match (kind, loader) {
        ("mod", Some("quilt")) => vec!["quilt".into(), "fabric".into()],
        ("mod", Some(l)) => vec![l.to_string()],
        ("datapack", _) => vec!["datapack".into()],
        _ => vec![],
    }
}

fn enc(u: &str, params: &[(&str, String)]) -> String {
    url::Url::parse_with_params(u, params).map(|u| u.to_string()).unwrap_or_else(|_| u.to_string())
}

pub async fn search(ctx: &Ctx, kind: &str, query: &str, offset: u32, limit: u32, mc: Option<&str>, loader: Option<&str>, sort: &str) -> Result<(Vec<Card>, u64)> {
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", project_type_for(kind))]];
    if kind == "datapack" {
        facets.push(vec!["categories:datapack".into()]);
    }
    if let Some(v) = mc {
        facets.push(vec![format!("versions:{v}")]);
    }
    if kind == "mod" || kind == "modpack" {
        let lf = loader_filter("mod", loader);
        if !lf.is_empty() {
            facets.push(lf.into_iter().map(|l| format!("categories:{l}")).collect());
        }
    }
    let index = match sort {
        "updated" => "updated",
        "downloads" => "downloads",
        _ if query.trim().is_empty() => "downloads",
        _ => "relevance",
    };
    let url = enc(
        &format!("{}/search", ctx.ep.modrinth_api),
        &[("query", query.trim().to_string()), ("facets", serde_json::to_string(&facets)?), ("limit", limit.to_string()), ("offset", offset.to_string()), ("index", index.to_string())],
    );
    let r = ctx.http.get_json(ctx, &url, &[]).await?;
    let mut cards: Vec<Card> = r["hits"].as_array().map(|a| a.iter().map(card_from).collect()).unwrap_or_default();
    for c in &mut cards {
        c.kind = kind.to_string();
    }
    Ok((cards, r["total_hits"].as_u64().unwrap_or(0)))
}

pub async fn project(ctx: &Ctx, id_or_slug: &str) -> Result<Card> {
    let url = format!("{}/project/{}", ctx.ep.modrinth_api, id_or_slug);
    let r = ctx.http.get_json(ctx, &url, &[]).await.map_err(|e| match &e {
        Error::Msg(m) if m.contains("404") => Error::msg(format!("Project “{id_or_slug}” was not found on Modrinth.")),
        _ => e,
    })?;
    let mut c = card_from(&r);
    c.id = s(&r, "id");
    c.author = String::new();
    c.logo = s(&r, "icon_url");
    c.name = s(&r, "title");
    c.summary = s(&r, "description");
    let ptype = s(&r, "project_type");
    c.url = format!("https://modrinth.com/{ptype}/{}", c.slug);
    c.kind = kind_of(&ptype, &arr_str(&r["categories"]), &arr_str(&r["loaders"])).into();
    Ok(c)
}

pub async fn projects(ctx: &Ctx, ids: &[String]) -> Result<Vec<Card>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let url = enc(&format!("{}/projects", ctx.ep.modrinth_api), &[("ids", serde_json::to_string(ids)?)]);
    let r = ctx.http.get_json(ctx, &url, &[]).await?;
    Ok(r.as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    let mut c = card_from(p);
                    c.name = s(p, "title");
                    c.logo = s(p, "icon_url");
                    c.id = s(p, "id");
                    c
                })
                .collect()
        })
        .unwrap_or_default())
}

pub async fn versions(ctx: &Ctx, project_id: &str, mc: Option<&str>, loaders: &[String]) -> Result<Vec<Ver>> {
    let mut params: Vec<(&str, String)> = vec![];
    if let Some(v) = mc {
        params.push(("game_versions", json!([v]).to_string()));
    }
    if !loaders.is_empty() {
        params.push(("loaders", serde_json::to_string(loaders)?));
    }
    let url = enc(&format!("{}/project/{}/version", ctx.ep.modrinth_api, project_id), &params);
    let r = ctx.http.get_json(ctx, &url, &[]).await?;
    let mut v: Vec<Ver> = r.as_array().map(|a| a.iter().map(ver_from).collect()).unwrap_or_default();
    v.retain(|x| !x.file_name.is_empty());
    Ok(v)
}

pub async fn version(ctx: &Ctx, version_id: &str) -> Result<Ver> {
    let r = ctx.http.get_json(ctx, &format!("{}/version/{}", ctx.ep.modrinth_api, version_id), &[]).await?;
    Ok(ver_from(&r))
}

/// A single file from `modrinth.index.json`.
#[derive(Debug, Clone)]
pub struct MrFile {
    pub path: String,
    pub sha1: Option<String>,
    pub size: u64,
    pub urls: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct MrPlan {
    pub name: String,
    pub mc: String,
    pub loader: Option<(String, String)>,
    pub files: Vec<MrFile>,
}

pub fn parse_index(v: &Value) -> Result<MrPlan> {
    let deps = &v["dependencies"];
    let mc = deps["minecraft"].as_str().ok_or_else(|| Error::msg("The Modrinth pack does not specify a Minecraft version."))?.to_string();
    let mut loader = None;
    for (key, ty) in [("fabric-loader", "fabric"), ("quilt-loader", "quilt"), ("neoforge", "neoforge"), ("forge", "forge")] {
        if let Some(ver) = deps[key].as_str() {
            loader = Some((ty.to_string(), ver.to_string()));
            break;
        }
    }
    let files = v["files"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|f| f["env"]["client"].as_str() != Some("unsupported"))
                .filter_map(|f| {
                    let path = f["path"].as_str()?.to_string();
                    Some(MrFile { path, sha1: f["hashes"]["sha1"].as_str().map(String::from), size: f["fileSize"].as_u64().unwrap_or(0), urls: arr_str(&f["downloads"]) })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(MrPlan { name: s(v, "name"), mc, loader, files })
}
