//! Switches the window from the quick panel to Analytics: a normal, resizable
//! window, opened the way it was left (`remember.rs`).

use std::sync::atomic::Ordering;

use tauri::{AppHandle, LogicalSize, Manager};

use super::place::{
    cancel_panel_snap, place_window, remember_spot, schedule_maximize, schedule_reposition, screens,
};
use super::rules::Place;
use super::shape::clear_shape;
use super::{present_window, remember, ANALYTICS, PANEL_DISMISSED};

const ANALYTICS_WIDTH: f64 = 1120.0;
const ANALYTICS_HEIGHT: f64 = 760.0;
pub(super) const ANALYTICS_MIN_WIDTH: f64 = 720.0;
pub(super) const ANALYTICS_MIN_HEIGHT: f64 = 480.0;

pub(crate) fn enter_analytics_mode(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    remember_spot(&window); // before Analytics moves and resizes the window
    ANALYTICS.store(true, Ordering::SeqCst);
    PANEL_DISMISSED.store(false, Ordering::SeqCst);
    cancel_panel_snap();
    clear_shape(&window);
    // fit_panel_height pins a GTK minimum size; drop it or Analytics keeps
    // the panel's height as its minimum.
    #[cfg(target_os = "linux")]
    if let Ok(gtk_window) = window.gtk_window() {
        use gtk::prelude::WidgetExt;
        gtk_window.set_size_request(-1, -1);
    }
    // Analytics is a normal window: it belongs in the taskbar.
    let _ = window.set_skip_taskbar(false);
    window.set_always_on_top(false)?;
    window.set_resizable(true)?;
    let _ = window.set_min_size(Some(LogicalSize::new(
        ANALYTICS_MIN_WIDTH,
        ANALYTICS_MIN_HEIGHT,
    )));
    let _ = window.set_max_size(None::<LogicalSize<f64>>);
    // The way it was left (#176); the first time, the default size, centered.
    let saved = remember::saved();
    let (size, place) = match saved.map(|s| remember::opening(&s, &screens(&window))) {
        Some(open) => {
            let at = |(x, y)| Place::AnalyticsAt { x, y };
            (open.size, open.corner.map_or(Place::Analytics, at))
        }
        None => ((ANALYTICS_WIDTH, ANALYTICS_HEIGHT), Place::Analytics),
    };
    window.set_size(LogicalSize::new(size.0, size.1))?;
    present_window(&window);
    let _ = place_window(&window, place);
    if saved.is_some_and(|s| s.maximized) {
        // Placed first, so it maximizes on its own monitor; placing a
        // maximized window again could undo it.
        schedule_maximize(window);
    } else {
        schedule_reposition(window, place);
    }
    remember::resume();
    Ok(())
}
