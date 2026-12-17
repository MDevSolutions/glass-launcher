//! Task context: cancellation, progress (with sub-ranges), paths, HTTP client and service endpoints.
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
    /// Reports progress 0..1 within this sub-range.
    pub fn report(&self, frac: f64, label: &str) {
        let fr = frac.clamp(0.0, 1.0);
        (self.f)(self.a + (self.b - self.a) * fr, label);
    }
    /// Updates only the label (leaves the progress bar alone).
    pub fn label(&self, label: &str) {
        (self.f)(f64::NAN, label);
    }
    /// Sub-range: 0..1 of the new Progress maps to a..b of this one.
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
