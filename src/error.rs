//! Shared error type. Messages are written for end users, so they are shown as they are.
use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// The user cancelled the task.
    Cancelled,
    /// The server answered with a non-2xx HTTP status.
    Http { status: u16, url: String, body: String },
    /// Network error (DNS, timeout, certificate…). `msg` is human-readable, `detail` holds the chain of causes.
    Net { msg: String, detail: String },
    Msg(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn msg(s: impl Into<String>) -> Self {
        Error::Msg(s.into())
    }
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Error::Cancelled)
    }
    /// Full technical text for the log.
    pub fn detail(&self) -> String {
        match self {
            Error::Net { msg, detail } => format!("{msg}  |  {detail}"),
            Error::Http { status, url, body } => format!("HTTP {status} {url}  body: {}", body.chars().take(300).collect::<String>()),
            other => other.to_string(),
        }
    }
}

pub fn host_of(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or(url).to_string()
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Cancelled => write!(f, "Cancelled."),
            Error::Http { status, url, .. } => write!(f, "Server {} responded with HTTP error {}", host_of(url), status),
            Error::Net { msg, .. } => write!(f, "{msg}"),
            Error::Msg(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

/// "a ← b ← c": the whole chain of causes (shows the real reason instead of just "error sending request").
pub fn chain(e: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![e.to_string()];
    let mut cur = e.source();
    while let Some(c) = cur {
        parts.push(c.to_string());
        cur = c.source();
    }
    parts.join("  ←  ")
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Msg(format!("File operation failed: {e}"))
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Msg(format!("Invalid JSON: {e}"))
    }
}
impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Msg(format!("Invalid ZIP archive: {e}"))
    }
}
impl From<tokio::task::JoinError> for Error {
    fn from(e: tokio::task::JoinError) -> Self {
        Error::Msg(format!("Background task aborted: {e}"))
    }
}

pub trait Ctx2<T> {
    fn ctx(self, what: &str) -> Result<T>;
}
impl<T, E: fmt::Display> Ctx2<T> for std::result::Result<T, E> {
    fn ctx(self, what: &str) -> Result<T> {
        self.map_err(|e| Error::Msg(format!("{what}: {e}")))
    }
}
