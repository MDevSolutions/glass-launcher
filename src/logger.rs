//! Centralny dziennik. Wszystko trafia do data/logs/launcher.log; do Konsoli w UI idą INFO/WARN/ERROR
//! (a DEBUG tylko po włączeniu "Szczegółowego logowania").
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

type Sink = Arc<dyn Fn(&str) + Send + Sync>;

struct Logger {
    file: Mutex<Option<File>>,
    path: Mutex<PathBuf>,
    ring: Mutex<VecDeque<String>>,
    sink: Mutex<Option<Sink>>,
    ui_debug: AtomicBool,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

fn lg() -> &'static Logger {
    LOGGER.get_or_init(|| Logger {
        file: Mutex::new(None),
        path: Mutex::new(PathBuf::new()),
        ring: Mutex::new(VecDeque::new()),
        sink: Mutex::new(None),
        ui_debug: AtomicBool::new(false),
    })
}

pub fn init(path: &Path) {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > 5_000_000 {
            let _ = std::fs::rename(path, path.with_extension("log.old"));
        }
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let f = OpenOptions::new().create(true).append(true).open(path).ok();
    *lg().file.lock().unwrap() = f;
    *lg().path.lock().unwrap() = path.to_path_buf();
}

pub fn file_path() -> PathBuf {
    lg().path.lock().unwrap().clone()
}
pub fn set_sink(f: Sink) {
    *lg().sink.lock().unwrap() = Some(f);
}
pub fn set_ui_debug(v: bool) {
    lg().ui_debug.store(v, Ordering::Relaxed);
}
pub fn recent(n: usize) -> Vec<String> {
    let ring = lg().ring.lock().unwrap();
    let skip = ring.len().saturating_sub(n);
    ring.iter().skip(skip).cloned().collect()
}

pub fn log(level: Level, msg: &str) {
    let tag = match level {
        Level::Debug => "DEBUG",
        Level::Info => "INFO ",
        Level::Warn => "WARN ",
        Level::Error => "ERROR",
    };
    let now = chrono::Local::now();
    let line = format!("{} {} {}", now.format("%H:%M:%S"), tag, msg);
    if let Some(f) = lg().file.lock().unwrap().as_mut() {
        let _ = writeln!(f, "{} {} {}", now.format("%Y-%m-%dT%H:%M:%S%.3f"), tag, msg);
    }
    if level == Level::Debug && !lg().ui_debug.load(Ordering::Relaxed) {
        return;
    }
    {
        let mut ring = lg().ring.lock().unwrap();
        ring.push_back(line.clone());
        while ring.len() > 3000 {
            ring.pop_front();
        }
    }
    let sink = lg().sink.lock().unwrap().clone();
    if let Some(s) = sink {
        s(&line);
    }
}

pub fn error_err(msg: &str, e: &crate::error::Error) {
    log(Level::Error, &format!("{msg}  |  {}", e.detail()));
}
pub fn warn_err(msg: &str, e: &crate::error::Error) {
    log(Level::Warn, &format!("{msg}  |  {}", e.detail()));
}

#[macro_export]
macro_rules! ldebug { ($($a:tt)*) => { $crate::logger::log($crate::logger::Level::Debug, &format!($($a)*)) } }
#[macro_export]
macro_rules! linfo { ($($a:tt)*) => { $crate::logger::log($crate::logger::Level::Info, &format!($($a)*)) } }
#[macro_export]
macro_rules! lwarn { ($($a:tt)*) => { $crate::logger::log($crate::logger::Level::Warn, &format!($($a)*)) } }
#[macro_export]
macro_rules! lerror { ($($a:tt)*) => { $crate::logger::log($crate::logger::Level::Error, &format!($($a)*)) } }
