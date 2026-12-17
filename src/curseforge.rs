//! Klient API CurseForge: wyszukiwanie paczek, lista plików, hurtowe pobieranie informacji.
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

const GAME_MINECRAFT: u32 = 432;
const CLASS_MODPACKS: u32 = 4471;

#[derive(Debug, PartialEq, Clone)]
pub enum Input {
    Id { id: u64, file_id: Option<u64> },
    Slug { slug: String, file_id: Option<u64> },
    Invalid,
    Search,
}

pub fn parse_input(input: &str) -> Input {
    let s = input.trim();
    if s.is_empty() {
        return Input::Search;
    }
    let re_addon = Regex::new(r"(?i)addonId=(\d+)(?:.*?fileId=(\d+))?").unwrap();
    if let Some(m) = re_addon.captures(s) {
        return Input::Id { id: m[1].parse().unwrap_or(0), file_id: m.get(2).and_then(|x| x.as_str().parse().ok()) };
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return Input::Id { id: s.parse().unwrap_or(0), file_id: None };
    }
    let re_slug = Regex::new(r"(?i)curseforge\.com/minecraft/modpacks/([^/?#\s]+)(?:/(?:files|download)/(\d+))?").unwrap();
    if let Some(m) = re_slug.captures(s) {
        return Input::Slug { slug: m[1].to_string(), file_id: m.get(2).and_then(|x| x.as_str().parse().ok()) };
    }
    if s.to_lowercase().contains("curseforge.com") || s.to_lowercase().starts_with("http://") || s.to_lowercase().starts_with("https://") {
        return Input::Invalid;
    }
    Input::Search
}

pub fn cdn_urls(ctx: &Ctx, file_id: u64, file_name: &str) -> Vec<String> {
    let enc = percent_encoding::utf8_percent_encode(file_name, percent_encoding::NON_ALPHANUMERIC).to_string().replace("%2E", ".").replace("%2D", "-").replace("%5F", "_");
    let p = format!("{}/{}/{}", file_id / 1000, file_id % 1000, enc);
    ctx.ep.cf_cdn.iter().map(|b| format!("{}/{}", b.trim_end_matches('/'), p)).collect()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub summary: String,
    pub logo: String,
    pub author: String,
    pub downloads: u64,
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub id: u64,
    pub mod_id: u64,
    pub name: String,
    pub file_name: String,
    pub date: String,
    pub release: String,
    pub size: u64,
    pub mc_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub download_url: Option<String>,
    pub server_pack: bool,
    pub available: bool,
    pub sha1: Option<String>,
    /// Wymagane zależności (id projektów).
    pub deps: Vec<u64>,
}

fn st(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

pub fn normalize_project(p: &Value) -> Project {
    Project {
        id: p["id"].as_u64().unwrap_or(0),
        name: st(p, "name"),
        slug: st(p, "slug"),
        summary: st(p, "summary"),
        logo: p["logo"]["thumbnailUrl"].as_str().or(p["logo"]["url"].as_str()).unwrap_or("").to_string(),
        author: p["authors"][0]["name"].as_str().unwrap_or("").to_string(),
        downloads: p["downloadCount"].as_f64().unwrap_or(0.0) as u64,
        url: p["links"]["websiteUrl"].as_str().unwrap_or("").to_string(),
    }
}

pub fn normalize_file(f: &Value) -> FileInfo {
    let gv: Vec<String> = f["gameVersions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let re_mc = Regex::new(r"^\d+\.\d+(\.\d+)?$").unwrap();
    let loaders = gv.iter().filter(|v| matches!(v.to_lowercase().as_str(), "forge" | "fabric" | "neoforge" | "quilt")).cloned().collect();
    let release = match f["releaseType"].as_u64() {
        Some(2) => "Beta",
        Some(3) => "Alpha",
        _ => "Release",
    };
    let sha1 = f["hashes"].as_array().and_then(|h| h.iter().find(|x| x["algo"].as_u64() == Some(1))).and_then(|x| x["value"].as_str()).map(String::from);
    let name = f["displayName"].as_str().filter(|s| !s.is_empty()).or(f["fileName"].as_str()).unwrap_or("").to_string();
    FileInfo {
        id: f["id"].as_u64().unwrap_or(0),
        mod_id: f["modId"].as_u64().unwrap_or(0),
        name,
        file_name: st(f, "fileName"),
        date: st(f, "fileDate"),
        release: release.into(),
        size: f["fileLength"].as_u64().unwrap_or(0),
        mc_versions: gv.iter().filter(|v| re_mc.is_match(v)).cloned().collect(),
        loaders,
        download_url: f["downloadUrl"].as_str().map(String::from),
        server_pack: f["isServerPack"].as_bool().unwrap_or(false),
        available: f["isAvailable"].as_bool().unwrap_or(true),
        sha1,
        deps: f["dependencies"].as_array().map(|a| a.iter().filter(|d| d["relationType"].as_u64() == Some(3)).filter_map(|d| d["modId"].as_u64()).collect()).unwrap_or_default(),
    }
}

pub fn loader_type(l: &str) -> Option<u32> {
    match l {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

pub fn class_for_kind(kind: &str) -> u32 {
    match kind {
        "mod" => 6,
        "resourcepack" => 12,
        "shader" => 6552,
        "datapack" => 6945,
        _ => CLASS_MODPACKS,
    }
}

pub struct CurseForge {
    key: String,
}

impl CurseForge {
    pub fn new(key: &str) -> Self {
        CurseForge { key: key.trim().to_string() }
    }

    async fn req(&self, ctx: &Ctx, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        if self.key.is_empty() {
            return Err(Error::msg("Brak klucza API CurseForge. Dodaj go w Ustawieniach."));
        }
        let url = format!("{}{}", ctx.ep.curseforge_api, path);
        let hdr = [("x-api-key", self.key.as_str())];
        let r = match body {
            Some(b) => ctx.http.request_json(ctx, method, &url, &hdr, crate::net::Body::Json(&b)).await,
            None => ctx.http.request_json(ctx, method, &url, &hdr, crate::net::Body::None).await,
        };
        match r {
            Err(Error::Http { status: 401 | 403, .. }) => Err(Error::msg("Klucz API CurseForge jest nieprawidłowy lub nieaktywny.")),
            Err(Error::Http { status: 404, .. }) => Err(Error::msg("Nie znaleziono tej pozycji w CurseForge.")),
            other => other,
        }
    }

    pub async fn get_project(&self, ctx: &Ctx, id: u64) -> Result<Project> {
        let r = self.req(ctx, reqwest::Method::GET, &format!("/mods/{id}"), None).await?;
        Ok(normalize_project(&r["data"]))
    }

    pub async fn find_by_slug(&self, ctx: &Ctx, slug: &str) -> Result<Project> {
        self.find_by_slug_class(ctx, slug, CLASS_MODPACKS).await
    }

    pub async fn find_by_slug_class(&self, ctx: &Ctx, slug: &str, class_id: u32) -> Result<Project> {
        let enc = percent_encoding::utf8_percent_encode(slug, percent_encoding::NON_ALPHANUMERIC);
        let r = self.req(ctx, reqwest::Method::GET, &format!("/mods/search?gameId={GAME_MINECRAFT}&classId={class_id}&slug={enc}&pageSize=5"), None).await?;
        let arr = r["data"].as_array().cloned().unwrap_or_default();
        let hit = arr.iter().find(|p| p["slug"].as_str() == Some(slug)).or(arr.first()).ok_or_else(|| Error::msg(format!("Nie znaleziono paczki „{slug}” w CurseForge.")))?;
        Ok(normalize_project(hit))
    }

    pub async fn search(&self, ctx: &Ctx, query: &str) -> Result<Vec<Project>> {
        let enc = percent_encoding::utf8_percent_encode(query, percent_encoding::NON_ALPHANUMERIC);
        let r = self.req(ctx, reqwest::Method::GET, &format!("/mods/search?gameId={GAME_MINECRAFT}&classId={CLASS_MODPACKS}&searchFilter={enc}&sortField=2&sortOrder=desc&pageSize=12"), None).await?;
        Ok(r["data"].as_array().map(|a| a.iter().map(normalize_project).collect()).unwrap_or_default())
    }

    /// Przeglądanie/szukanie dowolnego typu zawartości. Zwraca (projekty z surowym JSON-em, łączna liczba).
    pub async fn browse(&self, ctx: &Ctx, kind: &str, query: &str, offset: u32, limit: u32, mc: Option<&str>, loader: Option<&str>, sort: &str) -> Result<(Vec<Project>, u64)> {
        let enc = percent_encoding::utf8_percent_encode(query.trim(), percent_encoding::NON_ALPHANUMERIC);
        let sort_field = match sort {
            "downloads" => 6,
            "updated" => 3,
            _ => 2,
        };
        let mut url = format!("/mods/search?gameId={GAME_MINECRAFT}&classId={}&sortField={sort_field}&sortOrder=desc&pageSize={limit}&index={offset}", class_for_kind(kind));
        if !query.trim().is_empty() {
            url.push_str(&format!("&searchFilter={enc}"));
        }
        if let Some(v) = mc {
            url.push_str(&format!("&gameVersion={v}"));
        }
        if kind == "mod" || kind == "modpack" {
            if let Some(t) = loader.and_then(loader_type) {
                url.push_str(&format!("&modLoaderType={t}"));
            }
        }
        let r = self.req(ctx, reqwest::Method::GET, &url, None).await?;
        let list = r["data"].as_array().map(|a| a.iter().map(normalize_project).collect()).unwrap_or_default();
        Ok((list, r["pagination"]["totalCount"].as_u64().unwrap_or(0)))
    }

    pub async fn get_file(&self, ctx: &Ctx, mod_id: u64, file_id: u64) -> Result<FileInfo> {
        let r = self.req(ctx, reqwest::Method::GET, &format!("/mods/{mod_id}/files/{file_id}"), None).await?;
        Ok(normalize_file(&r["data"]))
    }

    pub async fn list_files(&self, ctx: &Ctx, mod_id: u64) -> Result<Vec<FileInfo>> {
        self.list_files_filtered(ctx, mod_id, None, None).await
    }

    /// Pliki projektu, opcjonalnie tylko dla danej wersji gry i loadera (forge/fabric/quilt/neoforge).
    pub async fn list_files_filtered(&self, ctx: &Ctx, mod_id: u64, mc: Option<&str>, loader: Option<&str>) -> Result<Vec<FileInfo>> {
        let mut out = Vec::new();
        let mut index = 0;
        let mut filt = String::new();
        if let Some(v) = mc {
            filt.push_str(&format!("&gameVersion={v}"));
        }
        if let Some(t) = loader.and_then(loader_type) {
            filt.push_str(&format!("&modLoaderType={t}"));
        }
        while index < 400 {
            let r = self.req(ctx, reqwest::Method::GET, &format!("/mods/{mod_id}/files?pageSize=50&index={index}{filt}"), None).await?;
            let data = r["data"].as_array().cloned().unwrap_or_default();
            let total = r["pagination"]["totalCount"].as_u64().unwrap_or(0) as usize;
            out.extend(data.iter().map(normalize_file));
            if data.is_empty() || index + 50 >= total {
                break;
            }
            index += 50;
        }
        out.retain(|f| f.available && !f.server_pack);
        out.sort_by(|a, b| b.date.cmp(&a.date));
        Ok(out)
    }

    pub async fn files_batch(&self, ctx: &Ctx, ids: &[u64]) -> Result<Vec<FileInfo>> {
        let r = self.req(ctx, reqwest::Method::POST, "/mods/files", Some(json!({ "fileIds": ids }))).await?;
        Ok(r["data"].as_array().map(|a| a.iter().map(normalize_file).collect()).unwrap_or_default())
    }

    /// Surowe dane projektów (potrzebne `classId` i adres strony).
    pub async fn mods_batch(&self, ctx: &Ctx, ids: &[u64]) -> Result<Vec<Value>> {
        let r = self.req(ctx, reqwest::Method::POST, "/mods", Some(json!({ "modIds": ids, "filterPcOnly": false }))).await?;
        Ok(r["data"].as_array().cloned().unwrap_or_default())
    }
}
