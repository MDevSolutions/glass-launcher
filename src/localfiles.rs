//! Files the player brings: mods dropped onto an instance and files that had to be downloaded by hand in the browser.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::mods::FOLDERS;
use crate::modpack::{self, kind_for_folder, safe_rel, LockEntry};
use crate::{linfo, lwarn};

/// Which instance folder a file belongs to (None = not a mod, shader, resource pack or data pack).
pub fn folder_of(p: &Path) -> Option<&'static str> {
    let ext = p.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "jar" => Some("mods"),
        "zip" => {
            let zip = zip::ZipArchive::new(std::fs::File::open(p).ok()?).ok()?;
            let (mut meta, mut assets, mut data) = (false, false, false);
            for n in zip.file_names() {
                let Ok(n) = n.map(|n| n.replace('\\', "/")) else { continue };
                // shader packs keep `shaders/` at the root or inside a single folder
                if n.starts_with("shaders/") || n.split('/').nth(1) == Some("shaders") && !n.starts_with("assets/") && !n.starts_with("data/") {
                    return Some("shaderpacks");
                }
                meta |= n == "pack.mcmeta";
                assets |= n.starts_with("assets/");
                data |= n.starts_with("data/");
            }
            match (meta, assets, data) {
                (true, true, _) => Some("resourcepacks"),
                (true, false, true) => Some("datapacks"),
                (true, ..) => Some("resourcepacks"),
                _ => None,
            }
        }
        _ => None,
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub added: Vec<String>,
    /// Files that were not recognised (or could not be copied).
    pub skipped: Vec<String>,
}

/// Records files in `pack-lock.json` when Modrinth knows them (name, icon, updates). Unknown files stay untracked.
async fn adopt(ctx: &Ctx, id: &str, files: &[(String, String)]) -> Result<()> {
    let game = ctx.paths.game_dir(id);
    let mut fresh = vec![];
    for (folder, name) in files {
        let p = game.join(folder).join(name);
        let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let sha1 = tokio::task::spawn_blocking(move || crate::net::sha1_file(&p)).await?.ok();
        fresh.push(LockEntry { name: name.clone(), file_name: name.clone(), folder: folder.clone(), size, sha1, source: "file".into(), kind: kind_for_folder(folder).into(), user: true, ..Default::default() });
    }
    crate::mods::enrich_modrinth(ctx, &mut fresh).await;
    let mut lock = modpack::load_lock(ctx, id).unwrap_or_default();
    let before = lock.len();
    for mut e in fresh.into_iter().filter(|e| e.mr_project.is_some()) {
        e.source = "modrinth".into();
        if !lock.iter().any(|l| l.folder == e.folder && l.file_name == e.file_name) {
            lock.push(e);
        }
    }
    if lock.len() != before {
        modpack::save_lock(ctx, id, &lock)?;
    }
    Ok(())
}

/// Copies files chosen by the player into an instance.
pub async fn add_files(ctx: &Ctx, id: &str, has_loader: bool, paths: &[PathBuf]) -> Result<Added> {
    let game = ctx.paths.game_dir(id);
    let mut out = Added::default();
    let mut done = vec![];
    for (i, p) in paths.iter().enumerate() {
        ctx.check()?;
        ctx.report(i as f64 / paths.len().max(1) as f64 * 0.7, "Copying files…");
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Some(folder) = folder_of(p).filter(|_| safe_rel(&name)) else {
            out.skipped.push(name);
            continue;
        };
        if folder == "mods" && !has_loader {
            return Err(Error::msg("This instance is vanilla (no loader), so mods will not work. Create an instance with Fabric/Quilt/Forge/NeoForge, or add only shaders and resources here."));
        }
        let dir = game.join(folder);
        std::fs::create_dir_all(&dir)?;
        if p.parent() != Some(dir.as_path()) {
            if let Err(e) = std::fs::copy(p, dir.join(&name)) {
                lwarn!("Could not copy {name}: {e}");
                out.skipped.push(name);
                continue;
            }
        }
        // the same mod switched off earlier would come back as a duplicate
        let _ = std::fs::remove_file(dir.join(format!("{name}.disabled")));
        done.push((folder.to_string(), name.clone()));
        out.added.push(name);
    }
    if !done.is_empty() {
        ctx.report(0.75, "Recognising mods…");
        adopt(ctx, id, &done).await?;
    }
    ctx.report(1.0, "Done!");
    linfo!("Files added to {id}: {} (skipped {}).", out.added.len(), out.skipped.len());
    Ok(out)
}

// ───────────────────────── files to download by hand ─────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Missing {
    pub name: String,
    pub reason: String,
    pub url: Option<String>,
    pub file_name: String,
    pub folder: String,
    pub size: u64,
    pub sha1: Option<String>,
    /// Already in the instance.
    pub done: bool,
}

/// Files recorded for the instance that are not on disk.
pub fn missing(ctx: &Ctx, id: &str) -> Vec<Missing> {
    let game = ctx.paths.game_dir(id);
    modpack::load_lock(ctx, id)
        .unwrap_or_default()
        .iter()
        .filter(|e| !e.disabled && safe_rel(&e.folder) && safe_rel(&e.file_name) && !game.join(&e.folder).join(&e.file_name).exists())
        .map(|e| Missing { name: e.name.clone(), reason: String::new(), url: modpack::file_page(e), file_name: e.file_name.clone(), folder: e.folder.clone(), size: e.size, sha1: e.sha1.clone(), done: false })
        .collect()
}

pub fn downloads_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("GLASS_DOWNLOADS") {
        return Some(PathBuf::from(d));
    }
    crate::installer::downloads_dir()
}

/// "Some Mod+1.2 (1).jar" → "somemod12.jar": browsers change spaces and add numbers to repeated names.
fn norm(n: &str) -> String {
    let n = n.to_lowercase();
    let (stem, ext) = n.rsplit_once('.').unwrap_or((n.as_str(), ""));
    let mut stem = stem.trim();
    if let Some(i) = stem.rfind(" (").filter(|i| stem.ends_with(')') && stem[i + 2..stem.len() - 1].chars().all(|c| c.is_ascii_digit())) {
        stem = &stem[..i];
    }
    format!("{}.{ext}", stem.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
}

fn matches(p: &Path, len: u64, m: &Missing) -> bool {
    let same_name = p.file_name().map(|n| norm(&n.to_string_lossy()) == norm(&m.file_name)).unwrap_or(false);
    if let Some(sha) = m.sha1.as_ref().filter(|s| s.len() == 40) {
        // hashing every download would take ages: the size (or at least the name) has to agree first
        return (if m.size > 0 { len == m.size } else { same_name }) && crate::net::sha1_file(p).map(|h| h.eq_ignore_ascii_case(sha)).unwrap_or(false);
    }
    same_name && (m.size == 0 || len == m.size)
}

/// Looks for the wanted files in the Downloads folder and copies what it finds into the instance (blocking).
/// Returns the list with `done` filled in and the files that were just placed.
pub fn collect(ctx: &Ctx, id: &str, list: &[Missing]) -> Result<(Vec<Missing>, Vec<(String, String)>)> {
    let game = ctx.paths.game_dir(id);
    let mut list = list.to_vec();
    let mut placed = vec![];
    let ok = |m: &Missing| FOLDERS.contains(&m.folder.as_str()) && safe_rel(&m.file_name) && !m.file_name.contains(['/', '\\']);
    for m in list.iter_mut().filter(|m| ok(m)) {
        m.done = game.join(&m.folder).join(&m.file_name).is_file();
    }
    if list.iter().all(|m| m.done || !ok(m)) {
        return Ok((list, placed));
    }
    let files: Vec<(PathBuf, u64)> = downloads_dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .filter(|e| matches!(e.path().extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("jar" | "zip")))
                .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| (e.path(), m.len())))
                .collect()
        })
        .unwrap_or_default();
    for m in list.iter_mut().filter(|m| !m.done && ok(m)) {
        let Some((p, _)) = files.iter().find(|(p, len)| (m.size > 0 || !m.file_name.is_empty()) && matches(p, *len, m)) else { continue };
        let dir = game.join(&m.folder);
        std::fs::create_dir_all(&dir)?;
        let part = dir.join(format!("{}.part", m.file_name));
        std::fs::copy(p, &part)?;
        std::fs::rename(&part, dir.join(&m.file_name))?;
        m.done = true;
        placed.push((m.folder.clone(), m.file_name.clone()));
        linfo!("Found in Downloads and added: {}", m.file_name);
    }
    Ok((list, placed))
}

pub async fn collect_and_adopt(ctx: &Ctx, id: &str, list: Vec<Missing>) -> Result<(Vec<Missing>, usize)> {
    let (c, i) = (ctx.clone(), id.to_string());
    let (list, placed) = tokio::task::spawn_blocking(move || collect(&c, &i, &list)).await??;
    if !placed.is_empty() {
        adopt(ctx, id, &placed).await?;
    }
    Ok((list, placed.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_names_are_recognised() {
        assert_eq!(norm("Some Mod-1.2 (3).jar"), norm("some+mod-1.2.jar"));
        assert_ne!(norm("some-mod-1.2.jar"), norm("some-mod-1.3.jar"));
        assert_eq!(norm("weird (beta).zip"), "weirdbeta.zip");
    }
}
