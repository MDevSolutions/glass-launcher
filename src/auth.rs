//! Accounts: offline mode and Microsoft sign-in → Xbox Live → XSTS → Minecraft Services.
use base64::Engine;
use md5::{Digest, Md5};
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::{ldebug, linfo};

pub const CLIENT_ID: &str = "00000000402b5328";
pub const REDIRECT: &str = "https://login.live.com/oauth20_desktop.srf";
const SCOPE: &str = "XboxLive.signin offline_access";

pub fn offline_uuid(name: &str) -> String {
    let mut h: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    h[6] = (h[6] & 0x0f) | 0x30;
    h[8] = (h[8] & 0x3f) | 0x80;
    let x = crate::net::hex(&h);
    format!("{}-{}-{}-{}-{}", &x[..8], &x[8..12], &x[12..16], &x[16..20], &x[20..])
}

pub fn clean_offline_name(name: &str) -> Result<String> {
    let clean: String = name.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(16).collect();
    if clean.len() < 3 {
        return Err(Error::msg("The nickname must be 3–16 characters (letters, digits, underscore)."));
    }
    Ok(clean)
}

pub fn authorize_url(ctx: &Ctx) -> String {
    format!(
        "{}?client_id={CLIENT_ID}&response_type=code&redirect_uri={}&scope={}&prompt=select_account",
        ctx.ep.ms_authorize,
        percent_encoding::utf8_percent_encode(REDIRECT, percent_encoding::NON_ALPHANUMERIC),
        percent_encoding::utf8_percent_encode(SCOPE, percent_encoding::NON_ALPHANUMERIC)
    )
}

#[derive(Clone, Debug)]
pub struct McSession {
    pub refresh_token: String,
    pub mc_token: String,
    pub name: String,
    pub uuid: String,
    pub xuid: String,
}

fn xerr(e: Error) -> Error {
    if let Error::Http { body, status, .. } = &e {
        if let Ok(j) = serde_json::from_str::<Value>(body) {
            let code = j["XErr"].as_u64().unwrap_or(0);
            let msg = match code {
                2148916233 => "This Microsoft account has no Xbox profile. Create one at xbox.com and try again.",
                2148916235 => "Xbox Live is not available in your country.",
                2148916236 | 2148916237 => "The account needs adult verification on the Xbox site.",
                2148916238 => "This is a child account – add it to a Microsoft family to play.",
                _ => "",
            };
            if !msg.is_empty() {
                return Error::msg(msg);
            }
        }
        if *status == 401 || *status == 403 {
            return Error::msg(format!("Xbox sign-in failed (HTTP {status})."));
        }
    }
    e
}

fn jwt_claim(token: &str, key: &str) -> String {
    token
        .split('.')
        .nth(1)
        .and_then(|p| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(p.trim_end_matches('=')).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|j| j[key].as_str().map(String::from))
        .unwrap_or_default()
}

async fn minecraft_from_ms_token(ctx: &Ctx, ms_access: &str, refresh: String) -> Result<McSession> {
    ldebug!("Sign-in: Xbox Live…");
    let xbl = ctx
        .http
        .post_json(
            ctx,
            &ctx.ep.xbl_auth,
            &[("Accept", "application/json")],
            &json!({"Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access}")}, "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"}),
        )
        .await
        .map_err(xerr)?;
    let xbl_token = xbl["Token"].as_str().ok_or_else(|| Error::msg("Xbox Live returned no token."))?.to_string();
    let uhs = xbl["DisplayClaims"]["xui"][0]["uhs"].as_str().unwrap_or("").to_string();
    ldebug!("Sign-in: XSTS…");
    let xsts = ctx
        .http
        .post_json(
            ctx,
            &ctx.ep.xsts_auth,
            &[("Accept", "application/json")],
            &json!({"Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl_token]}, "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"}),
        )
        .await
        .map_err(xerr)?;
    let xsts_token = xsts["Token"].as_str().ok_or_else(|| Error::msg("XSTS returned no token."))?.to_string();
    let uhs = xsts["DisplayClaims"]["xui"][0]["uhs"].as_str().map(String::from).unwrap_or(uhs);
    ldebug!("Sign-in: Minecraft Services…");
    let mc = ctx.http.post_json(ctx, &ctx.ep.mc_login, &[("Accept", "application/json")], &json!({"identityToken": format!("XBL3.0 x={uhs};{xsts_token}")})).await.map_err(xerr)?;
    let mc_token = mc["access_token"].as_str().ok_or_else(|| Error::msg("Minecraft Services returned no token."))?.to_string();
    let auth = format!("Bearer {mc_token}");
    let profile = match ctx.http.get_json(ctx, &ctx.ep.mc_profile, &[("Authorization", auth.as_str())]).await {
        Ok(p) => p,
        Err(Error::Http { status: 404, .. }) => return Err(Error::msg("This Microsoft account does not own Minecraft: Java Edition.")),
        Err(e) => return Err(e),
    };
    let name = profile["name"].as_str().ok_or_else(|| Error::msg("This Microsoft account does not own Minecraft: Java Edition."))?.to_string();
    let uuid = profile["id"].as_str().unwrap_or("").to_string();
    let xuid = jwt_claim(&mc_token, "xuid");
    Ok(McSession { refresh_token: refresh, mc_token, name, uuid, xuid })
}

/// Exchanges the code from the sign-in window for a full Minecraft session.
pub async fn complete_login(ctx: &Ctx, code: &str) -> Result<McSession> {
    linfo!("Microsoft sign-in: exchanging the code for a token…");
    let tok = ctx
        .http
        .post_form(ctx, &ctx.ep.ms_token, &[("client_id", CLIENT_ID), ("code", code), ("grant_type", "authorization_code"), ("redirect_uri", REDIRECT), ("scope", SCOPE)])
        .await?;
    let access = tok["access_token"].as_str().ok_or_else(|| Error::msg("Microsoft returned no access token."))?;
    let refresh = tok["refresh_token"].as_str().unwrap_or("").to_string();
    minecraft_from_ms_token(ctx, access, refresh).await
}

pub async fn refresh(ctx: &Ctx, refresh_token: &str) -> Result<McSession> {
    linfo!("Refreshing the Microsoft session…");
    let tok = ctx
        .http
        .post_form(ctx, &ctx.ep.ms_token, &[("client_id", CLIENT_ID), ("refresh_token", refresh_token), ("grant_type", "refresh_token"), ("redirect_uri", REDIRECT), ("scope", SCOPE)])
        .await?;
    let access = tok["access_token"].as_str().ok_or_else(|| Error::msg("Microsoft returned no access token."))?;
    let new_refresh = tok["refresh_token"].as_str().map(String::from).unwrap_or_else(|| refresh_token.to_string());
    minecraft_from_ms_token(ctx, access, new_refresh).await
}

// ------------------------------------------------------------ refresh token encryption
pub fn seal(text: &str) -> String {
    #[cfg(windows)]
    if let Some(b) = dpapi::protect(text.as_bytes()) {
        return format!("dpapi:{}", base64::engine::general_purpose::STANDARD.encode(b));
    }
    format!("raw:{}", base64::engine::general_purpose::STANDARD.encode(text.as_bytes()))
}

pub fn unseal(blob: &str) -> String {
    let Some((kind, data)) = blob.split_once(':') else { return String::new() };
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else { return String::new() };
    match kind {
        "raw" => String::from_utf8(bytes).unwrap_or_default(),
        #[cfg(windows)]
        "dpapi" => dpapi::unprotect(&bytes).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default(),
        _ => String::new(), // e.g. "enc:" from the Electron version – requires signing in again
    }
}

#[cfg(windows)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB};

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
    }
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as *mut core::ffi::c_void);
        v
    }
    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        unsafe {
            let input = blob(data);
            let mut out = std::mem::zeroed::<CRYPT_INTEGER_BLOB>();
            if CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut out) != 0 {
                Some(take(out))
            } else {
                None
            }
        }
    }
    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        unsafe {
            let input = blob(data);
            let mut out = std::mem::zeroed::<CRYPT_INTEGER_BLOB>();
            if CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut out) != 0 {
                Some(take(out))
            } else {
                None
            }
        }
    }
}

/// Device-code sign-in (no embedded browser): step 1 returns the code the user types on microsoft.com/link.
pub async fn device_start(ctx: &Ctx) -> Result<Value> {
    let url = ctx.ep.ms_token.replace("oauth20_token.srf", "oauth20_connect.srf");
    let r = ctx.http.post_form(ctx, &url, &[("client_id", CLIENT_ID), ("scope", SCOPE), ("response_type", "device_code")]).await?;
    let (device, user) = (r["device_code"].as_str().unwrap_or(""), r["user_code"].as_str().unwrap_or(""));
    if device.is_empty() || user.is_empty() {
        return Err(Error::msg(format!("Microsoft returned an incomplete response to the sign-in request ({}).", r["error_description"].as_str().unwrap_or("no details"))));
    }
    Ok(json!({
        "deviceCode": device,
        "userCode": user,
        "verificationUri": r["verification_uri"].as_str().unwrap_or("https://www.microsoft.com/link"),
        "expiresIn": r["expires_in"].as_u64().unwrap_or(900).clamp(60, 1800),
        "interval": r["interval"].as_u64().unwrap_or(5).clamp(3, 60),
    }))
}

/// Step 2: `Ok(None)` while pending, `Ok(Some(session))` when the user approved.
pub async fn device_poll(ctx: &Ctx, device_code: &str) -> Result<DevicePoll> {
    let r = match ctx.http.post_form(ctx, &ctx.ep.ms_token, &[("client_id", CLIENT_ID), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("device_code", device_code)]).await {
        Ok(v) => v,
        // "authorization_pending" and friends come back as HTTP 400 with a JSON body
        Err(Error::Http { body, .. }) => serde_json::from_str::<Value>(&body).map_err(|_| Error::msg("Microsoft returned an unexpected response."))?,
        Err(e) => return Err(e),
    };
    if let Some(e) = r["error"].as_str() {
        return Ok(match e {
            "authorization_pending" => DevicePoll::Pending,
            "slow_down" => DevicePoll::SlowDown,
            "expired_token" | "bad_verification_code" => DevicePoll::Expired,
            "authorization_declined" | "access_denied" => DevicePoll::Denied,
            other => return Err(Error::msg(format!("Microsoft sign-in failed: {other} {}", r["error_description"].as_str().unwrap_or("")))),
        });
    }
    let access = r["access_token"].as_str().ok_or_else(|| Error::msg("Microsoft returned no access token."))?;
    let refresh = r["refresh_token"].as_str().unwrap_or("").to_string();
    Ok(DevicePoll::Done(minecraft_from_ms_token(ctx, access, refresh).await?))
}

pub enum DevicePoll {
    Pending,
    SlowDown,
    Expired,
    Denied,
    Done(McSession),
}
