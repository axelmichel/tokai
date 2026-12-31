//! Commands for how the window looks: round corners and translucency.

use tauri::AppHandle;

use crate::window;

/// Cut the panel window to the panel's rounded rectangle (Linux; see `window::set_panel_shape`).
/// False when the window manager ignores the shape: the panel then draws itself square.
#[tauri::command]
pub(crate) fn set_panel_shape(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
) -> Result<bool, String> {
    window::set_panel_shape(&app, x, y, width, height, radius).map_err(|e| e.to_string())
}

/// Linux: round the Analytics window's outside corners (0: square). None where CSS does it
/// (macOS, Windows), false when the window manager ignores it.
#[tauri::command]
pub(crate) fn set_analytics_corners(app: AppHandle, radius: f64) -> Option<bool> {
    window::set_analytics_corners(&app, radius)
}

/// Translucency on Linux: blend the whole window (see `window::set_window_opacity`).
#[tauri::command]
pub(crate) fn set_window_opacity(app: AppHandle, opacity: f64) -> Result<(), String> {
    window::set_window_opacity(&app, opacity).map_err(|e| e.to_string())
}

/// Readable translucency: how bright the desktop around the window is (see `backdrop`).
/// X11 round trips and window getters wait, so this runs on a blocking worker.
#[tauri::command]
pub(crate) async fn sample_backdrop(app: AppHandle) -> crate::backdrop::Backdrop {
    tauri::async_runtime::spawn_blocking(move || crate::backdrop::sample(&app))
        .await
        .unwrap_or(crate::backdrop::Backdrop::Unknown)
}

/// The page's language, sent at launch and on every change: the tray menus and
/// alerts follow it. Sync, so the menus change on the main thread.
#[tauri::command]
pub(crate) fn set_language(app: AppHandle, language: String) {
    if crate::text::choose(&language) {
        crate::tray::relabel(&app);
    }
}
