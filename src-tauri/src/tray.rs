//! The tray icon and tray mode.
//!
//! With a tray to come back to, dismissing the panel (clicking away, Esc, the
//! X) hides it there, with no taskbar or Dock entry. Without one (GNOME with
//! no AppIndicator extension), the panel minimizes and the X quits, since a
//! hidden window would have no way back. On Linux a background thread asks
//! the session bus every few seconds, so turning a tray extension on or off
//! takes effect without a restart, and the UI thread never waits on D-Bus.
//! Settings can turn the icon off (`prefs.rs`): then Tokai acts as with no tray.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Wry,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

use crate::text::t;
use crate::window;

mod prefs;
mod rings;
mod status;
pub(crate) mod tip;
pub(crate) use prefs::{
    set_show_icon, set_start_at_login, settings as tray_settings, TraySettings,
};
pub(crate) use rings::{set_rings, Ring};
pub(crate) use status::set_status;

const TRAY_ID: &str = "tokai";

/// Passed by the login item, so a login start stays in the tray.
pub(crate) const HIDDEN_ARG: &str = "--hidden";

/// True while Tokai has an icon in the tray: its own, or the tool rings that stand in for it.
static TRAY_BUILT: AtomicBool = AtomicBool::new(false);

/// True when the panel can hide to a tray icon the user can see. Cheap: it
/// reads flags only, so the UI thread can ask on every focus change.
pub(crate) fn tray_mode() -> bool {
    TRAY_BUILT.load(Ordering::SeqCst) && host_available()
}

/// Windows and macOS always show tray icons. On Linux an icon shows only when
/// a StatusNotifier host is running (KDE, XFCE, Cinnamon, Ubuntu, GNOME with
/// the AppIndicator extension); the tray library succeeds either way, so the
/// session bus is asked, by `watch_host`, never on the UI thread.
#[cfg(target_os = "linux")]
fn host_available() -> bool {
    HOST.load(Ordering::SeqCst)
}

#[cfg(not(target_os = "linux"))]
fn host_available() -> bool {
    true
}

#[cfg(target_os = "linux")]
static HOST: AtomicBool = AtomicBool::new(false);

/// How often the tray host is looked for, and how long one D-Bus call may take.
#[cfg(target_os = "linux")]
const HOST_POLL: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(target_os = "linux")]
const BUS_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// Ask once now (bounded by `BUS_TIMEOUT`), then keep asking in the background.
#[cfg(target_os = "linux")]
fn watch_host(app: &AppHandle) {
    use zbus::blocking::{connection::Builder, fdo::DBusProxy, Connection};
    let connect = || -> Option<Connection> {
        Builder::session()
            .ok()?
            .method_timeout(BUS_TIMEOUT)
            .build()
            .ok()
    };
    let probe = |conn: &Connection| -> Option<bool> {
        let proxy = DBusProxy::new(conn).ok()?;
        let name = "org.kde.StatusNotifierWatcher".try_into().ok()?;
        proxy.name_has_owner(name).ok()
    };
    let mut conn = connect();
    HOST.store(
        conn.as_ref().and_then(probe).unwrap_or(false),
        Ordering::SeqCst,
    );
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("tray-host".into())
        .spawn(move || loop {
            std::thread::sleep(HOST_POLL);
            // A bus that went away (or never came) is connected again.
            let found = conn.as_ref().and_then(probe);
            if found.is_none() {
                conn = connect();
            }
            let now = found.unwrap_or(false);
            // A tray that just appeared gets the dot the last refresh asked
            // for, now rather than at the next refresh. GTK: main thread only.
            if now && !HOST.swap(now, Ordering::SeqCst) {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || status::apply_dot(&handle));
            }
            HOST.store(now, Ordering::SeqCst);
        });
}

/// Builds the icon unless Settings turned it off, and starts watching for a
/// tray host on Linux (once, whatever the setting, so turning it on later works).
pub(crate) fn setup(app: &AppHandle) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    watch_host(app);
    // One handler for every tray menu, the Tokai icon's and each ring's. Tauri keeps
    // a handler for good, so it is set here once and not on each rebuilt icon.
    app.on_menu_event(|app, event| on_menu(app, &event));
    main_icon(app, prefs::show_icon());
    prefs::dock_policy(app);
    log!(
        "[tokai] tray icon {}; tray mode: {}",
        if prefs::show_icon() {
            "on"
        } else {
            "off (Settings)"
        },
        tray_mode()
    );
    Ok(())
}

/// The menu's plain actions, id and text, in the order `actions_menu` keeps them.
const ACTIONS: [(&str, &str); 4] = [
    ("show", "tray.show"),
    ("refresh", "tray.refresh"),
    ("analytics", "tray.analytics"),
    ("quit", "tray.quit"),
];

/// Every tray menu's actions, so a new language can retitle them in place.
static ACTION_ITEMS: Mutex<Vec<[MenuItem<Wry>; ACTIONS.len()]>> = Mutex::new(Vec::new());

fn keep_actions(items: [MenuItem<Wry>; ACTIONS.len()]) {
    let mut kept = ACTION_ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    kept.push(items);
}

/// The language changed: every tray menu says the same in the new one. The figures
/// at the top follow when the panel sends them again. Main thread only.
pub(crate) fn relabel(app: &AppHandle) {
    let menus = ACTION_ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    for items in menus.iter() {
        for (item, (_, key)) in items.iter().zip(ACTIONS) {
            let _ = item.set_text(t(key, &[]));
        }
    }
    drop(menus);
    prefs::relabel();
    crate::update::relabel(app);
}

/// The actions every tray menu ends with (the Tokai icon's and each ring's).
/// Their clicks reach `on_menu`, the one app-wide handler.
pub(super) fn actions_menu(app: &AppHandle, tray: &str) -> tauri::Result<Menu<Wry>> {
    let login_on = app.autolaunch().is_enabled().unwrap_or(false);
    let item =
        |(id, key): (&str, &str)| MenuItem::with_id(app, id, t(key, &[]), true, None::<&str>);
    let [show, refresh, analytics, quit] = ACTIONS;
    let (show, refresh) = (item(show)?, item(refresh)?);
    let (analytics, quit) = (item(analytics)?, item(quit)?);
    let update = MenuItem::with_id(
        app,
        "update",
        crate::update::menu_title(),
        true,
        None::<&str>,
    )?;
    let login_title = t("tray.login", &[]);
    let login = CheckMenuItem::with_id(app, "login", login_title, true, login_on, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &refresh,
            &analytics,
            &PredefinedMenuItem::separator(app)?,
            &update,
            &login,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    keep_actions([show, refresh, analytics, quit]);
    prefs::keep_login_item(tray, login);
    crate::update::keep_menu_item(update);
    Ok(menu)
}

fn on_menu(app: &AppHandle, event: &tauri::menu::MenuEvent) {
    match event.id.as_ref() {
        "show" => {
            let _ = window::show_panel(app);
        }
        "refresh" => {
            let _ = app.emit("tray-refresh", ());
        }
        "analytics" => {
            let _ = app.emit("tray-open-analytics", ());
        }
        "update" => crate::update::open_from_tray(app),
        "login" => {
            let on = app.autolaunch().is_enabled().unwrap_or(false);
            let _ = prefs::set_start_at_login(app, !on);
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

/// The Tokai icon shows when `want`: built the first time, then shown and
/// hidden, never removed and built again. On Linux a removed icon stays
/// registered under its name, and one built again with that name never shows.
/// The tool rings stand in for it while any shows (`rings.rs`).
pub(super) fn main_icon(app: &AppHandle, want: bool) {
    match app.tray_by_id(TRAY_ID) {
        Some(tray) => {
            let _ = tray.set_visible(want);
        }
        None if want => {
            if let Err(err) = build(app) {
                log!("[tokai] tray unavailable: {err}");
            }
        }
        None => {}
    }
    let shows = want && app.tray_by_id(TRAY_ID).is_some();
    if shows {
        // An icon that comes back shows what the last refresh asked for.
        status::reapply(app);
    }
    TRAY_BUILT.store(shows || rings::any(), Ordering::SeqCst);
}

/// A left click toggles the panel (Windows, macOS; Linux trays only open the menu).
pub(super) fn on_click(tray: &TrayIcon, event: &TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        let _ = window::toggle_panel(tray.app_handle());
    }
}

/// The Tokai icon and its menu. Runs once: at launch, or the first time the icon is wanted.
fn build(app: &AppHandle) -> tauri::Result<()> {
    let menu = actions_menu(app, TRAY_ID)?;
    #[cfg(target_os = "linux")]
    {
        let checking = t("tray.checking", &[]);
        let status_item = MenuItem::with_id(app, "status", checking, false, None::<&str>)?;
        menu.prepend_items(&[&status_item, &PredefinedMenuItem::separator(app)?])?;
        status::set_menu_item(status_item);
    }

    let (normal, _) = status::icons(app);
    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .icon(normal.clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Tokai");
    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(true);

    builder
        .on_tray_icon_event(|tray, event| on_click(tray, &event))
        .build(app)?;
    Ok(())
}

/// The first time the panel hides to the tray, say where it went. Once.
pub(crate) fn hint_once(app: &AppHandle) {
    let Some(marker) = crate::providers::tokai_cache_dir().map(|dir| dir.join("tray-hint-shown"))
    else {
        return;
    };
    if marker.exists() {
        return;
    }
    let place = if cfg!(target_os = "macos") {
        "tray.reopenMenuBar"
    } else if cfg!(target_os = "windows") {
        "tray.reopenArea"
    } else {
        "tray.reopenTray"
    };
    let shown = app
        .notification()
        .builder()
        .title(t("tray.stillRunning", &[]))
        .body(t(place, &[]))
        .show();
    if let Err(err) = shown {
        log!("[tokai] tray hint not shown: {err}");
    }
    if let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&marker, b"");
}
