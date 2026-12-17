//! Kontekst zadania: anulowanie, postęp (z podzakresami), ścieżki, klient HTTP i adresy usług.
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

use crate::error::{Error, Result};
use crate::net::{Endpoints, Http};
use crate::paths::Paths;

#[derive(Clone)]
pub struct Progress {
    f: Arc<dyn Fn(f64, &str) + Send + Sync>,
    a: f64,
    b: f64,
}

impl Progress {
    pub fn new(f: impl Fn(f64, &str) + Send + Sync + 'static) -> Self {
        Progress { f: Arc::new(f), a: 0.0, b: 1.0 }
    }
    pub fn noop() -> Self {
        Self::new(|_, _| {})
    }
    /// Raportuje postęp 0..1 w obrębie tego podzakresu.
    pub fn report(&self, frac: f64, label: &str) {
        let fr = frac.clamp(0.0, 1.0);
        (self.f)(self.a + (self.b - self.a) * fr, label);
    }
    /// Zmienia tylko opis (bez ruszania paska postępu).
    pub fn label(&self, label: &str) {
        (self.f)(f64::NAN, label);
    }
    /// Podzakres: 0..1 nowego Progress odpowiada a..b tego.
    pub fn sub(&self, a: f64, b: f64) -> Progress {
        Progress { f: self.f.clone(), a: self.a + (self.b - self.a) * a, b: self.a + (self.b - self.a) * b }
    }
}

#[derive(Clone)]
pub struct Ctx {
    pub cancel: CancellationToken,
    pub progress: Progress,
    pub paths: Arc<Paths>,
    pub http: Arc<Http>,
    pub ep: Arc<Endpoints>,
}

impl Ctx {
    pub fn new(paths: Arc<Paths>, http: Arc<Http>, ep: Arc<Endpoints>, progress: Progress, cancel: CancellationToken) -> Self {
        Ctx { cancel, progress, paths, http, ep }
    }
    pub fn sub(&self, a: f64, b: f64) -> Ctx {
        Ctx { progress: self.progress.sub(a, b), ..self.clone() }
    }
    pub fn check(&self) -> Result<()> {
        if self.cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
    pub fn report(&self, frac: f64, label: &str) {
        self.progress.report(frac, label);
    }
    pub fn label(&self, label: &str) {
        self.progress.label(label);
    }
}
