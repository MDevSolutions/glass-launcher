//! Windows integration of the frameless window: native dragging, resizing and snapping, rounded corners, raising.
//!
//! The title bar is reported to Windows as a real caption (`WM_NCHITTEST`), so moving, Aero Snap, double-click to
//! maximise and the system menu are handled by the system. egui's own `StartDrag` is silently ignored whenever winit
//! believes the window has no keyboard focus, which made the window impossible to grab.
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static MAIN: AtomicIsize = AtomicIsize::new(0);
/// Physical pixels per egui point (f32 bits), refreshed every frame.
static SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000);

const RESIZABLE: usize = 1 << 31;

/// `buttons_w`: width (points) at the right end of the title bar that stays clickable.
pub fn attach(window: &impl HasWindowHandle, buttons_w: u32, resizable: bool) {
    let Ok(h) = window.window_handle() else { return };
    let RawWindowHandle::Win32(h) = h.as_raw() else { return };
    let hwnd = h.hwnd.get();
    MAIN.store(hwnd, Relaxed);
    let data = buttons_w as usize | if resizable { RESIZABLE } else { 0 };
    let set = |attr: u32, v: u32| unsafe {
        DwmSetWindowAttribute(hwnd as HWND, attr, (&v as *const u32).cast(), 4);
    };
    // SAFETY: called on the thread that owns this live window; the callback only uses its arguments and atomics.
    unsafe { SetWindowSubclass(hwnd as HWND, Some(subclass), 1, data) };
    set(20, 1); // DWMWA_USE_IMMERSIVE_DARK_MODE
    set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = round (ignored before Windows 11)
    set(34, 0x0050_3A34); // DWMWA_BORDER_COLOR (0x00BBGGRR)
}

pub fn set_scale(ppp: f32) {
    SCALE.store(ppp.to_bits(), Relaxed);
}

/// Which part of a window a point (in points, relative to the client area) belongs to.
fn hit(x: f32, y: f32, w: f32, h: f32, buttons_w: f32, resizable: bool) -> u32 {
    const EDGE: f32 = 5.0;
    const CORNER: f32 = 12.0;
    if resizable {
        let (l, r, t, b) = (x, w - x, y, h - y);
        if l.min(r).min(t).min(b) < EDGE {
            return match (l < CORNER, r < CORNER, t < CORNER, b < CORNER) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT,
                (_, true, ..) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                _ => HTBOTTOM,
            };
        }
    }
    if y < super::widgets::TITLE_H && x < w - buttons_w {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, data: usize) -> LRESULT {
    let def = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    if msg != WM_NCHITTEST || def != HTCLIENT as LRESULT {
        return def;
    }
    let mut pt = POINT { x: (lp & 0xffff) as u16 as i16 as i32, y: ((lp >> 16) & 0xffff) as u16 as i16 as i32 };
    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let zoomed = unsafe {
        ScreenToClient(hwnd, &mut pt);
        GetClientRect(hwnd, &mut rc);
        IsZoomed(hwnd) != 0
    };
    let s = f32::from_bits(SCALE.load(Relaxed)).max(0.1);
    hit(pt.x as f32 / s, pt.y as f32 / s, rc.right as f32 / s, rc.bottom as f32 / s, (data & !RESIZABLE) as f32, data & RESIZABLE != 0 && !zoomed) as LRESULT
}

/// The launcher window (0 = none yet), as the owner of system dialogs.
pub fn handle() -> isize {
    MAIN.load(Relaxed) as isize
}

pub fn minimize() {
    let h = MAIN.load(Relaxed);
    if h != 0 {
        unsafe { ShowWindowAsync(h as HWND, SW_MINIMIZE) };
    }
}

/// Brings the window to the front (restoring it when minimised). Works from any thread, also while nothing is painted.
pub fn raise() {
    let h = MAIN.load(Relaxed);
    if h != 0 {
        unsafe {
            if IsIconic(h as HWND) != 0 {
                ShowWindowAsync(h as HWND, SW_RESTORE);
            }
            SetForegroundWindow(h as HWND);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_bar_is_a_caption_and_buttons_are_not() {
        let at = |x, y| hit(x, y, 1200.0, 780.0, 144.0, true);
        assert_eq!(at(400.0, 20.0), HTCAPTION);
        assert_eq!(at(1100.0, 20.0), HTCLIENT, "window buttons stay clickable");
        assert_eq!(at(400.0, 60.0), HTCLIENT);
    }

    #[test]
    fn edges_resize_only_when_allowed() {
        let at = |x, y| hit(x, y, 1200.0, 780.0, 144.0, true);
        assert_eq!((at(1.0, 1.0), at(1199.0, 1.0), at(1.0, 779.0), at(1199.0, 779.0)), (HTTOPLEFT, HTTOPRIGHT, HTBOTTOMLEFT, HTBOTTOMRIGHT));
        assert_eq!((at(1.0, 300.0), at(1199.0, 300.0), at(500.0, 1.0), at(500.0, 779.0)), (HTLEFT, HTRIGHT, HTTOP, HTBOTTOM));
        assert_eq!(hit(500.0, 1.0, 1200.0, 780.0, 144.0, false), HTCAPTION, "a maximised window is grabbed from the very top");
    }
}
