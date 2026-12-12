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
    // Only the compact panel is shaped; Analytics is a normal window.
    if in_analytics() {
        return Ok(true);
    }
    #[cfg(target_os = "linux")]
    {
        use gtk::cairo::{RectangleInt, Region};
        use gtk::prelude::WidgetExt;
        let rects: Vec<RectangleInt> = super::rules::rounded_rect_rows(
            x.round() as i32,
            y.round() as i32,
            width.round() as i32,
            height.round() as i32,
            radius.round() as i32,
        )
        .into_iter()
        .map(|(x, y, w, h)| RectangleInt::new(x, y, w, h))
        .collect();
        if rects.is_empty() {
            return Ok(true);
        }
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.shape_combine_region(Some(&Region::create_rectangles(&rects)));
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (&window, x, y, width, height, radius);
    Ok(true)
}

/// Whether this session's window manager clips the panel to its shape, worked
/// out once from the environment (`rules::shape_honored`) and logged when not.
#[cfg(target_os = "linux")]
fn shape_honored() -> bool {
    static HONORED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HONORED.get_or_init(|| {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let honored = super::rules::shape_honored(wayland, desktop.as_deref());
        if !honored {
            let desktop = desktop.as_deref().unwrap_or("unknown");
            log!("[tokai] {desktop} on Wayland draws XWayland windows unshaped: square panel corners");
        }
        honored
    })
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
