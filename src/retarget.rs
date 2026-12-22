//! Changing the Minecraft or loader version of an existing instance: what happens to every mod, then the change itself.
use std::sync::Mutex;

use serde::Serialize;
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::files::Mode;
use crate::modpack::{self, LockEntry, PackFailure};
use crate::providers::{self, Ver};
use crate::store::{LoaderRef, Store};
use crate::{linfo, lwarn, modrinth};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub folder: String,
    pub file_name: String,
    pub name: String,
    pub icon: Option<String>,
    /// "ok" – this very file supports the new version, "update" – there is another file for it, "none" – nothing for it,
    /// "unknown" – a file of unknown origin (or the source did not answer)
    pub state: &'static str,
    pub to: String,
    #[serde(skip)]
    pub ver: Option<Ver>,
}

type Loader = Option<(String, String)>;

fn is_mr(e: &LockEntry) -> bool {
    e.mr_project.is_some() && e.sha1.is_some()
}

/// Checks every enabled mod and add-on against the new version.
pub async fn plan(ctx: &Ctx, store: &Store, id: &str, mc: &str, loader: &Loader) -> Result<Vec<Item>> {
    store.get_instance(id)?;
    let lock = modpack::load_lock(ctx, id).unwrap_or_default();
    let lname = loader.as_ref().map(|l| l.0.clone());
    let cf_key = store.load_config().curseforge_api_key;
    let mk = |e: &LockEntry, state: &'static str, v: Option<Ver>| Item {
        folder: e.folder.clone(),
        file_name: e.file_name.clone(),
        name: if e.name.is_empty() { e.file_name.clone() } else { e.name.clone() },
        icon: e.icon.clone(),
        state,
        to: v.as_ref().map(|v| if v.name.is_empty() { v.file_name.clone() } else { v.name.clone() }).unwrap_or_default(),
        ver: v,
    };
    let items: Vec<&LockEntry> = lock.iter().filter(|e| !e.disabled && crate::mods::FOLDERS.contains(&e.folder.as_str())).collect();
    let mut out: Vec<Item> = vec![];
    ctx.report(0.05, "Checking which mods support the new version…");
    for is_mod in [true, false] {
        let group: Vec<&&LockEntry> = items.iter().filter(|e| is_mr(e) && (e.folder == "mods") == is_mod).collect();
        if group.is_empty() {
            continue;
        }
        if is_mod && lname.is_none() {
            out.extend(group.iter().map(|e| mk(e, "none", None)));
            continue;
        }
        let hashes: Vec<&String> = group.iter().filter_map(|e| e.sha1.as_ref()).collect();
        let mut body = json!({"hashes": hashes, "algorithm": "sha1", "game_versions": [mc]});
        if is_mod {
            body["loaders"] = json!(modrinth::loader_filter("mod", lname.as_deref()));
        }
        // no answer = no plan: everything would look incompatible
        let r: Value = ctx.http.post_json(ctx, &format!("{}/version_files/update", ctx.ep.modrinth_api), &[], &body).await?;
        for e in group {
            let v = e.sha1.as_ref().map(|h| &r[h]).filter(|v| v.is_object()).map(modrinth::ver_from).filter(|v| !v.file_name.is_empty());
            out.push(match v {
                Some(v) if v.sha1 == e.sha1 || e.mr_version.as_deref() == Some(v.id.as_str()) => mk(e, "ok", None),
                Some(v) => mk(e, "update", Some(v)),
                None => mk(e, "none", None),
            });
        }
    }
    let cf: Vec<LockEntry> = items.iter().filter(|e| !is_mr(e) && e.project_id > 0 && e.file_id > 0).map(|e| (*e).clone()).collect();
    if !cf.is_empty() {
        let res: Mutex<Vec<Item>> = Mutex::new(vec![]);
        let done = std::sync::atomic::AtomicUsize::new(0);
        let total = cf.len();
        crate::net::pool(ctx, cf, 6, |e| {
            let (res, done, lname, cf_key, mk) = (&res, &done, &lname, &cf_key, &mk);
            async move {
                let kind = modpack::kind_for_folder(&e.folder);
                let it = if kind == "mod" && lname.is_none() {
                    mk(&e, "none", None)
                } else if cf_key.is_empty() {
                    mk(&e, "unknown", None)
                } else {
                    match providers::versions(ctx, cf_key, "curseforge", kind, &e.project_id.to_string(), Some(mc), lname.as_deref()).await {
                        Ok(l) if l.iter().any(|v| v.id == e.file_id.to_string()) => mk(&e, "ok", None),
                        Ok(l) => match providers::pick_best(&l) {
                            Some(b) => mk(&e, "update", Some(b.clone())),
                            None => mk(&e, "none", None),
                        },
                        Err(er) if er.is_cancelled() => return Err(er),
                        Err(er) => {
                            lwarn!("Version change: could not check “{}”: {}", e.name, er.detail());
                            mk(&e, "unknown", None)
                        }
                    }
                };
                res.lock().unwrap().push(it);
                let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                ctx.report(0.2 + 0.75 * n as f64 / total as f64, "Checking which mods support the new version…");
                Ok(())
            }
        })
        .await?;
        out.extend(res.into_inner().unwrap());
    }
    out.extend(items.iter().filter(|e| !is_mr(e) && !(e.project_id > 0 && e.file_id > 0)).map(|e| mk(e, "unknown", None)));
    let known: std::collections::HashSet<(String, String)> = lock.iter().map(|e| (e.folder.clone(), e.disk_name())).collect();
    for r in crate::mods::list(ctx, id).into_iter().filter(|r| r.enabled && !r.missing && !known.contains(&(r.folder.clone(), r.file_name.clone()))) {
        out.push(Item { folder: r.folder, file_name: r.file_name, name: r.name, icon: None, state: "unknown", to: String::new(), ver: None });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    ctx.report(1.0, "Done");
    Ok(out)
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub updated: usize,
    pub disabled: Vec<String>,
    pub worlds: usize,
    pub failures: Vec<PackFailure>,
}

/// Changes the version. Order matters: copies first, then the new runtime (the longest and most likely to fail), and only
/// then the instance itself.
pub async fn apply(ctx: &Ctx, store: &Store, id: &str, mc: &str, loader: Loader, disable_incompatible: bool) -> Result<Done> {
    let mut inst = store.get_instance(id)?;
    if mc.trim().is_empty() {
        return Err(Error::msg("Choose a Minecraft version."));
    }
    let list = plan(&ctx.sub(0.0, 0.15), store, id, mc, &loader).await?;
    let label = format!("{mc}{}", loader.as_ref().map(|l| format!(" ({} {})", l.0, l.1)).unwrap_or_default());
    let mut out = Done::default();
    ctx.report(0.15, "Saving a snapshot before updating…");
    {
        let (c, i, why) = (ctx.sub(0.15, 0.3), id.to_string(), format!("Before changing the version to {label}"));
        out.worlds = tokio::task::spawn_blocking(move || -> Result<usize> {
            crate::snapshot::create_blocking(&c.sub(0.0, 0.4), &i, &why, false)?;
            crate::worlds::backup_all(&c.sub(0.4, 1.0), &i, &why)
        })
        .await??;
    }
    let v = modpack::verifier(ctx);
    let rt = modpack::prepare_runtime(&ctx.sub(0.3, 0.75), &v, mc, &loader).await?;

    // new files are downloaded next to the old ones, which are removed afterwards
    let game = ctx.paths.game_dir(id);
    let mut lock = modpack::load_lock(ctx, id).unwrap_or_default();
    let mut news: Vec<(usize, LockEntry)> = vec![];
    for it in list.iter().filter(|i| i.state == "update") {
        let (Some(ver), Some(i)) = (it.ver.as_ref(), lock.iter().position(|e| e.folder == it.folder && e.file_name == it.file_name)) else { continue };
        let mut n = lock[i].clone();
        n.file_name = ver.file_name.clone();
        n.size = ver.size;
        n.sha1 = ver.sha1.clone();
        n.url = ver.url.clone();
        n.urls = vec![];
        n.version = it.to.clone();
        if ver.source == "modrinth" {
            n.mr_version = Some(ver.id.clone());
            n.source = "modrinth".into();
        } else {
            n.file_id = ver.id.parse().unwrap_or(0);
        }
        news.push((i, n));
    }
    let entries: Vec<LockEntry> = news.iter().map(|n| n.1.clone()).collect();
    let (_, failures) = modpack::sync_pack(&ctx.sub(0.75, 0.97), &v, &entries, &game, Mode::Fast).await?;
    v.save();
    for (i, n) in news {
        let old = lock[i].clone();
        if old.file_name != n.file_name {
            let _ = std::fs::remove_file(game.join(&old.folder).join(old.disk_name()));
        }
        // the old file cannot work in the new version, so it goes even when the new one failed to download: that one stays
        // on the list and the window with files to download by hand shows it (the old one is in the snapshot)
        out.updated += 1;
        lock[i] = n;
    }
    out.updated -= failures.len().min(out.updated);
    out.failures = failures;
    modpack::save_lock(ctx, id, &lock)?;
    if disable_incompatible {
        for it in list.iter().filter(|i| i.state == "none" && i.folder == "mods") {
            crate::mods::toggle(ctx, id, &it.folder, &it.file_name, false)?;
            out.disabled.push(it.name.clone());
        }
    }
    inst.mc_version = mc.to_string();
    inst.loader = loader.map(|(kind, version)| LoaderRef { kind, version });
    inst.version_id = rt.version_id;
    inst.java_major = rt.java_major;
    store.save_instance(&inst)?;
    linfo!("Instance “{}” changed to {label}: {} files updated, {} switched off, {} worlds copied.", inst.name, out.updated, out.disabled.len(), out.worlds);
    ctx.report(1.0, "Done!");
    Ok(out)
}
