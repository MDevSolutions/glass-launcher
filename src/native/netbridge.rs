//! The only web component left: a hidden Chromium (WebView2) view used as the launcher's network adapter.
//! The whole interface is native; this view is 1×1 px, placed outside the visible area, and only runs `ui/net.html`.
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use crate::browser::Bridge;

pub struct Net {
    #[cfg(windows)]
    view: wry::WebView,
    #[cfg(windows)]
    _ctx: wry::WebContext,
    rx: Receiver<String>,
}

impl Net {
    /// Runs the queued scripts (must be called on the UI thread).
    pub fn pump(&self) {
        while let Ok(js) = self.rx.try_recv() {
            #[cfg(windows)]
            {
                let _ = self.view.evaluate_script(&js);
            }
            #[cfg(not(windows))]
            let _ = js;
        }
    }
}

#[cfg(windows)]
pub fn create(cc: &eframe::CreationContext<'_>, paths: &crate::paths::Paths, app: &Arc<crate::app::App>, bridge: Arc<Bridge>, rx: Receiver<String>) -> Option<Net> {
    use wry::{dpi, WebContext, WebViewBuilder, WebViewBuilderExtWindows};
    let mut ctx = WebContext::new(Some(paths.webview.clone()));
    let app2 = app.clone();
    let html = include_str!("../../ui/net.html");
    let built = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_additional_browser_args("--disable-web-security --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection")
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let body = req.body();
            if body.contains("\"t\":\"ready\"") {
                crate::linfo!("Network: Chromium (WebView2) bridge ready – downloads go through the browser network stack.");
                app2.http.set_bridge(Some(bridge.clone()));
            } else {
                bridge.on_message(body);
            }
        })
        .with_html(html)
        .with_bounds(wry::Rect { position: dpi::LogicalPosition::new(-400.0, -400.0).into(), size: dpi::LogicalSize::new(200.0, 120.0).into() })
        .build_as_child(cc);
    match built {
        Ok(view) => Some(Net { view, _ctx: ctx, rx }),
        Err(e) => {
            crate::lwarn!("Could not start the Chromium bridge ({e}) – using the regular network.");
            None
        }
    }
}

#[cfg(not(windows))]
pub fn create(_cc: &eframe::CreationContext<'_>, _paths: &crate::paths::Paths, _app: &Arc<crate::app::App>, _bridge: Arc<Bridge>, rx: Receiver<String>) -> Option<Net> {
    // GLASS_NET=browser is only meaningful with the old web interface on non-Windows systems
    Some(Net { rx })
}
