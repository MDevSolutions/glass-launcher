//! Galeria zrzutów ekranu instancji: lista plików i miniatury (PNG pomniejszone do 360 px, cache w `data/cache/thumbs`).
use std::fs;
use std::path::PathBuf;

use base64::Engine as _;
use serde::Serialize;

use crate::ctx::Ctx;
use crate::error::{Error, Result};

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub name: String,
    pub size: u64,
    pub mtime: i64,
}

fn dir(ctx: &Ctx, id: &str) -> PathBuf {
    ctx.paths.game_dir(id).join("screenshots")
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() < 200 && !n.contains(['/', '\\', ':', '\0']) && !n.starts_with('.') && n.to_lowercase().ends_with(".png")
}

pub fn list(ctx: &Ctx, id: &str) -> Vec<Shot> {
    let mut v: Vec<Shot> = vec![];
    if let Ok(rd) = fs::read_dir(dir(ctx, id)) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !valid_name(&n) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if !m.is_file() {
                continue;
            }
            let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
            v.push(Shot { name: n, size: m.len(), mtime });
        }
    }
    v.sort_by(|a, b| b.mtime.cmp(&a.mtime).then(a.name.cmp(&b.name)));
    v
}

pub fn path_of(ctx: &Ctx, id: &str, name: &str) -> Result<PathBuf> {
    if !valid_name(name) {
        return Err(Error::msg("Nieprawidłowa nazwa pliku."));
    }
    let p = dir(ctx, id).join(name);
    if !p.is_file() {
        return Err(Error::msg("Nie znaleziono zrzutu ekranu."));
    }
    Ok(p)
}

/// Pomniejsza obraz RGB(A) 8-bit do szerokości `w` (uśrednianie pikseli).
pub fn downscale(src: &[u8], sw: usize, sh: usize, ch: usize, w: usize) -> (Vec<u8>, usize, usize) {
    let w = w.min(sw).max(1);
    let h = ((sh * w) / sw).max(1);
    let mut out = vec![0u8; w * h * ch];
    for y in 0..h {
        let (y0, y1) = (y * sh / h, ((y + 1) * sh / h).max(y * sh / h + 1).min(sh));
        for x in 0..w {
            let (x0, x1) = (x * sw / w, ((x + 1) * sw / w).max(x * sw / w + 1).min(sw));
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = (yy * sw + xx) * ch;
                    for c in 0..ch {
                        acc[c] += src[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = (y * w + x) * ch;
            for c in 0..ch {
                out[o + c] = (acc[c] / n.max(1)) as u8;
            }
        }
    }
    (out, w, h)
}

/// Miniatura jako data URL (PNG). Wynik jest cache'owany na dysku.
pub fn thumb(ctx: &Ctx, id: &str, name: &str) -> Result<String> {
    let p = path_of(ctx, id, name)?;
    let meta = fs::metadata(&p)?;
    if meta.len() > 40 * 1024 * 1024 {
        return Err(Error::msg("Plik jest zbyt duży na miniaturę."));
    }
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let cdir = ctx.paths.cache.join("thumbs").join(id);
    let cache = cdir.join(format!("{mtime}-{}", name));
    if let Ok(b) = fs::read(&cache) {
        return Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)));
    }
    let f = fs::File::open(&p)?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(f));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut rd = dec.read_info().map_err(|e| Error::msg(format!("Nie można odczytać PNG: {e}")))?;
    let mut buf = vec![0u8; rd.output_buffer_size().ok_or_else(|| Error::msg("Za duży obraz."))?];
    let info = rd.next_frame(&mut buf).map_err(|e| Error::msg(format!("Nie można odczytać PNG: {e}")))?;
    let (ct, ch) = match info.color_type {
        png::ColorType::Rgb => (png::ColorType::Rgb, 3),
        png::ColorType::Rgba => (png::ColorType::Rgba, 4),
        _ => return Err(Error::msg("Nieobsługiwany typ PNG.")),
    };
    let (out, w, h) = downscale(&buf[..info.buffer_size()], info.width as usize, info.height as usize, ch, 360);
    let mut enc_buf = vec![];
    {
        let mut enc = png::Encoder::new(&mut enc_buf, w as u32, h as u32);
        enc.set_color(ct);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(|e| Error::msg(e.to_string()))?;
        wr.write_image_data(&out).map_err(|e| Error::msg(e.to_string()))?;
    }
    let _ = fs::create_dir_all(&cdir);
    let _ = fs::write(&cache, &enc_buf);
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(enc_buf)))
}
