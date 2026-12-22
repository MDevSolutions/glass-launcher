//! Skin and cape of a Microsoft account (Minecraft Services), with a flat preview of the player from the front.
use std::path::Path;

use base64::Engine;
use image::{imageops, RgbaImage};
use reqwest::Method;
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::net::Body;

/// Checks a skin file: PNG, 64×64 (or the old 64×32).
pub fn check(png: &[u8]) -> Result<RgbaImage> {
    let bad = || Error::msg("This is not a Minecraft skin. It must be a PNG picture of 64×64 (or 64×32) pixels.");
    if png.len() > 200_000 {
        return Err(bad());
    }
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|_| bad())?.to_rgba8();
    if img.width() != 64 || (img.height() != 64 && img.height() != 32) {
        return Err(bad());
    }
    Ok(img)
}

/// The front of the player as a PNG of 128×256.
pub fn preview(skin: &RgbaImage, slim: bool) -> Vec<u8> {
    let new = skin.height() == 64;
    let mut out = RgbaImage::new(16, 32);
    let part = |out: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, dx: i64, dy: i64, flip: bool| {
        let mut p = imageops::crop_imm(skin, x, y, w, h).to_image();
        if flip {
            p = imageops::flip_horizontal(&p);
        }
        imageops::overlay(out, &p, dx, dy);
    };
    let aw = if slim { 3 } else { 4 };
    part(&mut out, 8, 8, 8, 8, 4, 0, false);
    part(&mut out, 20, 20, 8, 12, 4, 8, false);
    part(&mut out, 44, 20, aw, 12, 4 - aw as i64, 8, false);
    part(&mut out, 4, 20, 4, 12, 4, 20, false);
    if new {
        part(&mut out, 36, 52, aw, 12, 12, 8, false);
        part(&mut out, 20, 52, 4, 12, 8, 20, false);
        // second layer
        part(&mut out, 20, 36, 8, 12, 4, 8, false);
        part(&mut out, 44, 36, aw, 12, 4 - aw as i64, 8, false);
        part(&mut out, 52, 52, aw, 12, 12, 8, false);
        part(&mut out, 4, 36, 4, 12, 4, 20, false);
        part(&mut out, 4, 52, 4, 12, 8, 20, false);
    } else {
        part(&mut out, 44, 20, aw, 12, 12, 8, true);
        part(&mut out, 4, 20, 4, 12, 8, 20, true);
    }
    part(&mut out, 40, 8, 8, 8, 4, 0, false);
    let big = imageops::resize(&out, 128, 256, imageops::FilterType::Nearest);
    let mut b = std::io::Cursor::new(vec![]);
    let _ = big.write_to(&mut b, image::ImageFormat::Png);
    b.into_inner()
}

pub fn data_uri(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

/// Profile from Minecraft Services → what the interface shows.
async fn describe(ctx: &Ctx, p: &Value) -> Value {
    let skin = p["skins"].as_array().and_then(|a| a.iter().find(|s| s["state"] == "ACTIVE").or(a.first())).cloned().unwrap_or(Value::Null);
    let slim = skin["variant"].as_str() == Some("SLIM");
    let mut pic = Value::Null;
    if let Some(u) = skin["url"].as_str().filter(|u| u.contains("textures.minecraft.net/texture/") || cfg!(debug_assertions)) {
        let f = ctx.paths.tmp.join(format!("skin-{}.png", u.rsplit('/').next().unwrap_or("x").chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>()));
        let url = if u.contains("textures.minecraft.net") { u.replacen("http://", "https://", 1) } else { u.to_string() };
        if ctx.http.download(ctx, &url, &f, &Default::default()).await.is_ok() {
            if let Some(img) = std::fs::read(&f).ok().and_then(|b| check(&b).ok()) {
                pic = json!(data_uri(&preview(&img, slim)));
            }
        }
        let _ = std::fs::remove_file(&f);
    }
    let capes: Vec<Value> = p["capes"].as_array().map(|a| a.iter().map(|c| json!({"id": c["id"], "name": c["alias"], "active": c["state"] == "ACTIVE"})).collect()).unwrap_or_default();
    json!({"name": p["name"], "slim": slim, "preview": pic, "capes": capes})
}

pub async fn get(ctx: &Ctx, token: &str) -> Result<Value> {
    let p = ctx.http.get_json(ctx, &ctx.ep.mc_profile, &[("Authorization", &format!("Bearer {token}"))]).await?;
    Ok(describe(ctx, &p).await)
}

async fn call(ctx: &Ctx, token: &str, m: Method, path: &str, body: Body<'_>) -> Result<Value> {
    let r = ctx.http.request_json(ctx, m, &format!("{}{path}", ctx.ep.mc_profile), &[("Authorization", &format!("Bearer {token}"))], body).await;
    match r {
        Ok(p) if p["skins"].is_array() => Ok(describe(ctx, &p).await),
        // some answers carry no profile
        Ok(_) => get(ctx, token).await,
        Err(Error::Http { status: 429, .. }) => Err(Error::msg("Minecraft limits how often the skin can be changed. Try again in a few minutes.")),
        Err(Error::Http { status: 400, .. }) => Err(Error::msg("Minecraft rejected this skin file.")),
        Err(e) => Err(e),
    }
}

pub async fn upload(ctx: &Ctx, token: &str, file: &Path, slim: bool) -> Result<Value> {
    if std::fs::metadata(file)?.len() > 200_000 {
        return Err(Error::msg("This is not a Minecraft skin. It must be a PNG picture of 64×64 (or 64×32) pixels."));
    }
    let png = std::fs::read(file)?;
    check(&png)?;
    let b = format!("glass{:x}", chrono::Utc::now().timestamp_micros());
    let mut data = format!("--{b}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{}\r\n--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n", if slim { "slim" } else { "classic" }).into_bytes();
    data.extend(&png);
    data.extend(format!("\r\n--{b}--\r\n").as_bytes());
    call(ctx, token, Method::POST, "/skins", Body::Bytes { kind: &format!("multipart/form-data; boundary={b}"), data: &data }).await
}

pub async fn cape(ctx: &Ctx, token: &str, id: &str) -> Result<Value> {
    if id.is_empty() {
        call(ctx, token, Method::DELETE, "/capes/active", Body::None).await
    } else {
        call(ctx, token, Method::PUT, "/capes/active", Body::Json(&json!({"capeId": id}))).await
    }
}
