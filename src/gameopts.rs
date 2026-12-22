//! Shared game settings: keys, volume, field of view, language… taken from one instance and given to every new one, so the
//! player does not set them again after each installation.
use std::fs;
use std::path::PathBuf;

use crate::ctx::Ctx;
use crate::error::{Error, Result};

/// The player's habits: they win over the settings that come with a modpack.
const PERSONAL: [&str; 18] = [
    "fov", "lang", "mouseSensitivity", "invertYMouse", "autoJump", "toggleCrouch", "toggleSprint", "mainHand", "bobView", "showSubtitles", "chatScale", "rawMouseInput", "mouseWheelSensitivity", "discrete_mouse_scroll", "narrator", "gamma", "fovEffectScale", "darkMojangStudiosBackground",
];
/// Depends on the pack as well: only for instances without settings of their own.
const OTHER: [&str; 11] = ["renderDistance", "simulationDistance", "maxFps", "enableVsync", "guiScale", "fullscreen", "skipMultiplayerWarning", "tutorialStep", "onboardAccessibility", "graphicsMode", "biomeBlendRadius"];

fn file(ctx: &Ctx) -> PathBuf {
    ctx.paths.data.join("game-options.txt")
}

pub fn saved(ctx: &Ctx) -> bool {
    file(ctx).is_file()
}

fn personal(k: &str) -> bool {
    k.starts_with("key_") || k.starts_with("soundCategory_") || PERSONAL.contains(&k)
}

fn parse(t: &str) -> Vec<(String, String)> {
    t.lines().filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim_end().to_string())).filter(|(k, _)| !k.is_empty()).collect()
}

/// Until 1.12 keys were numbers, later they are names (`key.keyboard.w`). They cannot be mixed in one file.
fn numeric_keys(o: &[(String, String)]) -> Option<bool> {
    o.iter().find(|(k, _)| k.starts_with("key_")).map(|(_, v)| v.split(':').next().unwrap_or("").parse::<i32>().is_ok())
}

/// Remembers the settings of an instance. Returns how many.
pub fn take(ctx: &Ctx, inst: &str) -> Result<usize> {
    let t = fs::read_to_string(ctx.paths.game_dir(inst).join("options.txt")).map_err(|_| Error::msg("This instance has no game settings yet. Start it once and set everything in the game."))?;
    let all = parse(&t);
    let keep: Vec<String> = all.iter().filter(|(k, _)| k == "version" || personal(k) || OTHER.contains(&k.as_str())).map(|(k, v)| format!("{k}:{v}")).collect();
    let n = keep.len().saturating_sub(keep.iter().filter(|l| l.starts_with("version:")).count());
    if n == 0 {
        return Err(Error::msg("This instance has no game settings yet. Start it once and set everything in the game."));
    }
    fs::create_dir_all(&ctx.paths.data)?;
    fs::write(file(ctx), keep.join("\n") + "\n")?;
    Ok(n)
}

pub fn forget(ctx: &Ctx) {
    let _ = fs::remove_file(file(ctx));
}

/// Gives the remembered settings to an instance. False when there is nothing to give.
pub fn give(ctx: &Ctx, inst: &str) -> Result<bool> {
    let Ok(t) = fs::read_to_string(file(ctx)) else { return Ok(false) };
    let ours = parse(&t);
    let p = ctx.paths.game_dir(inst).join("options.txt");
    let old = fs::read_to_string(&p).ok();
    let mut out: Vec<(String, String)>;
    match old.as_deref().map(parse).filter(|o| !o.is_empty()) {
        None => out = ours, // with its `version` line, so the game converts older settings by itself
        Some(theirs) => {
            let mix_keys = match (numeric_keys(&ours), numeric_keys(&theirs)) {
                (Some(a), Some(b)) => a == b,
                (Some(a), None) => !a && theirs.iter().any(|(k, v)| k == "version" && v.parse::<i32>().unwrap_or(0) >= 1519),
                _ => true,
            };
            out = theirs;
            for (k, v) in ours.into_iter().filter(|(k, _)| personal(k) && (mix_keys || !k.starts_with("key_"))) {
                match out.iter_mut().find(|(x, _)| *x == k) {
                    Some(x) => x.1 = v,
                    None => out.push((k, v)),
                }
            }
        }
    }
    fs::create_dir_all(ctx.paths.game_dir(inst))?;
    fs::write(&p, out.iter().map(|(k, v)| format!("{k}:{v}\n")).collect::<String>())?;
    Ok(true)
}
