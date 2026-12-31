//! Analytics opens the way it was left (#176): size, place and maximized, kept
//! in `analytics-window.json` in Tokai's config folder. Full screen is not
//! kept, so Tokai never opens covering everything.
//!
//! The window's own events say when it changed, whatever changed it (a drag,
//! the buttons, the window manager). It is read once it has been at rest for a
//! moment: while it maximizes, its size changes before its state does.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, Once};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow};

use super::analytics::{ANALYTICS_MIN_HEIGHT, ANALYTICS_MIN_WIDTH};
use super::rules::{clamp_into, overlap_area, Rect};
use super::{in_analytics, now_unix_ms};

/// How long the window must be at rest before it is read.
const REST_MS: u64 = 500;

/// The window as it was left. The size and place are the ones it has when not
/// maximized, so Restore still has something to go back to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Saved {
    /// Logical pixels.
    pub(super) width: f64,
    pub(super) height: f64,
    /// The top-left corner, physical pixels.
    x: i32,
    y: i32,
    pub(super) maximized: bool,
}

/// Where Analytics opens: its size in logical pixels and, unless it should be
/// centered, its top-left corner in physical pixels.
#[derive(Debug, PartialEq)]
pub(super) struct Opening {
    pub(super) size: (f64, f64),
    pub(super) corner: Option<(i32, i32)>,
}

static SAVED: Mutex<Option<Saved>> = Mutex::new(None);
static LOAD: Once = Once::new();
/// Changes are not the user's: Analytics is closed or on its way out.
static PAUSED: AtomicBool = AtomicBool::new(true);
static LAST_CHANGE_MS: AtomicU64 = AtomicU64::new(0);
static WAITING: AtomicBool = AtomicBool::new(false);

fn lock() -> std::sync::MutexGuard<'static, Option<Saved>> {
    SAVED.lock().unwrap_or_else(|p| p.into_inner())
}

fn path() -> Option<std::path::PathBuf> {
    crate::providers::paths::config().map(|dir| dir.join("tokai").join("analytics-window.json"))
}

/// A size Analytics can have; the panel's, or a damaged file's, is none.
fn usable(saved: &Saved) -> bool {
    // A pixel of slack: scaled sizes round.
    saved.width >= ANALYTICS_MIN_WIDTH - 1.0 && saved.height >= ANALYTICS_MIN_HEIGHT - 1.0
}

/// How Analytics was left, read from disk once. None before its first use.
pub(super) fn saved() -> Option<Saved> {
    LOAD.call_once(|| {
        *lock() = path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
            .filter(usable);
    });
    *lock()
}

/// Fits what was saved to the screens there are now (usable area and scale of
/// each): on the screen that holds most of it, no bigger than that screen and
/// wholly inside it. That screen gone: the size, centered on the first screen.
pub(super) fn opening(saved: &Saved, screens: &[(Rect, f64)]) -> Opening {
    let px = |logical: f64, scale: f64| (logical * scale).round() as u32;
    let home = screens
        .iter()
        .map(|&(area, scale)| {
            let (w, h) = (px(saved.width, scale), px(saved.height, scale));
            (overlap_area((saved.x, saved.y, w, h), area), area, scale)
        })
        .filter(|&(shared, ..)| shared > 0)
        .max_by_key(|&(shared, ..)| shared)
        .map(|(_, area, scale)| (area, scale));
    let Some((area, scale)) = home.or_else(|| screens.first().copied()) else {
        return Opening {
            size: (saved.width, saved.height),
            corner: None,
        };
    };
    let fit = |len: f64, min: f64, span: u32| len.min(f64::from(span) / scale.max(0.1)).max(min);
    let size = (
        fit(saved.width, ANALYTICS_MIN_WIDTH, area.2),
        fit(saved.height, ANALYTICS_MIN_HEIGHT, area.3),
    );
    let corner = home.map(|_| {
        (
            clamp_into(saved.x, px(size.0, scale), area.0, area.2),
            clamp_into(saved.y, px(size.1, scale), area.1, area.3),
        )
    });
    Opening { size, corner }
}

/// Analytics is open: from here on its changes are the user's.
pub(super) fn resume() {
    PAUSED.store(false, Ordering::SeqCst);
}

/// Back to panel: keep Analytics as it is now, before the page leaves full
/// screen and maximize to shrink the window into the panel.
pub(crate) fn leave_analytics(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        read(&window);
    }
    PAUSED.store(true, Ordering::SeqCst);
}

/// The window moved or changed size: read it once it is at rest.
pub(crate) fn window_changed(app: &AppHandle) {
    if PAUSED.load(Ordering::SeqCst) || !in_analytics() {
        return;
    }
    LAST_CHANGE_MS.store(now_unix_ms(), Ordering::SeqCst);
    if WAITING.swap(true, Ordering::SeqCst) {
        return; // one thread waits for all of a drag's events
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let rested = now_unix_ms().saturating_sub(LAST_CHANGE_MS.load(Ordering::SeqCst));
            if rested >= REST_MS {
                break;
            }
            std::thread::sleep(Duration::from_millis(REST_MS - rested));
        }
        WAITING.store(false, Ordering::SeqCst);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = handle.get_webview_window("main") {
                read(&window);
            }
        });
    });
}

/// Reads the window and saves it if it differs from what was saved.
fn read(window: &WebviewWindow) {
    if PAUSED.load(Ordering::SeqCst) || !in_analytics() {
        return;
    }
    let is = |state: tauri::Result<bool>| state.unwrap_or(false);
    // Hidden or minimized, Windows reports a place off every screen.
    if is(window.is_fullscreen()) || is(window.is_minimized()) || !is(window.is_visible()) {
        return;
    }
    let before = saved();
    let now = if is(window.is_maximized()) {
        before.map(|s| Saved {
            maximized: true,
            ..s
        })
    } else {
        normal(window).filter(usable)
    };
    if now.is_none() || now == before {
        return;
    }
    *lock() = now;
    let written = serde_json::to_vec(&now)
        .map_err(|e| e.to_string())
        .and_then(|bytes| {
            let path = path().ok_or("no folder for Tokai's files")?;
            crate::providers::paths::write_private(&path, &bytes)
        });
    if let Err(err) = written {
        log!("[tokai] the Analytics window's size was not saved: {err}");
    }
}

/// The window's size and place while it is neither maximized nor full screen.
fn normal(window: &WebviewWindow) -> Option<Saved> {
    let scale = window.scale_factor().ok()?;
    let size = window.inner_size().ok()?.to_logical::<f64>(scale);
    let corner = window.outer_position().ok()?;
    Some(Saved {
        width: size.width.round(),
        height: size.height.round(),
        x: corner.x,
        y: corner.y,
        maximized: false,
    })
}

#[cfg(test)]
mod tests {
    use super::{opening, usable, Opening, Saved};

    const LEFT: ((i32, i32, u32, u32), f64) = ((0, 32, 1920, 1048), 1.0);
    const RIGHT: ((i32, i32, u32, u32), f64) = ((1920, 0, 2560, 1440), 1.0);

    fn left_at(x: i32, y: i32, width: f64, height: f64) -> Saved {
        Saved {
            width,
            height,
            x,
            y,
            maximized: false,
        }
    }

    #[test]
    fn opens_where_it_was_left() {
        let saved = left_at(2000, 100, 1600.0, 1000.0);
        assert_eq!(
            opening(&saved, &[LEFT, RIGHT]),
            Opening {
                size: (1600.0, 1000.0),
                corner: Some((2000, 100))
            }
        );
    }

    #[test]
    fn a_missing_monitor_keeps_the_size_and_centers() {
        let saved = left_at(2000, 100, 1600.0, 1000.0);
        assert_eq!(
            opening(&saved, &[LEFT]),
            Opening {
                size: (1600.0, 1000.0),
                corner: None
            }
        );
        // Bigger than the monitor that is left: cut to fit it.
        let saved = left_at(2000, 100, 2400.0, 1300.0);
        assert_eq!(opening(&saved, &[LEFT]).size, (1920.0, 1048.0));
    }

    #[test]
    fn a_window_partly_off_screen_comes_back_inside() {
        let saved = left_at(1500, 900, 1120.0, 760.0);
        assert_eq!(opening(&saved, &[LEFT]).corner, Some((800, 320)));
        // Under the top bar: below it, so its own top bar can be reached.
        let saved = left_at(100, 0, 1120.0, 760.0);
        assert_eq!(opening(&saved, &[LEFT]).corner, Some((100, 32)));
    }

    #[test]
    fn sizes_follow_the_monitor_scale() {
        // 1120x760 at 200% takes 2240x1520 pixels.
        let hidpi = ((0, 0, 3840, 2160), 2.0);
        let saved = left_at(3000, 1000, 1120.0, 760.0);
        assert_eq!(
            opening(&saved, &[hidpi]),
            Opening {
                size: (1120.0, 760.0),
                corner: Some((1600, 640))
            }
        );
    }

    #[test]
    fn never_smaller_than_analytics_can_be() {
        let tiny = ((0, 0, 640, 400), 1.0);
        let saved = left_at(0, 0, 1120.0, 760.0);
        assert_eq!(opening(&saved, &[tiny]).size, (720.0, 480.0));
        assert_eq!(opening(&saved, &[tiny]).corner, Some((0, 0)));
    }

    #[test]
    fn a_panel_size_or_a_damaged_file_is_not_an_analytics_window() {
        assert!(usable(&left_at(0, 0, 1120.0, 760.0)));
        assert!(!usable(&left_at(0, 0, 384.0, 640.0)));
        assert!(!usable(&left_at(0, 0, f64::NAN, 760.0)));
        assert!(serde_json::from_str::<Saved>("{\"width\":1120}").is_err());
    }
}
