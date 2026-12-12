use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, LogicalSize, Manager, WebviewWindow};

mod hypr;
mod place;
mod rules;
mod session;
mod shape;

use place::{
    cancel_panel_snap, panel_cap, panel_place, place_window, remember_spot, schedule_reposition,
};
pub(crate) use place::{panel_dragged, position_bottom_right};
use place::{position_center_monitor, CANCEL_PANEL_SNAP};
use rules::{focus_action, panel_mode_height, show_route, FocusAction, Place, ShowRoute};
pub(crate) use session::panel_visited;
use session::{panel_shown, waiting_for_visit};
use shape::clear_shape;
pub(crate) use shape::{set_panel_shape, set_window_opacity};

const MARGIN_LOGICAL: f64 = 16.0;
const PANEL_WIDTH: f64 = 384.0;
const PANEL_HEIGHT: f64 = 640.0;
const ANALYTICS_WIDTH: f64 = 1120.0;
const ANALYTICS_HEIGHT: f64 = 760.0;
const ANALYTICS_MIN_WIDTH: f64 = 720.0;
const ANALYTICS_MIN_HEIGHT: f64 = 480.0;

/// Our own dismissed flag. GTK/Tauri `is_minimized` / `is_visible` lie on GNOME
/// (minimized windows still report visible + not minimized), which trapped toggle
/// in a permanent hide loop.
static PANEL_DISMISSED: AtomicBool = AtomicBool::new(false);

/// The window shows Analytics (set by `enter_analytics_mode`, cleared by
/// `enter_panel_mode`). Pixel sizes cannot tell: they change with the scale.
static ANALYTICS: AtomicBool = AtomicBool::new(false);

pub(crate) fn in_analytics() -> bool {
    ANALYTICS.load(Ordering::SeqCst)
}

/// When pinned, the panel stays always-on-top and does not auto-hide on focus loss.
static PANEL_PINNED: AtomicBool = AtomicBool::new(false);

/// Ignore focus-loss auto-hide until this unix-ms (map/show can flicker focus).
static IGNORE_BLUR_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// Last height `fit_panel_height` applied (f64 bits; 0 = none yet).
static LAST_FIT_HEIGHT: AtomicU64 = AtomicU64::new(0);

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn arm_blur_grace(ms: u64) {
    IGNORE_BLUR_UNTIL_MS.store(now_unix_ms().saturating_add(ms), Ordering::SeqCst);
}

fn present_window(window: &WebviewWindow) {
    // Order matters on GNOME: unminimize alone often leaves Iconic stuck.
    let _ = window.unminimize();
    let _ = window.show();

    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::{GtkWindowExt, WidgetExt};
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.deiconify();
            gtk_window.set_urgency_hint(true);
            gtk_window.show();
            gtk_window.present();
            if let Some(gdk_win) = WidgetExt::window(&gtk_window) {
                gdk_win.show();
                gdk_win.raise();
                gdk_win.focus(0);
            }
            gtk_window.set_urgency_hint(false);
        }
    }

    let _ = window.set_focus();
    let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
}

/// A login start with a tray: wait there, as if dismissed, without a hint.
pub(crate) fn start_in_tray(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    PANEL_DISMISSED.store(true, Ordering::SeqCst);
    let _ = window.set_skip_taskbar(true);
    let _ = window.hide();
    log!("[tokai] started in the tray");
}

pub(crate) fn show_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    PANEL_DISMISSED.store(false, Ordering::SeqCst);
    panel_shown();
    // Keep current height when already in panel-ish size so content fit is not
    // yanked back to the 640 default on every toggle/show.
    let current_h = window.outer_size().ok().map(|s| s.height).unwrap_or(0);
    let scale = window.scale_factor().unwrap_or(1.0);
    match show_route(in_analytics(), current_h, scale) {
        ShowRoute::Analytics => {
            // Same size, layer and place as when it was hidden. The window
            // manager can map it back on top, so set the layer again after.
            let _ = window.set_skip_taskbar(false);
            let _ = window.set_resizable(true);
            present_window(&window);
            let _ = window.set_always_on_top(false);
            log!("[tokai] show_panel -> analytics");
            return Ok(());
        }
        ShowRoute::ResetPanel => {
            let _ = enter_panel_mode(app);
        }
        ShowRoute::KeepPanel => {
            window.set_resizable(false)?;
            apply_pin_top(&window);
        }
    }
    // In tray mode the panel is a pop-up from the tray, not a taskbar window.
    let _ = window.set_skip_taskbar(crate::tray::tray_mode());
    CANCEL_PANEL_SNAP.store(false, Ordering::SeqCst);
    present_window(&window);
    arm_blur_grace(450);
    let place = panel_place();
    let _ = place_window(&window, place);
    schedule_reposition(window, place);
    log!("[tokai] show_panel");
    Ok(())
}

pub(crate) fn hide_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    PANEL_DISMISSED.store(true, Ordering::SeqCst);
    remember_spot(&window);
    cancel_panel_snap();
    let _ = window.set_always_on_top(false);

    if crate::tray::tray_mode() {
        // The tray icon brings it back: leave no taskbar or Dock entry.
        log!("[tokai] hide_panel -> tray");
        window.hide()?;
        crate::tray::hint_once(app);
        return Ok(());
    }

    // No tray: minimize so the dock can bring it back. Not hide(): a
    // withdrawn window has no dock entry and stops receiving the X11 hotkey.
    log!("[tokai] hide_panel -> minimize");
    let _ = window.minimize();
    Ok(())
}

pub(crate) fn toggle_panel(app: &AppHandle) -> tauri::Result<()> {
    // Always trust our flag first. GTK often reports minimized Tokai as still
    // visible + not-minimized, which used to trap toggle in a permanent hide.
    if PANEL_DISMISSED.load(Ordering::SeqCst) {
        log!("[tokai] toggle -> show (dismissed flag)");
        show_panel(app)?;
        return Ok(());
    }

    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    let minimized = window.is_minimized().unwrap_or(false);
    let visible = window.is_visible().unwrap_or(true);
    if minimized || !visible {
        log!("[tokai] toggle -> show (minimized={minimized} visible={visible})");
        show_panel(app)?;
    } else {
        log!("[tokai] toggle -> hide");
        hide_panel(app)?;
    }
    Ok(())
}

pub(crate) fn enter_panel_mode(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };

    ANALYTICS.store(false, Ordering::SeqCst);
    window.set_resizable(false)?;
    let _ = window.set_min_size(None::<LogicalSize<f64>>);
    let _ = window.set_max_size(None::<LogicalSize<f64>>);
    // The height the panel last asked for, not the window's size: on Back to
    // panel the panel's fit can land first, while GTK still reports the
    // Analytics size. Either order now ends at the fitted height.
    let height = panel_mode_height(f64::from_bits(LAST_FIT_HEIGHT.load(Ordering::SeqCst)));
    // fit_panel_height pins a GTK minimum; drop it so shrinks apply.
    #[cfg(target_os = "linux")]
    if let Ok(gtk_window) = window.gtk_window() {
        use gtk::prelude::WidgetExt;
        gtk_window.set_size_request(-1, -1);
    }
    window.set_size(LogicalSize::new(PANEL_WIDTH, height))?;
    apply_pin_top(&window);
    let _ = place_window(&window, panel_place());
    Ok(())
}

fn apply_pin_top(window: &WebviewWindow) {
    // Pinned: stay above other windows. Unpinned: still float while visible so
    // blur/focus-loss can detect "clicked elsewhere" and fold the panel.
    let pinned = PANEL_PINNED.load(Ordering::SeqCst);
    let _ = window.set_always_on_top(true);
    if pinned {
        log!("[tokai] pin active (always on top, no auto-hide)");
    }
}

pub(crate) fn set_panel_pinned(app: &AppHandle, pinned: bool) -> tauri::Result<()> {
    PANEL_PINNED.store(pinned, Ordering::SeqCst);
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    apply_pin_top(&window);
    log!("[tokai] set_panel_pinned={pinned}");
    Ok(())
}

/// Fold the panel when focus is lost, unless the user pinned it.
pub(crate) fn on_focus_changed(app: &AppHandle, focused: bool) {
    let window = app.get_webview_window("main");
    let analytics = in_analytics();
    let action = focus_action(
        focused,
        PANEL_PINNED.load(Ordering::SeqCst),
        PANEL_DISMISSED.load(Ordering::SeqCst),
        now_unix_ms() < IGNORE_BLUR_UNTIL_MS.load(Ordering::SeqCst),
        analytics,
        waiting_for_visit(),
    );
    match action {
        FocusAction::Nothing => {}
        FocusAction::Restored => {
            // Without this, a panel brought back from the dock kept the dismissed
            // flag: it never auto-hid again and toggle tried to "show" it.
            PANEL_DISMISSED.store(false, Ordering::SeqCst);
            if let (Some(window), false) = (window.as_ref(), analytics) {
                // hide_panel dropped always-on-top; restore the panel's normal layer.
                apply_pin_top(window);
            }
            log!("[tokai] panel restored outside toggle -> no longer dismissed");
        }
        FocusAction::GraceIgnored => log!("[tokai] focus lost ignored (show grace)"),
        FocusAction::NotVisited => log!("[tokai] focus lost ignored (not visited yet)"),
        FocusAction::Hide => {
            log!("[tokai] focus lost (unpinned) -> hide");
            let _ = hide_panel(app);
        }
    }
}

pub(crate) fn reposition_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    position_bottom_right(&window)
}

/// Resize the compact panel to its content: parked bottom-right, or kept where the user dragged it.
/// Returns the tallest the panel may be on its monitor, so the page can scroll inside it (#95).
pub(crate) fn fit_panel_height(app: &AppHandle, height: f64) -> tauri::Result<f64> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(900.0);
    };
    let cap = panel_cap(&window);
    let clamped = height.clamp(380.0, cap);
    // Kept even in Analytics: Back to panel returns to this height.
    LAST_FIT_HEIGHT.store(clamped.to_bits(), Ordering::SeqCst);
    if in_analytics() {
        return Ok(cap);
    }
    log!("[tokai] fit_panel_height -> {clamped:.0}");
    remember_spot(&window);

    // GTK ignores set_size while resizable=false on some builds; flip briefly.
    let _ = window.set_resizable(true);
    window.set_size(LogicalSize::new(PANEL_WIDTH, clamped))?;

    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::{GtkWindowExt, WidgetExt};
        if let Ok(gtk_window) = window.gtk_window() {
            let w = PANEL_WIDTH.round() as i32;
            let h = clamped.round() as i32;
            // Clear prior size-request mins so shrinks (fewer model rows) apply.
            gtk_window.set_size_request(-1, -1);
            gtk_window.resize(w, h);
            gtk_window.set_size_request(w, h);
        }
    }

    let _ = window.set_resizable(false);
    // GTK applies the size later, so place the window again while it settles:
    // bottom-right, or a dragged panel at its spot (top edge fixed).
    let place = panel_place();
    let _ = place_window(&window, place);
    schedule_reposition(window, place);
    Ok(cap)
}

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
    window.set_size(LogicalSize::new(ANALYTICS_WIDTH, ANALYTICS_HEIGHT))?;
    present_window(&window);
    let _ = position_center_monitor(&window);
    schedule_reposition(window, Place::Analytics);
    Ok(())
}
