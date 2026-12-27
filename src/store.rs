//! Configuration and instances stored as JSON in the data folder (format compatible with the Electron version).
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::paths::Paths;

static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Account {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
}
impl Default for Account {
    fn default() -> Self {
        Account { kind: "offline".into(), name: "Player".into(), uuid: None }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub curseforge_api_key: String,
    pub account: Account,
    pub ms_session: String,
    pub ram: u32,
    pub java_args: String,
    pub minimize_on_play: bool,
    pub verbose_log: bool,
    /// Optional proxy address (e.g. http://host:port). Empty = system proxy.
    pub proxy: String,
    /// Save synchronisation through a private GitHub repository.
    pub github_user: String,
    pub github_repo: String,
    /// Encrypted token (DPAPI on Windows).
    pub github_token: String,
    /// The token came from "Sign in with GitHub" (not a manually pasted PAT).
    pub github_oauth: bool,
    pub device_name: String,
    /// Saved offline nicknames (quick switching).
    pub nicks: Vec<String>,
    /// Last signed-in Microsoft account (so you can switch back to it after using a nickname).
    pub ms_profile: Account,
    /// JVM flags profile: "tuned" (recommended) | "basic".
    pub jvm_profile: String,
    /// GitHub repositories with modpacks (`owner/name`).
    pub pack_repos: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
impl Default for Config {
    fn default() -> Self {
        Config {
            curseforge_api_key: String::new(),
            account: Account::default(),
            ms_session: String::new(),
            ram: 4096,
            java_args: String::new(),
            minimize_on_play: true,
            verbose_log: false,
            proxy: String::new(),
            github_user: String::new(),
            github_repo: String::new(),
            github_token: String::new(),
            github_oauth: false,
            device_name: String::new(),
            nicks: Vec::new(),
            ms_profile: Account { kind: "microsoft".into(), name: String::new(), uuid: None },
            jvm_profile: "tuned".into(),
            pack_repos: Vec::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LoaderRef {
    #[serde(rename = "type")]
    pub kind: String,
    pub version: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CfRef {
    pub project_id: u64,
    pub file_id: u64,
    pub url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MrRef {
    pub project_id: String,
    pub version_id: String,
    pub url: Option<String>,
}

/// A pack from a GitHub repository.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GhRef {
    /// `owner/name#pack`
    pub pack: String,
    pub version: String,
    pub url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub pack_name: String,
    pub pack_version: String,
    pub logo: Option<String>,
    pub mc_version: String,
    pub loader: Option<LoaderRef>,
    pub version_id: String,
    pub java_major: u32,
    pub created: i64,
    pub last_played: i64,
    pub ram: Option<u32>,
    pub java_args: String,
    pub warnings: u32,
    pub cf: Option<CfRef>,
    /// "curseforge" | "modrinth" | "github" | "custom" (empty in older instances = curseforge)
    pub origin: String,
    pub mr: Option<MrRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gh: Option<GhRef>,
    /// Game window resolution (0 = default) and fullscreen.
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    /// Custom java(w).exe (empty = Java downloaded by the launcher).
    pub java_path: String,
    /// Extra environment variables, one KEY=VALUE pair per line.
    pub env: String,
    /// Command run before the game starts / after it exits (local only, entered by the player).
    pub pre_launch: String,
    pub post_exit: String,
    /// Look in the library: hue (0–359) and a character/emoji instead of the first letter; group name.
    pub accent: Option<u32>,
    pub emoji: String,
    pub group: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub fn read_json<T: for<'de> Deserialize<'de>>(p: &Path) -> Option<T> {
    let parse = |f: &Path| -> Option<T> {
        let text = std::fs::read_to_string(f).ok()?;
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
    };
    if let Some(v) = parse(p) {
        return Some(v);
    }
    // corrupted file (e.g. interrupted write / power failure) → try the copy from the previous save
    let mut b = p.as_os_str().to_owned();
    b.push(".bak");
    let v = parse(Path::new(&b));
    if v.is_some() {
        crate::lwarn!("File {} was corrupted – loaded the backup copy.", p.display());
    }
    v
}

pub fn write_json_atomic<T: Serialize>(p: &Path, v: &T) -> Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    // outside Windows there is no DPAPI: the config (which holds the sealed tokens) is readable by the owner only
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if p.is_file() {
        // previous valid version as a backup copy (only if it can be read as JSON)
        if let Ok(old) = std::fs::read(p) {
            if serde_json::from_slice::<Value>(&old).is_ok() {
                let mut b = p.as_os_str().to_owned();
                b.push(".bak");
                let b = PathBuf::from(b);
                let _ = std::fs::write(&b, old);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
    }
    std::fs::rename(&tmp, p).map_err(|e| Error::msg(format!("Cannot write {}: {e}", p.display())))?;
    Ok(())
}

#[derive(Clone)]
pub struct Store {
    pub paths: std::sync::Arc<Paths>,
}

impl Store {
    pub fn new(paths: std::sync::Arc<Paths>) -> Self {
        Store { paths }
    }

    pub fn load_config(&self) -> Config {
        read_json(&self.paths.config).unwrap_or_default()
    }

    pub fn update_config(&self, f: impl FnOnce(&mut Config)) -> Result<Config> {
        let _g = WRITE_LOCK.lock().unwrap();
        let mut c = self.load_config();
        f(&mut c);
        write_json_atomic(&self.paths.config, &c)?;
        Ok(c)
    }

    pub fn list_instances(&self) -> Vec<Instance> {
        let mut v: Vec<Instance> = std::fs::read_dir(&self.paths.instances)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| read_json::<Instance>(&e.path().join("instance.json")))
            .filter(|i| !i.id.is_empty())
            .collect();
        v.sort_by_key(|i| std::cmp::Reverse(if i.last_played > 0 { i.last_played } else { i.created }));
        v
    }

    pub fn get_instance(&self, id: &str) -> Result<Instance> {
        if id.is_empty() || id.contains(['/', '\\']) || id.contains("..") {
            return Err(Error::msg("Invalid instance identifier."));
        }
        read_json(&self.paths.instance_dir(id).join("instance.json")).ok_or_else(|| Error::msg(format!("Instance not found: {id}")))
    }

    pub fn save_instance(&self, inst: &Instance) -> Result<()> {
        write_json_atomic(&self.paths.instance_dir(&inst.id).join("instance.json"), inst)
    }

    pub fn unique_instance_id(&self, base: &str, suffix: u64) -> String {
        let id = slugify(base);
        if !self.paths.instance_dir(&id).exists() {
            return id;
        }
        let id = format!("{id}-{suffix}");
        let mut cand = id.clone();
        let mut n = 2;
        while self.paths.instance_dir(&cand).exists() {
            cand = format!("{id}-{n}");
            n += 1;
        }
        cand
    }
}

/// Makes a filesystem-safe slug (transliterates Polish diacritics).
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in s.chars() {
        let c = match ch {
            'ą' | 'Ą' => 'a',
            'ć' | 'Ć' => 'c',
            'ę' | 'Ę' => 'e',
            'ł' | 'Ł' => 'l',
            'ń' | 'Ń' => 'n',
            'ó' | 'Ó' => 'o',
            'ś' | 'Ś' => 's',
            'ź' | 'Ź' | 'ż' | 'Ż' => 'z',
            c => c.to_ascii_lowercase(),
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    let t = out.trim_matches('-');
    let t: String = t.chars().take(48).collect();
    let t = t.trim_matches('-').to_string();
    if t.is_empty() {
        "pack".into()
    } else {
        t
    }
}
