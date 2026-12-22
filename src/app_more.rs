//! More IPC channels: trash, worlds, files brought by the player, shortcuts.
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::app::{s_of, App};
use crate::error::{Error, Result};
use crate::{installer, link, localfiles, trash, worlds};

impl App {
    /// Runs blocking work with a quick context (no progress window).
    async fn blocking<T: Send + 'static>(&self, f: impl FnOnce(&crate::ctx::Ctx) -> T + Send + 'static) -> Result<T> {
        let ctx = self.quick_ctx();
        Ok(tokio::task::spawn_blocking(move || f(&ctx)).await?)
    }

    pub(crate) async fn dispatch_more(self: &Arc<Self>, ch: &str, arg: &Value) -> Result<Value> {
        let id = s_of(arg, "id");
        match ch {
            // ── trash
            "trash:list" => Ok(json!(self.blocking(|c| trash::list(&c.paths)).await?)),
            "trash:restore" => {
                let id = trash::restore(&self.paths, &self.store, &s_of(arg, "key"))?;
                self.emit("instances", self.instances_json());
                Ok(json!({"id": id}))
            }
            "trash:remove" => {
                let key = s_of(arg, "key");
                self.blocking(move |c| trash::remove(&c.paths, &key)).await??;
                Ok(json!(true))
            }

            // ── files brought by the player
            "mods:addFiles" => {
                let inst = self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let paths: Vec<PathBuf> = arg["paths"].as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(PathBuf::from)).take(500).collect()).unwrap_or_default();
                let has_loader = inst.loader.is_some();
                let r = self.run_task(format!("Adding files: {}", inst.name), |ctx| async move { localfiles::add_files(&ctx, &id, has_loader, &paths).await }).await?;
                self.emit("instances", self.instances_json());
                Ok(json!(r))
            }
            "missing:list" => {
                self.store.get_instance(&id)?;
                Ok(json!(self.blocking(move |c| localfiles::missing(c, &id)).await?))
            }
            "missing:collect" => {
                self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let list: Vec<localfiles::Missing> = serde_json::from_value(arg["files"].clone()).unwrap_or_default();
                let (list, placed) = localfiles::collect_and_adopt(&self.quick_ctx(), &id, list).await?;
                if placed > 0 {
                    self.emit("instances", self.instances_json());
                }
                Ok(json!({"files": list, "placed": placed}))
            }

            // ── shortcuts
            "shortcut:create" => {
                let inst = self.store.get_instance(&id)?;
                let (join, world) = (s_of(arg, "join"), s_of(arg, "world"));
                let name = match s_of(arg, "name") {
                    n if !n.is_empty() => format!("{} – {n}", inst.name),
                    _ => inst.name.clone(),
                };
                let dir = std::env::var_os("GLASS_DESKTOP").map(PathBuf::from).or_else(installer::desktop_dir).ok_or_else(|| Error::msg("Desktop folder not found."))?;
                let exe = crate::selfupdate::installed_exe().map_err(|_| Error::msg("Could not create the shortcut: the program file was not found."))?;
                let args = link::play_args(&id, &join, &world);
                let f = tokio::task::spawn_blocking(move || installer::create_play_shortcut(&dir, &exe, &name, &args)).await??;
                Ok(json!({"path": f, "name": f.file_stem().map(|s| s.to_string_lossy().to_string())}))
            }

            // ── worlds
            "worlds:list" => {
                self.store.get_instance(&id)?;
                self.blocking(move |c| {
                    let keys = crate::sync::synced_keys(c, &id);
                    let mut list = json!(worlds::list(c, &id));
                    for w in list.as_array_mut().into_iter().flatten() {
                        if let Some(k) = w["folder"].as_str().and_then(|f| keys.get(f)) {
                            w["cloudKey"] = json!(k);
                        }
                    }
                    json!({"worlds": list, "deleted": worlds::deleted(c, &id)})
                })
                .await
            }
            "worlds:copies" => {
                self.store.get_instance(&id)?;
                let w = s_of(arg, "world");
                Ok(json!(self.blocking(move |c| worlds::copies(c, &id, &w)).await?))
            }
            "worlds:deleteCopy" => {
                self.store.get_instance(&id)?;
                worlds::delete_copy(&self.quick_ctx(), &id, &s_of(arg, "world"), &s_of(arg, "copy"))?;
                Ok(json!(true))
            }
            "worlds:backup" | "worlds:restore" | "worlds:delete" | "worlds:transfer" => {
                self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let (w, copy, to, mv) = (s_of(arg, "world"), s_of(arg, "copy"), s_of(arg, "to"), arg["move"].as_bool().unwrap_or(false));
                if ch == "worlds:transfer" {
                    self.store.get_instance(&to)?;
                    self.guard_inst(&to)?;
                }
                let ch = ch.to_string();
                self.run_task(format!("World: {w}"), |ctx| async move {
                    tokio::task::spawn_blocking(move || match ch.as_str() {
                        "worlds:backup" => worlds::backup(&ctx, &id, &w, "Manual copy", true).map(|c| json!(c)),
                        "worlds:restore" => worlds::restore(&ctx, &id, &w, &copy).map(|_| json!(true)),
                        "worlds:delete" => worlds::delete(&ctx, &id, &w).map(|_| json!(true)),
                        _ => worlds::transfer(&ctx, &id, &w, &to, mv).map(|n| json!({"folder": n})),
                    })
                    .await?
                })
                .await
            }
            "worlds:open" => {
                self.store.get_instance(&id)?;
                let d = worlds::world_dir(&self.quick_ctx(), &id, &s_of(arg, "world"))?;
                open::that(&d).map_err(|e| Error::msg(format!("Cannot open the folder: {e}")))?;
                Ok(json!(true))
            }
            "worlds:datapack" => {
                self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let dir = worlds::world_dir(&self.quick_ctx(), &id, &s_of(arg, "world"))?.join("datapacks");
                let path = match arg["path"].as_str() {
                    Some(p) => p.to_string(),
                    None => match crate::dialog::pick_async("file", "Choose a data pack (.zip)".into()).await {
                        Some(p) => p,
                        None => return Err(Error::Cancelled),
                    },
                };
                let path = PathBuf::from(path);
                if !worlds::is_datapack(&path) {
                    return Err(Error::msg("This file is not a data pack (it has no pack.mcmeta with a data folder)."));
                }
                std::fs::create_dir_all(&dir)?;
                let name = path.file_name().unwrap_or_default().to_owned();
                std::fs::copy(&path, dir.join(&name))?;
                Ok(json!(name.to_string_lossy()))
            }
            "sync:history" => Ok(json!(crate::sync::history(&self.quick_ctx(), &self.store, &s_of(arg, "key")).await?)),

            // ── version change
            "version:plan" | "version:apply" => {
                let inst = self.store.get_instance(&id)?;
                self.guard_inst(&id)?;
                let mc = s_of(arg, "mc");
                let loader = arg["loader"].as_object().and_then(|l| Some((l.get("type")?.as_str()?.to_string(), l.get("version").and_then(Value::as_str).unwrap_or("").to_string())));
                let (app, off) = (self.clone(), arg["disable"].as_bool().unwrap_or(true));
                if ch == "version:plan" {
                    let r = self.run_task(format!("Checking mods: {}", inst.name), |ctx| async move { crate::retarget::plan(&ctx, &app.store, &id, &mc, &loader).await }).await?;
                    return Ok(json!(r));
                }
                let r = self.run_task(format!("Changing version: {}", inst.name), |ctx| async move { crate::retarget::apply(&ctx, &app.store, &id, &mc, loader, off).await }).await?;
                self.emit("instances", self.instances_json());
                Ok(json!(r))
            }
            "worlds:folder" => {
                self.store.get_instance(&id)?;
                let d = worlds::copies_root(&self.quick_ctx(), &id);
                std::fs::create_dir_all(&d)?;
                open::that(&d).map_err(|e| Error::msg(format!("Cannot open the folder: {e}")))?;
                Ok(json!(true))
            }
            "worlds:count" => {
                self.store.get_instance(&id)?;
                Ok(json!(self.blocking(move |c| worlds::names(c, &id).len()).await?))
            }

            other => Err(Error::msg(format!("Unknown channel: {other}"))),
        }
    }
}
