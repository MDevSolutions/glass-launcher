//! "Sign in with GitHub" for cloud saves: OAuth device flow (no client secret, no redirect, works in a portable app).
//! The user sees a short code, approves the launcher on github.com and the launcher receives a token that is sealed
//! exactly like a personal access token. The token never ends up in the log or in the UI.
use reqwest::Method;
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::net::Body;
use crate::store::Store;

/// Client ID of the launcher's GitHub OAuth App (public by design, it is not a secret). Empty = not configured.
pub const CLIENT_ID: &str = "Ov23liICSEaEUMHPDc9A";
/// Needed to create / write a PRIVATE repository on the user's account.
pub const SCOPE: &str = "repo";

pub fn client_id() -> String {
    std::env::var("GLASS_GITHUB_CLIENT_ID").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| CLIENT_ID.to_string())
}

pub fn available() -> bool {
    !client_id().is_empty()
}

fn web(ctx: &Ctx, path: &str) -> String {
    format!("{}{}", ctx.ep.github_web.trim_end_matches('/'), path)
}

fn flow_error(code: &str, desc: &str) -> Error {
    match code {
        "device_flow_disabled" => Error::msg("The launcher's GitHub app does not have the device flow enabled. Use a personal access token for now."),
        "incorrect_client_credentials" | "unauthorized_client" => Error::msg("GitHub does not recognise the launcher's sign-in app (wrong client ID). Use a personal access token for now."),
        "access_denied" => Error::msg("Sign-in was cancelled on GitHub."),
        "expired_token" | "token_expired" => Error::msg("The sign-in code expired. Start again."),
        _ => Error::msg(format!("GitHub sign-in failed: {}", if desc.is_empty() { code } else { desc })),
    }
}

/// Step 1: asks GitHub for a device + user code. The page the user must open is fixed here (not taken from the response).
pub async fn start(ctx: &Ctx) -> Result<Value> {
    let cid = client_id();
    if cid.is_empty() {
        return Err(Error::msg("Sign-in with GitHub is not set up in this build. Use a personal access token instead."));
    }
    let r = ctx.http.request_json(ctx, Method::POST, &web(ctx, "/login/device/code"), &[("Accept", "application/json")], Body::Form(&[("client_id", cid.as_str()), ("scope", SCOPE)])).await?;
    if let Some(e) = r["error"].as_str() {
        return Err(flow_error(e, r["error_description"].as_str().unwrap_or("")));
    }
    let (device, user) = (r["device_code"].as_str().unwrap_or(""), r["user_code"].as_str().unwrap_or(""));
    if device.is_empty() || user.is_empty() {
        return Err(Error::msg("GitHub returned an incomplete response to the sign-in request."));
    }
    Ok(json!({
        "deviceCode": device,
        "userCode": user,
        "verificationUri": "https://github.com/login/device",
        "expiresIn": r["expires_in"].as_u64().unwrap_or(900).clamp(60, 1800),
        "interval": r["interval"].as_u64().unwrap_or(5).clamp(5, 60),
    }))
}

/// Step 2 (called repeatedly by the UI every `interval` seconds): `{status: "pending" | "slow_down" | "ok"}`.
/// On "ok" the token is verified, sealed and saved together with the GitHub login.
pub async fn poll(ctx: &Ctx, store: &Store, device_code: &str) -> Result<Value> {
    let cid = client_id();
    if cid.is_empty() || device_code.trim().is_empty() {
        return Err(Error::msg("No sign-in in progress."));
    }
    let r = ctx
        .http
        .request_json(
            ctx,
            Method::POST,
            &web(ctx, "/login/oauth/access_token"),
            &[("Accept", "application/json")],
            Body::Form(&[("client_id", cid.as_str()), ("device_code", device_code.trim()), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")]),
        )
        .await?;
    if let Some(e) = r["error"].as_str() {
        return match e {
            "authorization_pending" => Ok(json!({"status": "pending"})),
            "slow_down" => Ok(json!({"status": "slow_down", "interval": r["interval"].as_u64().unwrap_or(10).clamp(5, 120)})),
            "expired_token" => Ok(json!({"status": "expired"})),
            "access_denied" => Ok(json!({"status": "denied"})),
            other => Err(flow_error(other, r["error_description"].as_str().unwrap_or(""))),
        };
    }
    let token = r["access_token"].as_str().unwrap_or("").trim().to_string();
    if token.is_empty() {
        return Err(Error::msg("GitHub returned no token."));
    }
    if !r["scope"].as_str().unwrap_or("").split([',', ' ']).any(|s| s == "repo") {
        return Err(Error::msg("The \"repo\" permission was not granted – the launcher cannot create or write the private saves repository without it. Sign in again and allow it."));
    }
    let bearer = format!("Bearer {token}");
    let me = ctx
        .http
        .request_json(ctx, Method::GET, &format!("{}/user", ctx.ep.github_api.trim_end_matches('/')), &[("Authorization", bearer.as_str()), ("Accept", "application/vnd.github+json"), ("X-GitHub-Api-Version", "2022-11-28")], Body::None)
        .await?;
    let login = me["login"].as_str().unwrap_or("").to_string();
    if !crate::github::valid_name(&login) {
        return Err(Error::msg("GitHub returned an unexpected username."));
    }
    let sealed = crate::auth::seal(&token);
    store.update_config(|c| {
        // another account than before → the old repository setting does not apply
        if !c.github_user.eq_ignore_ascii_case(&login) {
            c.github_repo.clear();
        }
        c.github_user = login.clone();
        c.github_token = sealed.clone();
        c.github_oauth = true;
    })?;
    crate::linfo!("✓ Signed in to GitHub as {login}.");
    Ok(json!({"status": "ok", "user": login}))
}
