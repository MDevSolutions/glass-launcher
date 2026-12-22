//! Trash for deleted instances: the whole folder (worlds included) is moved aside and kept for 30 days.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::store::{read_json, write_json_atomic};
use crate::{linfo, lwarn};

pub const KEEP_DAYS: i64 = 30;
const META: &str = "trash.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    /// Folder name inside the trash.
    pub key: String,
    /// Original instance id.
    pub id: String,
    pub name: String,
    pub deleted: i64,
    #[serde(skip_deserializing)]
    pub worlds: usize,
}

fn dir(p: &Paths) -> PathBuf {
    p.data.join("trash")
}

fn count_worlds(game: &Path) -> usize {
    std::fs::read_dir(game.join("saves")).map(|r| r.flatten().filter(|e| e.path().join("level.dat").is_file()).count()).unwrap_or(0)
}

fn valid(key: &str) -> bool {
    !key.is_empty() && !key.starts_with('.') && !key.contains(['/', '\\', ':'])
}

/// Moves an instance to the trash. A plain rename on the same drive, so it is instant whatever the size.
pub fn put(p: &Paths, id: &str, name: &str) -> Result<Item> {
    std::fs::create_dir_all(dir(p))?;
    let now = chrono::Utc::now().timestamp_millis();
    let it = Item { key: format!("{id}-{now}"), id: id.into(), name: name.into(), deleted: now, worlds: 0 };
    let to = dir(p).join(&it.key);
    std::fs::rename(p.instance_dir(id), &to).map_err(|e| Error::msg(format!("Could not move the instance to the trash – a file is probably open in another program. Nothing was deleted. ({e})")))?;
    write_json_atomic(&to.join(META), &it)?;
    linfo!("Instance “{name}” moved to the trash (kept for {KEEP_DAYS} days).");
    Ok(it)
}

pub fn list(p: &Paths) -> Vec<Item> {
    let Ok(rd) = std::fs::read_dir(dir(p)) else { return vec![] };
    let mut v: Vec<Item> = rd
        .flatten()
        .filter_map(|e| {
            let mut it: Item = read_json(&e.path().join(META))?;
            it.key = e.file_name().to_string_lossy().to_string();
            it.worlds = count_worlds(&e.path().join("game"));
            Some(it)
        })
        .collect();
    v.sort_by_key(|i| -i.deleted);
    v
}

/// Brings an instance back under its old id (or a free one next to it). Returns the id.
pub fn restore(p: &Paths, store: &crate::store::Store, key: &str) -> Result<String> {
    let it = list(p).into_iter().find(|i| i.key == key).ok_or_else(|| Error::msg("This instance is no longer in the trash."))?;
    let from = dir(p).join(&it.key);
    let id = if p.instance_dir(&it.id).exists() { store.unique_instance_id(&it.id, 2) } else { it.id.clone() };
    std::fs::rename(&from, p.instance_dir(&id))?;
    let _ = std::fs::remove_file(p.instance_dir(&id).join(META));
    if id != it.id {
        let mut inst: crate::store::Instance = read_json(&p.instance_dir(&id).join("instance.json")).ok_or_else(|| Error::msg("The instance file is damaged."))?;
        inst.id = id.clone();
        store.save_instance(&inst)?;
    }
    linfo!("Instance “{}” restored from the trash.", it.name);
    Ok(id)
}

pub fn remove(p: &Paths, key: &str) -> Result<()> {
    if !valid(key) || !dir(p).join(key).join(META).is_file() {
        return Err(Error::msg("This instance is no longer in the trash."));
    }
    std::fs::remove_dir_all(dir(p).join(key))?;
    Ok(())
}

/// Removes what has been in the trash for longer than 30 days (at start).
pub fn purge(p: &Paths) {
    let limit = chrono::Utc::now().timestamp_millis() - KEEP_DAYS * 86_400_000;
    for it in list(p).into_iter().filter(|i| i.deleted > 0 && i.deleted < limit) {
        match remove(p, &it.key) {
            Ok(()) => linfo!("Trash: “{}” was removed after {KEEP_DAYS} days.", it.name),
            Err(e) => lwarn!("Trash: could not remove “{}”: {}", it.name, e.detail()),
        }
    }
}
