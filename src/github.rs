//! Thin GitHub REST (Git Data API) client used for save synchronisation. All requests go through `Http`
//! (i.e. through Chromium by default). The token never ends up in the log.
use std::time::Duration;

use base64::Engine;
use reqwest::Method;
use serde_json::{json, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::net::Body;
use crate::{lwarn, net};

pub struct Gh {
    pub user: String,
    pub repo: String,
    token: String,
}

#[derive(Debug, Clone)]
pub struct RepoInfo {
    pub private: bool,
    pub branch: String,
    pub admin: bool,
}

#[derive(Debug, Clone)]
pub struct TreeEntry {
    pub path: String,
    pub sha: String,
    pub size: u64,
}

pub fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) && s != "." && s != ".."
}

/// SHA-1 of a "blob" object, computed the way Git does it.
pub fn blob_sha(data: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", data.len()).as_bytes());
    h.update(data);
    net::hex(&h.finalize())
}

impl Gh {
    pub fn new(user: &str, repo: &str, token: &str) -> Result<Self> {
        if !valid_name(user) {
            return Err(Error::msg("A GitHub username may only contain letters, digits, \"-\", \"_\" and \".\"."));
        }
        if !valid_name(repo) {
            return Err(Error::msg("A repository name may only contain letters, digits, \"-\", \"_\" and \".\"."));
        }
        if token.trim().is_empty() {
            return Err(Error::msg("No GitHub token (PAT) provided."));
        }
        Ok(Gh { user: user.into(), repo: repo.into(), token: token.trim().into() })
    }

    fn url(&self, ctx: &Ctx, path: &str) -> String {
        format!("{}{}", ctx.ep.github_api.trim_end_matches('/'), path)
    }
    fn rp(&self, rest: &str) -> String {
        format!("/repos/{}/{}{}", self.user, self.repo, rest)
    }

    /// API call with GitHub rate-limit handling and readable errors.
    pub async fn call(&self, ctx: &Ctx, method: Method, path: &str, body: Option<&Value>) -> Result<Value> {
        let raw = body.map(|b| b.to_string());
        self.call_raw(ctx, method, path, raw.as_deref()).await
    }

    pub async fn call_raw(&self, ctx: &Ctx, method: Method, path: &str, body: Option<&str>) -> Result<Value> {
        let auth = format!("Bearer {}", self.token);
        let headers = [("Authorization", auth.as_str()), ("Accept", "application/vnd.github+json"), ("X-GitHub-Api-Version", "2022-11-28")];
        let url = self.url(ctx, path);
        for attempt in 0..8u32 {
            let r = ctx.http.request_json(ctx, method.clone(), &url, &headers, body.map(Body::Raw).unwrap_or(Body::None)).await;
            match r {
                Err(Error::Http { status, body: b, .. }) if (status == 403 || status == 429) && b.to_lowercase().contains("rate limit") && attempt < 7 => {
                    let wait = 30 + attempt as u64 * 30;
                    lwarn!("GitHub rate limit – waiting {wait} s (attempt {}/8).", attempt + 1);
                    ctx.label(&format!("GitHub rate limit – waiting {wait} s…"));
                    net::sleep_cancel(ctx, Duration::from_secs(wait)).await?;
                }
                Err(Error::Http { status: 401, .. }) => return Err(Error::msg("GitHub rejected the token (401). Check that the token is correct and has not expired.")),
                other => return other,
            }
        }
        Err(Error::msg("GitHub kept rate-limiting requests – try again in a few minutes."))
    }

    pub async fn login(&self, ctx: &Ctx) -> Result<String> {
        let r = self.call(ctx, Method::GET, "/user", None).await?;
        Ok(r["login"].as_str().unwrap_or("").to_string())
    }

    pub async fn repo_info(&self, ctx: &Ctx) -> Result<Option<RepoInfo>> {
        match self.call(ctx, Method::GET, &self.rp(""), None).await {
            Ok(r) => Ok(Some(RepoInfo { private: r["private"].as_bool().unwrap_or(false), branch: r["default_branch"].as_str().unwrap_or("main").to_string(), admin: r["permissions"]["admin"].as_bool().unwrap_or(false) })),
            Err(Error::Http { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn create_repo(&self, ctx: &Ctx) -> Result<()> {
        let b = json!({"name": self.repo, "private": true, "auto_init": true, "description": "Minecraft world saves (Glass Launcher). Private repository – do not make it public."});
        self.call(ctx, Method::POST, "/user/repos", Some(&b)).await?;
        Ok(())
    }

    pub async fn make_private(&self, ctx: &Ctx) -> Result<()> {
        self.call(ctx, Method::PATCH, &self.rp(""), Some(&json!({"private": true}))).await?;
        Ok(())
    }

    /// (commit sha, tree sha)
    pub async fn head(&self, ctx: &Ctx, branch: &str) -> Result<(String, String)> {
        let r = self.call(ctx, Method::GET, &self.rp(&format!("/git/ref/heads/{branch}")), None).await?;
        let commit = r["object"]["sha"].as_str().ok_or_else(|| Error::msg("GitHub did not return the branch commit."))?.to_string();
        let c = self.call(ctx, Method::GET, &self.rp(&format!("/git/commits/{commit}")), None).await?;
        let tree = c["tree"]["sha"].as_str().ok_or_else(|| Error::msg("GitHub did not return the commit tree."))?.to_string();
        Ok((commit, tree))
    }

    /// Contents of a subtree (recursive). Returns blobs only.
    pub async fn tree_recursive(&self, ctx: &Ctx, sha: &str) -> Result<Vec<TreeEntry>> {
        let r = self.call(ctx, Method::GET, &self.rp(&format!("/git/trees/{sha}?recursive=1")), None).await?;
        if r["truncated"].as_bool().unwrap_or(false) {
            return Err(Error::msg("The saves repository is too large to list (over 100k files)."));
        }
        Ok(r["tree"].as_array().into_iter().flatten().filter(|e| e["type"].as_str() == Some("blob")).filter_map(|e| Some(TreeEntry { path: e["path"].as_str()?.to_string(), sha: e["sha"].as_str()?.to_string(), size: e["size"].as_u64().unwrap_or(0) })).collect())
    }

    /// Direct children of a tree: (name, type, sha)
    pub async fn tree_children(&self, ctx: &Ctx, sha: &str) -> Result<Vec<(String, String, String)>> {
        let r = self.call(ctx, Method::GET, &self.rp(&format!("/git/trees/{sha}")), None).await?;
        Ok(r["tree"].as_array().into_iter().flatten().filter_map(|e| Some((e["path"].as_str()?.to_string(), e["type"].as_str()?.to_string(), e["sha"].as_str()?.to_string()))).collect())
    }

    /// Tree of any commit (used to go back in the history of a world).
    pub async fn commit_tree(&self, ctx: &Ctx, commit: &str) -> Result<String> {
        if commit.len() != 40 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::msg("Invalid version identifier."));
        }
        let c = self.call(ctx, Method::GET, &self.rp(&format!("/git/commits/{commit}")), None).await?;
        c["tree"]["sha"].as_str().map(String::from).ok_or_else(|| Error::msg("GitHub returned no tree for this commit."))
    }
    /// Newest commits that touched `path`.
    pub async fn commits(&self, ctx: &Ctx, branch: &str, path: &str, n: u32) -> Result<Vec<Value>> {
        let enc: String = path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        let r = self.call(ctx, Method::GET, &self.rp(&format!("/commits?sha={branch}&path={enc}&per_page={n}")), None).await?;
        Ok(r.as_array().cloned().unwrap_or_default())
    }
    pub async fn blob_get(&self, ctx: &Ctx, sha: &str) -> Result<Vec<u8>> {
        let r = self.call(ctx, Method::GET, &self.rp(&format!("/git/blobs/{sha}")), None).await?;
        if r["encoding"].as_str() != Some("base64") {
            return Err(Error::msg("GitHub returned a blob in an unknown encoding."));
        }
        let text: String = r["content"].as_str().unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| Error::msg(format!("Corrupted file content from GitHub: {e}")))
    }

    pub async fn blob_put(&self, ctx: &Ctx, data: &[u8]) -> Result<String> {
        let enc = base64::engine::general_purpose::STANDARD.encode(data);
        let body = format!("{{\"content\":\"{enc}\",\"encoding\":\"base64\"}}");
        let r = self.call_raw(ctx, Method::POST, &self.rp("/git/blobs"), Some(&body)).await?;
        let sha = r["sha"].as_str().ok_or_else(|| Error::msg("GitHub did not return the checksum of the uploaded file."))?.to_string();
        let expect = blob_sha(data);
        if sha != expect {
            return Err(Error::msg(format!("GitHub stored the file with a different checksum than the local one ({sha} ≠ {expect}) – aborting to avoid corrupting the save.")));
        }
        Ok(sha)
    }

    /// Checksum of one file on the main branch (needed to replace it). None = no such file.
    pub async fn file_sha(&self, ctx: &Ctx, path: &str) -> Result<Option<String>> {
        match self.call(ctx, Method::GET, &self.rp(&format!("/contents/{path}")), None).await {
            Ok(r) => Ok(r["sha"].as_str().map(String::from)),
            Err(Error::Http { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Creates or replaces one file.
    pub async fn file_put(&self, ctx: &Ctx, path: &str, data: &[u8], msg: &str, sha: Option<&str>) -> Result<()> {
        let mut b = json!({"message": msg, "content": base64::engine::general_purpose::STANDARD.encode(data)});
        if let Some(s) = sha {
            b["sha"] = json!(s);
        }
        self.call(ctx, Method::PUT, &self.rp(&format!("/contents/{path}")), Some(&b)).await?;
        Ok(())
    }

    pub async fn file_delete(&self, ctx: &Ctx, path: &str, msg: &str, sha: &str) -> Result<()> {
        self.call(ctx, Method::DELETE, &self.rp(&format!("/contents/{path}")), Some(&json!({"message": msg, "sha": sha}))).await?;
        Ok(())
    }

    /// `entries`: (path, Some(sha) | None = delete, Some(content) for small text files)
    pub async fn tree_create(&self, ctx: &Ctx, base: &str, entries: &[Value]) -> Result<String> {
        let r = self.call(ctx, Method::POST, &self.rp("/git/trees"), Some(&json!({"base_tree": base, "tree": entries}))).await?;
        Ok(r["sha"].as_str().ok_or_else(|| Error::msg("GitHub did not return the new tree."))?.to_string())
    }

    pub async fn commit_create(&self, ctx: &Ctx, msg: &str, tree: &str, parent: &str) -> Result<String> {
        let r = self.call(ctx, Method::POST, &self.rp("/git/commits"), Some(&json!({"message": msg, "tree": tree, "parents": [parent]}))).await?;
        Ok(r["sha"].as_str().ok_or_else(|| Error::msg("GitHub did not return the new commit."))?.to_string())
    }

    /// Moves the branch (no force). `Ok(false)` = the branch changed in the meantime (not a fast-forward).
    pub async fn ref_update(&self, ctx: &Ctx, branch: &str, sha: &str) -> Result<bool> {
        match self.call(ctx, Method::PATCH, &self.rp(&format!("/git/refs/heads/{branch}")), Some(&json!({"sha": sha, "force": false}))).await {
            Ok(_) => Ok(true),
            Err(Error::Http { status: 422, .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }
}
