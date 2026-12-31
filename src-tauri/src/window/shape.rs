//! The panel window's outline and translucency on Linux: an X11 shape for round
//! corners and whole-window opacity. macOS and Windows do both with CSS.

use tauri::{AppHandle, Manager, WebviewWindow};

use super::in_analytics;

/// Linux: shape the opaque panel window to the panel's rounded rectangle, so it
/// has round outside corners instead of square ones. A transparent WebKitGTK
/// window would do this with CSS but does not repaint reliably; an X11 shape
/// needs no transparency. macOS and Windows use transparent windows, so CSS
/// already rounds them.
///
/// Returns whether the panel can keep its round corners. False on a Wayland
/// compositor that ignores X11 shapes (Hyprland, Sway, …; `rules::shape_honored`):
/// the window is left unshaped and the panel draws itself square (#93).
pub(crate) fn set_panel_shape(
    app: &AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
) -> tauri::Result<bool> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(true);
    };
    #[cfg(target_os = "linux")]
    if !shape_honored() {
        return Ok(false);
    }
    // Analytics has its own corners (`round_analytics`).
    if in_analytics() {
        return Ok(true);
    }
    #[cfg(target_os = "linux")]
    cut(&window, [x, y, width, height], radius);
    #[cfg(not(target_os = "linux"))]
    let _ = (&window, x, y, width, height, radius);
    Ok(true)
}

/// Cuts the window to a rounded rectangle (x, y, width, height; logical pixels).
#[cfg(target_os = "linux")]
fn cut(window: &WebviewWindow, rect: [f64; 4], radius: f64) {
    use gtk::cairo::{RectangleInt, Region};
    use gtk::prelude::WidgetExt;
    let [x, y, w, h] = rect.map(|v| v.round() as i32);
    let rects: Vec<RectangleInt> =
        super::rules::rounded_rect_rows(x, y, w, h, radius.round() as i32)
            .into_iter()
            .map(|(x, y, w, h)| RectangleInt::new(x, y, w, h))
            .collect();
    if rects.is_empty() {
        return;
    }
    if let Ok(gtk_window) = window.gtk_window() {
        gtk_window.shape_combine_region(Some(&Region::create_rectangles(&rects)));
    }
}

/// The Analytics corner radius the page last asked for, in whole logical
/// pixels; 0 while it fills the screen.
#[cfg(target_os = "linux")]
static ANALYTICS_RADIUS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Linux: round the Analytics window's outside corners, as the panel's are.
/// None on macOS and Windows, where CSS does it in a transparent window; false
/// where the compositor ignores the shape, so the page fills the window square.
pub(crate) fn set_analytics_corners(app: &AppHandle, radius: f64) -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        use std::sync::atomic::Ordering;
        if !shape_honored() {
            return Some(false);
        }
        ANALYTICS_RADIUS.store(radius.clamp(0.0, 100.0).round() as u32, Ordering::SeqCst);
        let window = app.get_webview_window("main")?;
        if let Ok(size) = window.inner_size() {
            round_analytics(&window, size);
        }
        Some(true)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, radius);
        None
    }
}

/// The Analytics window has a new size: cut its corners to it at once, not
/// when the page has caught up, so a growing window is never clipped.
pub(crate) fn round_analytics(window: &WebviewWindow, size: tauri::PhysicalSize<u32>) {
    #[cfg(target_os = "linux")]
    {
        if !in_analytics() || !shape_honored() {
            return;
        }
        let radius = ANALYTICS_RADIUS.load(std::sync::atomic::Ordering::SeqCst);
        if radius == 0 {
            clear_shape(window);
            return;
        }
        let size = size.to_logical::<f64>(window.scale_factor().unwrap_or(1.0));
        cut(
            window,
            [0.0, 0.0, size.width, size.height],
            f64::from(radius),
        );
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (window, size);
}

/// Whether this session's window manager clips the panel to its shape (`rules::compositor`).
#[cfg(target_os = "linux")]
fn shape_honored() -> bool {
    super::session::compositor() == super::rules::Compositor::Full
}

pub(super) fn clear_shape(window: &WebviewWindow) {
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.shape_combine_region(None);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = window;
}

/// Whole-window opacity for the translucency setting on Linux. A transparent
/// WebKitGTK window does not repaint reliably, so Linux keeps an opaque window
/// and asks the window manager to blend all of it (`_NET_WM_WINDOW_OPACITY`,
/// honored by KWin and Mutter). macOS and Windows use a transparent window
/// with see-through CSS backgrounds instead, so this does nothing there.
pub(crate) fn set_window_opacity(app: &AppHandle, opacity: f64) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    let opacity = opacity.clamp(0.3, 1.0);
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.set_opacity(opacity);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (&window, opacity);
    Ok(())
}
