//! What the session's compositor does with the panel window (#93, #95), and
//! whether the pointer has reached the panel since it was last shown.

use std::sync::atomic::{AtomicBool, Ordering};

use super::rules::Compositor;

/// The pointer has been over the panel since it was last shown. On a `Bare`
/// compositor the panel folds on focus loss only after that (#95).
static PANEL_VISITED: AtomicBool = AtomicBool::new(false);

/// Who manages the window, worked out once from the session (`rules::compositor`).
pub(super) fn compositor() -> Compositor {
    #[cfg(target_os = "linux")]
    {
        static KIND: std::sync::OnceLock<Compositor> = std::sync::OnceLock::new();
        *KIND.get_or_init(|| {
            let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
            let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
            let kind = super::rules::compositor(wayland, desktop.as_deref());
            if kind == Compositor::Bare {
                let desktop = desktop.as_deref().unwrap_or("unknown");
                log!("[tokai] {desktop} on Wayland: square panel corners, hides after the pointer has been over it");
            }
            kind
        })
    }
    #[cfg(not(target_os = "linux"))]
    super::rules::compositor(false, None) // macOS and Windows: Full
}

/// The pointer reached the panel (the page reports it).
pub(crate) fn panel_visited() {
    PANEL_VISITED.store(true, Ordering::SeqCst);
}

/// The panel on screen is the one shown at launch, not one the user asked for.
static SHOWN_AT_LAUNCH: AtomicBool = AtomicBool::new(false);

/// The panel was just shown: not visited yet, and Hyprland's bars read again
/// (they may have changed; the delayed placements pick the answer up). Any
/// show after the launch one is the user's.
pub(super) fn panel_shown() {
    PANEL_VISITED.store(false, Ordering::SeqCst);
    SHOWN_AT_LAUNCH.store(false, Ordering::SeqCst);
    super::hypr::refresh();
}

/// The panel shown when Tokai starts: it folds on focus loss only after the
/// pointer has been over it, so a window manager or desktop that starts after
/// Tokai and takes focus does not fold it unseen.
pub(crate) fn show_panel_at_launch(app: &tauri::AppHandle) {
    let _ = super::show_panel(app);
    SHOWN_AT_LAUNCH.store(true, Ordering::SeqCst);
}

/// Focus loss must not fold the panel yet (`rules::waits_for_visit`): the
/// pointer has not reached it since it showed, and focus follows the mouse
/// here (#95) or the panel is the launch one.
pub(super) fn waiting_for_visit() -> bool {
    super::rules::waits_for_visit(
        compositor(),
        SHOWN_AT_LAUNCH.load(Ordering::SeqCst),
        PANEL_VISITED.load(Ordering::SeqCst),
    )
}
