//! Settings → Tray and startup (issue #41): whether Tokai shows its tray /
//! menu-bar icon (on by default), and Start at login, which the tray menu
//! also toggles.
//!
//! Turning the icon off removes it outright (not "passive": KDE keeps passive
//! items in its hidden-icons area), so Tokai behaves as on a desktop with no
//! tray: clicking away minimizes, the X quits, and on macOS the Dock icon comes
//! back so the app can still be reached. Turning it on builds it again, with no
//! restart. Everything here runs on the main thread (sync commands, tray menu).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

use serde::{Deserialize, Serialize};
use tauri::{menu::CheckMenuItem, AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use super::tray_mode;

static SHOW: AtomicBool = AtomicBool::new(true);
static LOAD: Once = Once::new();
/// Each tray menu's "Start at login" check (by tray id), kept in step with Settings.
static LOGIN_ITEMS: Mutex<BTreeMap<String, CheckMenuItem<tauri::Wry>>> =
    Mutex::new(BTreeMap::new());

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    show_icon: bool,
}

/// What Settings shows.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TraySettings {
    pub show_icon: bool,
    /// A tray is on the desktop now (always on Windows and macOS; on Linux a
    /// StatusNotifier host, such as GNOME's AppIndicator extension).
    pub tray_available: bool,
    pub start_at_login: bool,
}

fn path() -> Option<std::path::PathBuf> {
    crate::providers::paths::config().map(|dir| dir.join("tokai").join("tray.json"))
}

/// Whether the user wants the icon. Read from disk once.
pub(crate) fn show_icon() -> bool {
    LOAD.call_once(|| {
        let saved = path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok());
        SHOW.store(saved.is_none_or(|s| s.show_icon), Ordering::SeqCst);
    });
    SHOW.load(Ordering::SeqCst)
}

pub(crate) fn settings(app: &AppHandle) -> TraySettings {
    TraySettings {
        show_icon: show_icon(),
        tray_available: super::host_available(),
        start_at_login: app.autolaunch().is_enabled().unwrap_or(false),
    }
}

pub(super) fn keep_login_item(tray: &str, item: CheckMenuItem<tauri::Wry>) {
    LOGIN_ITEMS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(tray.to_string(), item);
}

/// The language changed: "Start at login" in the new one, in every tray menu.
pub(super) fn relabel() {
    let title = crate::text::t("tray.login", &[]);
    for item in LOGIN_ITEMS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
    {
        let _ = item.set_text(&title);
    }
}

/// Shows or hides the icon, saves the choice, and moves the panel to match.
pub(crate) fn set_show_icon(app: &AppHandle, show: bool) -> Result<TraySettings, String> {
    let bytes = serde_json::to_vec(&Saved { show_icon: show }).map_err(|e| e.to_string())?;
    let path = path().ok_or("no folder for Tokai's files")?;
    crate::providers::paths::write_private(&path, &bytes)?;
    show_icon();
    SHOW.store(show, Ordering::SeqCst);
    // The last tool rings come back with the icon and go with it; with none, the Tokai icon does.
    super::rings::reapply(app);
    dock_policy(app);
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.set_skip_taskbar(tray_mode());
        } else if !tray_mode() {
            // Hidden in a tray that is gone: bring it back, or it is unreachable.
            let _ = crate::window::show_panel(app);
        }
    }
    let _ = app.emit("tray-mode-changed", ());
    log!(
        "[tokai] tray icon {}; tray mode: {}",
        if show { "on" } else { "off" },
        tray_mode()
    );
    Ok(settings(app))
}

/// Turns Start at login on or off, and the tray menu's check with it.
pub(crate) fn set_start_at_login(app: &AppHandle, on: bool) -> Result<TraySettings, String> {
    let autolaunch = app.autolaunch();
    let result = if on {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    if let Err(err) = &result {
        log!("[tokai] start at login: {err}");
    }
    let now = autolaunch.is_enabled().unwrap_or(false);
    for item in LOGIN_ITEMS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
    {
        let _ = item.set_checked(now);
    }
    result.map_err(|e| e.to_string())?;
    Ok(settings(app))
}

/// macOS: with a menu-bar icon Tokai stays out of the Dock; without one it needs
/// the Dock to be reachable. Other systems: nothing to do.
pub(super) fn dock_policy(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(if tray_mode() {
        tauri::ActivationPolicy::Accessory
    } else {
        tauri::ActivationPolicy::Regular
    });
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}
