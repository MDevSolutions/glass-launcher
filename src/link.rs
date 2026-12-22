//! `glass://` links and the single-instance channel.
//!
//! A link only ever opens a screen of the launcher: any web page can trigger one, so links never start games, install
//! anything or change settings, and everything that is not on the list below is ignored.
//! `glass://library`, `discover`, `saves`, `servers`, `settings`, `console`, `instance/<id>` and `github` (open the cloud
//! saves screen and check right away whether the GitHub sign-in was approved).
use std::path::Path;

pub const SCHEME: &str = "glass";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Just bring the window to the front.
    Focus,
    Library,
    Discover,
    Saves,
    Servers,
    Settings,
    Console,
    Instance(String),
    Github,
}

pub fn parse(url: &str) -> Option<Target> {
    let url = url.trim();
    let (scheme, rest) = url.split_once(':')?;
    if !scheme.eq_ignore_ascii_case(SCHEME) || url.len() > 300 {
        return None;
    }
    let path = rest.split(['?', '#']).next().unwrap_or("").trim_matches('/');
    let (head, tail) = path.split_once('/').unwrap_or((path, ""));
    let target = match head.to_ascii_lowercase().as_str() {
        "" | "open" => Target::Focus,
        "library" => Target::Library,
        "discover" => Target::Discover,
        "saves" => Target::Saves,
        "servers" => Target::Servers,
        "settings" => Target::Settings,
        "console" => Target::Console,
        "github" => Target::Github,
        "instance" if !tail.is_empty() && !tail.starts_with('.') && tail.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) => return Some(Target::Instance(tail.to_string())),
        _ => return None,
    };
    tail.is_empty().then_some(target)
}

/// The link passed by Windows (`GlassLauncher.exe --url "glass://…"`). It only counts as the FIRST argument, and the caller
/// must then ignore all others: a crafted link could otherwise smuggle in further command-line switches.
pub fn from_args(args: &[String]) -> Option<String> {
    (args.get(1).map(String::as_str) == Some("--url")).then(|| args.get(2).cloned().unwrap_or_default())
}

#[cfg(windows)]
fn pipe_name(data: &Path) -> String {
    use sha1::{Digest, Sha1};
    let p = std::fs::canonicalize(data).unwrap_or_else(|_| data.to_path_buf());
    let h = Sha1::digest(p.to_string_lossy().to_lowercase().as_bytes());
    format!(r"\\.\pipe\GlassLauncher-{}", &crate::net::hex(&h)[..20])
}

/// Hands `msg` over to the launcher already running from this data folder. False = nobody answered.
#[cfg(windows)]
pub fn send(data: &Path, msg: &str) -> bool {
    use std::io::Write;
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
    for _ in 0..20 {
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(pipe_name(data)) {
            // this process was just started by the user, so it may pass on the right to come to the front
            unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            return f.write_all(msg.as_bytes()).is_ok();
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}

/// Receives messages from later launcher starts. Runs until the process ends.
#[cfg(windows)]
pub async fn listen(data: std::path::PathBuf, on: impl Fn(Target) + Send + 'static) -> std::io::Result<()> {
    use tokio::io::AsyncReadExt;
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = pipe_name(&data);
    let mut server = ServerOptions::new().first_pipe_instance(true).access_outbound(false).create(&name)?;
    loop {
        server.connect().await?;
        let mut client = std::mem::replace(&mut server, ServerOptions::new().access_outbound(false).create(&name)?);
        let mut buf = Vec::new();
        let read = async { (&mut client).take(512).read_to_end(&mut buf).await };
        // a broken pipe is what a finished writer looks like; whatever arrived before it is complete
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), read).await;
        // an unknown link still means that the user wants to see the launcher
        if let Some(t) = std::str::from_utf8(&buf).ok().filter(|m| !m.is_empty()).map(|m| parse(m).unwrap_or(Target::Focus)) {
            on(t);
        }
    }
}

#[cfg(not(windows))]
pub fn send(_data: &Path, _msg: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_links() {
        assert_eq!(parse("glass://"), Some(Target::Focus));
        assert_eq!(parse("GLASS://Saves/"), Some(Target::Saves));
        assert_eq!(parse("glass:settings?x=1"), Some(Target::Settings));
        assert_eq!(parse("glass://github"), Some(Target::Github));
        assert_eq!(parse("glass://instance/my-pack_1.2"), Some(Target::Instance("my-pack_1.2".into())));
    }

    #[test]
    fn everything_else_is_ignored() {
        for bad in ["", "http://library", "glass://run", "glass://instance/", "glass://instance/../x", "glass://instance/..", "glass://instance/a b", "glass://library/x", "glass://instance/a%20b"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(parse(&format!("glass://instance/{}", "a".repeat(400))), None);
    }

    #[test]
    fn link_must_be_the_first_argument() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(from_args(&a(&["x.exe", "--url", "glass://saves", "--uninstall"])).as_deref(), Some("glass://saves"));
        assert_eq!(from_args(&a(&["x.exe", "--uninstall", "--url", "glass://saves"])), None);
    }

    #[cfg(windows)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn second_start_reaches_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(listen(dir.path().to_path_buf(), move |t| {
            let _ = tx.send(t);
        }));
        for (url, want) in [("glass://saves", Target::Saves), ("glass://", Target::Focus), ("glass://from-the-future", Target::Focus)] {
            let d = dir.path().to_path_buf();
            assert!(tokio::task::spawn_blocking(move || send(&d, url)).await.unwrap());
            assert_eq!(tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await.unwrap(), Some(want));
        }
    }
}
