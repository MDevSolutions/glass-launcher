//! Wspólny silnik weryfikacji i pobierania plików: sprawdza istnienie, rozmiar i SHA1,
//! pobiera brakujące i naprawia uszkodzone. Wynik weryfikacji jest cache'owany (rozmiar + czas modyfikacji),
//! więc kolejne starty nie liczą ponownie sum kontrolnych plików, które się nie zmieniły.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use futures_util::stream::StreamExt;

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::net::{pool, sha1_file, DlOpts};
use crate::{ldebug, linfo, lwarn};

#[derive(Clone, Debug)]
pub struct FileSpec {
    pub path: PathBuf,
    pub urls: Vec<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Tylko istnienie i rozmiar.
    Fast,
    /// Istnienie, rozmiar i SHA1.
    Verify,
}

#[derive(Debug, Clone)]
pub struct FileFail {
    pub name: String,
    pub path: PathBuf,
    pub reason: String,
    pub urls: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct SyncStats {
    pub total: usize,
    pub ok: usize,
    pub downloaded: usize,
    pub repaired: usize,
    pub failed: Vec<FileFail>,
    /// Brakujące/uszkodzone pliki bez adresu do pobrania (np. generowane przez instalator loadera).
    pub no_source: Vec<PathBuf>,
}

impl SyncStats {
    pub fn merge(&mut self, o: SyncStats) {
        self.total += o.total;
        self.ok += o.ok;
        self.downloaded += o.downloaded;
        self.repaired += o.repaired;
        self.failed.extend(o.failed);
        self.no_source.extend(o.no_source);
    }
}

struct Entry {
    size: u64,
    mtime: i64,
    sha1: String,
}

pub struct Verifier {
    file: PathBuf,
    base: PathBuf,
    map: Mutex<HashMap<String, Entry>>,
    dirty: Mutex<bool>,
}

fn mtime_ms(md: &std::fs::Metadata) -> i64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Verifier {
    pub fn load(file: PathBuf, base: PathBuf) -> Arc<Self> {
        let mut map = HashMap::new();
        if let Ok(text) = std::fs::read_to_string(&file) {
            if let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(&text) {
                for (k, v) in o {
                    if let (Some(size), Some(mtime), Some(sha1)) = (v[0].as_u64(), v[1].as_i64(), v[2].as_str()) {
                        map.insert(k, Entry { size, mtime, sha1: sha1.to_string() });
                    }
                }
            }
        }
        Arc::new(Verifier { file, base, map: Mutex::new(map), dirty: Mutex::new(false) })
    }

    fn key(&self, p: &Path) -> String {
        p.strip_prefix(&self.base).unwrap_or(p).to_string_lossy().replace('\\', "/")
    }

    fn known_good(&self, p: &Path, size: u64, mtime: i64, sha1: &str) -> bool {
        self.map.lock().unwrap().get(&self.key(p)).map(|e| e.size == size && e.mtime == mtime && e.sha1.eq_ignore_ascii_case(sha1)).unwrap_or(false)
    }

    pub fn mark(&self, p: &Path, sha1: &str) {
        if let Ok(md) = std::fs::metadata(p) {
            self.map.lock().unwrap().insert(self.key(p), Entry { size: md.len(), mtime: mtime_ms(&md), sha1: sha1.to_string() });
            *self.dirty.lock().unwrap() = true;
        }
    }

    pub fn forget(&self, p: &Path) {
        self.map.lock().unwrap().remove(&self.key(p));
        *self.dirty.lock().unwrap() = true;
    }

    pub fn save(&self) {
        let mut d = self.dirty.lock().unwrap();
        if !*d {
            return;
        }
        let map = self.map.lock().unwrap();
        let obj: serde_json::Map<String, serde_json::Value> = map.iter().map(|(k, e)| (k.clone(), serde_json::json!([e.size, e.mtime, e.sha1]))).collect();
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::write(&self.file, serde_json::to_vec(&obj).unwrap_or_default()).is_ok() {
            *d = false;
        }
    }
}

#[derive(Debug)]
enum Status {
    Ok,
    Missing,
    Corrupt(String),
}

fn check_file(v: &Verifier, spec: &FileSpec, mode: Mode) -> Status {
    let md = match std::fs::metadata(&spec.path) {
        Ok(m) => m,
        Err(_) => return Status::Missing,
    };
    if !md.is_file() {
        return Status::Corrupt("to nie jest plik".into());
    }
    let len = md.len();
    if len == 0 {
        return Status::Corrupt("pusty plik".into());
    }
    if let Some(sz) = spec.size {
        if sz != len {
            return Status::Corrupt(format!("zły rozmiar ({len} B zamiast {sz} B)"));
        }
    }
    if mode == Mode::Verify {
        if let Some(h) = &spec.sha1 {
            let mt = mtime_ms(&md);
            if !v.known_good(&spec.path, len, mt, h) {
                match sha1_file(&spec.path) {
                    Ok(got) if got.eq_ignore_ascii_case(h) => v.mark(&spec.path, h),
                    Ok(got) => return Status::Corrupt(format!("zła suma SHA1 ({got} zamiast {h})")),
                    Err(e) => return Status::Corrupt(format!("nie można odczytać: {e}")),
                }
            }
        }
    }
    Status::Ok
}

fn short_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.display().to_string())
}

/// Sprawdza listę plików i pobiera/naprawia te, które są brakujące lub uszkodzone.
/// `fail_fast`: pierwszy nieudany plik przerywa całość (biblioteki, zasoby); inaczej błędy trafiają do `failed` (mody).
pub async fn sync_files(ctx: &Ctx, v: &Arc<Verifier>, specs: Vec<FileSpec>, mode: Mode, label: &str, fail_fast: bool, conc: usize) -> Result<SyncStats> {
    let total = specs.len();
    let mut stats = SyncStats { total, ..Default::default() };
    if total == 0 {
        return Ok(stats);
    }
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let checked = Arc::new(AtomicUsize::new(0));
    let verb = if mode == Mode::Verify { "Weryfikacja" } else { "Sprawdzanie" };

    // 1. sprawdzenie
    let results: Vec<(FileSpec, Status)> = futures_util::stream::iter(specs)
        .map(|s| {
            let v = v.clone();
            let checked = checked.clone();
            let ctx = ctx.clone();
            let label = label.to_string();
            async move {
                let s2 = s.clone();
                let st = tokio::task::spawn_blocking(move || check_file(&v, &s2, mode)).await.unwrap_or(Status::Corrupt("błąd wątku".into()));
                let n = checked.fetch_add(1, Ordering::Relaxed) + 1;
                if n % 16 == 0 || n == total {
                    ctx.report(0.3 * n as f64 / total as f64, &format!("{verb}: {label} {n}/{total}"));
                }
                (s, st)
            }
        })
        .buffer_unordered(cpus * 2)
        .collect()
        .await;
    ctx.check()?;

    let mut todo: Vec<(FileSpec, bool, String)> = Vec::new(); // (spec, existed, powód)
    let mut missing = 0usize;
    let mut corrupt = 0usize;
    for (s, st) in results {
        match st {
            Status::Ok => stats.ok += 1,
            Status::Missing => {
                missing += 1;
                todo.push((s, false, "brak pliku".into()));
            }
            Status::Corrupt(why) => {
                corrupt += 1;
                lwarn!("Uszkodzony plik: {} – {}", s.path.display(), why);
                v.forget(&s.path);
                todo.push((s, true, why));
            }
        }
    }
    if mode == Mode::Verify {
        linfo!("{label}: sprawdzono {total} plików – poprawnych {}, brakuje {missing}, uszkodzonych {corrupt}.", stats.ok);
    } else {
        ldebug!("{label}: {total} plików – poprawnych {}, do pobrania {}.", stats.ok, todo.len());
    }
    if todo.is_empty() {
        ctx.report(1.0, &format!("{label} gotowe"));
        return Ok(stats);
    }

    // 2. pobieranie
    let (downloadable, no_src): (Vec<_>, Vec<_>) = todo.into_iter().partition(|(s, _, _)| !s.urls.is_empty());
    for (s, _, _) in no_src {
        stats.no_source.push(s.path);
    }
    let n = downloadable.len();
    linfo!("{label}: do pobrania/naprawy {n} plików.");
    let done = Arc::new(AtomicUsize::new(0));
    let out = Arc::new(Mutex::new(SyncStats::default()));
    let res = pool(ctx, downloadable, conc, |(spec, existed, why)| {
        let done = done.clone();
        let out = out.clone();
        let v = v.clone();
        let ctx = ctx.clone();
        let label = label.to_string();
        async move {
            let opts = DlOpts { sha1: spec.sha1.clone(), size: spec.size, retries: 2, on_progress: None };
            let r = ctx.http.download_any(&ctx, &spec.urls, &spec.path, &opts).await;
            let n_done = done.fetch_add(1, Ordering::Relaxed) + 1;
            ctx.report(0.3 + 0.7 * n_done as f64 / n as f64, &format!("Pobieranie: {label} {n_done}/{n} ({})", short_name(&spec.path)));
            match r {
                Ok(d) => {
                    v.mark(&spec.path, &d.sha1);
                    let mut o = out.lock().unwrap();
                    if existed {
                        o.repaired += 1;
                    } else {
                        o.downloaded += 1;
                    }
                    Ok(())
                }
                Err(Error::Cancelled) => Err(Error::Cancelled),
                Err(e) => {
                    if fail_fast {
                        return Err(Error::msg(format!("Nie udało się pobrać {} ({}): {}", short_name(&spec.path), why, e)));
                    }
                    crate::lerror!("✗ Nie udało się pobrać: {} ({})  |  {}", short_name(&spec.path), why, e.detail());
                    out.lock().unwrap().failed.push(FileFail { name: short_name(&spec.path), path: spec.path.clone(), reason: e.to_string(), urls: spec.urls.clone() });
                    Ok(())
                }
            }
        }
    })
    .await;
    v.save();
    res?;
    let o = out.lock().unwrap().clone();
    stats.downloaded += o.downloaded;
    stats.repaired += o.repaired;
    stats.failed.extend(o.failed);
    ctx.report(1.0, &format!("{label} gotowe"));
    Ok(stats)
}
