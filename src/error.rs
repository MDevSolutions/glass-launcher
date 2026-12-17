//! Wspólny typ błędu. Komunikaty są po polsku, bo trafiają prosto do użytkownika.
use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// Użytkownik anulował zadanie.
    Cancelled,
    /// Serwer odpowiedział kodem HTTP spoza 2xx.
    Http { status: u16, url: String, body: String },
    /// Błąd sieciowy (DNS, timeout, certyfikat…). `msg` jest czytelny, `detail` zawiera łańcuch przyczyn.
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
    /// Pełna, techniczna treść do dziennika.
    pub fn detail(&self) -> String {
        match self {
            Error::Net { msg, detail } => format!("{msg}  |  {detail}"),
            Error::Http { status, url, body } => format!("HTTP {status} {url}  treść: {}", body.chars().take(300).collect::<String>()),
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
            Error::Cancelled => write!(f, "Anulowano."),
            Error::Http { status, url, .. } => write!(f, "Serwer {} odpowiedział błędem HTTP {}", host_of(url), status),
            Error::Net { msg, .. } => write!(f, "{msg}"),
            Error::Msg(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

/// "a ← b ← c": cała lista przyczyn błędu (tak widać prawdziwy powód zamiast samego "error sending request").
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
        Error::Msg(format!("Błąd operacji na pliku: {e}"))
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Msg(format!("Nieprawidłowy JSON: {e}"))
    }
}
impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Msg(format!("Nieprawidłowe archiwum ZIP: {e}"))
    }
}
impl From<tokio::task::JoinError> for Error {
    fn from(e: tokio::task::JoinError) -> Self {
        Error::Msg(format!("Zadanie w tle przerwane: {e}"))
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
