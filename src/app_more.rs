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
