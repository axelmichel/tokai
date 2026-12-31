/// A diagnostic line on stderr. Unlike `eprintln!`, it ignores a stderr that
/// went away (the terminal that started Tokai was closed) instead of
/// panicking, which aborts a release build. Defined before the modules so
/// every one of them can use it.
macro_rules! log {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

mod alerts;
mod backdrop;
mod checkup;
mod commands;
mod dashboards;
mod mcp;
mod omarchy_theme;
mod pace;
mod providers;
mod push;
mod reset_log;
mod text;
mod tray;
mod update;
mod window;

use tauri::Manager;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Run the panel through XWayland on Linux unless the user chose a backend.
///
/// GNOME (and other Wayland compositors) do not let a native Wayland client
/// place its own window or keep it above others, so the panel opened mid-screen
/// and Pin could not stay on top. Under X11 both work, and the window can be
/// shaped to its rounded corners. `x11,wayland` falls back to Wayland where
/// there is no XWayland. The WebKit switches avoid blank or flickering frames
/// on some GPU drivers; all three match `npm run tauri:dev`.
#[cfg(target_os = "linux")]
fn linux_display_defaults() {
    let session = std::env::var("GDK_BACKEND").ok();
    let tokai = std::env::var("TOKAI_GDK_BACKEND").ok();
    let xwayland = std::env::var_os("DISPLAY").is_some();
    if let Some(backend) = gdk_backend(tokai.as_deref(), session.as_deref(), xwayland) {
        if session.is_some() && tokai.is_none() {
            log!("[tokai] GDK_BACKEND={} prefers Wayland; using {backend} (XWayland) so the panel can be placed and kept on top. Set TOKAI_GDK_BACKEND to choose.", session.as_deref().unwrap_or_default());
        }
        // Safe: runs first thing in run(), before GTK or any thread starts.
        std::env::set_var("GDK_BACKEND", backend);
    }
    for (key, value) in [
        ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
        ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
    ] {
        if std::env::var_os(key).is_none() {
            std::env::set_var(key, value);
        }
    }
}

/// The GDK backend Tokai runs on, or None to keep the session's. Tokai needs XWayland: native
/// Wayland cannot place the panel or keep it on top. A session-wide `GDK_BACKEND` that puts
/// Wayland first (the Hyprland wiki's `wayland,x11,*`, #67) is reordered to put x11 first while
/// XWayland is there (`DISPLAY` set). `TOKAI_GDK_BACKEND` is Tokai's alone and always wins.
#[cfg(any(target_os = "linux", test))]
fn gdk_backend(tokai: Option<&str>, session: Option<&str>, xwayland: bool) -> Option<String> {
    if let Some(own) = tokai.filter(|v| !v.trim().is_empty()) {
        return Some(own.to_string());
    }
    let Some(session) = session.filter(|v| !v.trim().is_empty()) else {
        return Some("x11,wayland".into());
    };
    let parts: Vec<&str> = session
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if !xwayland || parts.first() == Some(&"x11") {
        return None;
    }
    let rest = parts.iter().filter(|p| **p != "x11");
    Some(
        std::iter::once("x11")
            .chain(rest.copied())
            .collect::<Vec<_>>()
            .join(","),
    )
}

/// The Ctrl+Shift+U chord that toggles the panel.
fn toggle_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyU)
}

/// A second launch hands its arguments to the running instance.
///
/// On Linux this runs on the D-Bus thread of the single-instance plugin, and
/// the X11 hotkey handler on its own thread. GTK may only be touched from the
/// main thread (touching it elsewhere hangs or stops repainting the window),
/// so the work is posted there and never waited for.
fn on_second_launch(app: &tauri::AppHandle, argv: &[String]) {
    let wants_toggle = argv.iter().any(|a| a == "--toggle" || a == "toggle");
    if argv.iter().any(|a| a == tray::HIDDEN_ARG) {
        // A login start while Tokai already runs: nothing to show.
    } else if wants_toggle {
        on_main(app, window::toggle_panel);
    } else {
        on_main(app, window::show_panel);
    }
}

/// Run a window action on the main thread without waiting for it.
fn on_main(app: &tauri::AppHandle, action: fn(&tauri::AppHandle) -> tauri::Result<()>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = action(&handle);
    });
}

/// On GNOME Wayland, X11 global-hotkey grabs only work while the XWayland
/// window is focused. After hide/minimize, Ctrl+Shift+U never arrives.
/// Prefer a GNOME custom shortcut -> scripts/tokai-toggle.sh instead.
fn register_toggle_shortcut(app: &tauri::App) {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("XDG_SESSION_TYPE").is_some_and(|v| v == "wayland");
    if wayland {
        log!("[tokai] Wayland session: skipping in-app Ctrl+Shift+U grab (unreliable after hide)");
        log!("[tokai] use GNOME custom shortcut bound to scripts/tokai-toggle.sh");
    } else if let Err(err) = app.global_shortcut().register(toggle_shortcut()) {
        log!("[tokai] global shortcut Ctrl+Shift+U failed: {err}");
        log!("[tokai] bind a desktop shortcut to: scripts/tokai-toggle.sh");
    }
}

/// Initial bottom-right placement after the first configure/map.
/// Only for compact panel sizes; never re-snap once the user can drag.
fn watch_main_window(app: &tauri::App) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let window_for_event = window.clone();
    let app_for_focus = app.handle().clone();
    let placed = std::sync::atomic::AtomicBool::new(false);
    window.on_window_event(move |event| {
        use tauri::WindowEvent;
        if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
            window::window_changed(&app_for_focus);
        }
        if let WindowEvent::Resized(size) = event {
            window::round_analytics(&window_for_event, *size);
        }
        match event {
            WindowEvent::Focused(focused) => {
                window::on_focus_changed(&app_for_focus, *focused);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
                if !placed.load(std::sync::atomic::Ordering::SeqCst) =>
            {
                // Skip Analytics so Open Analytics can stay centered.
                if window::in_analytics() {
                    return;
                }
                if window::position_bottom_right(&window_for_event).is_ok() {
                    placed.store(true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            _ => {}
        }
    });
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    tray::setup(app.handle())?;
    register_toggle_shortcut(app);

    // Show on startup, except a login start with a tray to wait in.
    // Without a tray, always show: there would be no way to open it.
    let login_start = std::env::args().any(|a| a == tray::HIDDEN_ARG);
    if login_start && tray::tray_mode() {
        window::start_in_tray(app.handle());
    } else {
        window::show_panel_at_launch(app.handle());
    }

    watch_main_window(app);
    omarchy_theme::watch(app.handle().clone());
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // `tokai --mcp`: serve the MCP tool on stdio instead of opening the panel.
    // `tokai --json [days]`: print the same report once (for scripts and agents).
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--mcp") => return mcp::serve(),
        Some("--json") => {
            if let Err(e) = mcp::print_report(args.get(2).map(String::as_str)) {
                log!("{e}");
                std::process::exit(2);
            }
            return;
        }
        _ => {}
    }
    #[cfg(target_os = "linux")]
    linux_display_defaults();

    let result = tauri::Builder::default()
        // Must be first so a second launch can hand off before other setup runs.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            on_second_launch(app, &argv);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![tray::HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if shortcut == &toggle_shortcut() && event.state == ShortcutState::Pressed {
                        on_main(app, window::toggle_panel);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::toggle_panel,
            commands::show_panel,
            commands::hide_panel,
            commands::close_panel,
            commands::tray_mode,
            commands::set_tray_status,
            commands::set_tray_rings,
            commands::tray_tip,
            commands::look::set_language,
            commands::place_tray_tip,
            commands::enter_panel_mode,
            commands::enter_analytics_mode,
            commands::leave_analytics,
            commands::cancel_panel_snap,
            commands::reposition_panel,
            commands::fit_panel_height,
            commands::set_panel_pinned,
            commands::look::set_panel_shape,
            commands::look::set_analytics_corners,
            commands::panel_visited,
            commands::get_usage_snapshot,
            commands::get_usage_history,
            commands::get_daily_totals,
            commands::fill_daily_totals,
            commands::delete_daily_totals,
            commands::get_reset_log,
            commands::get_active_sessions,
            commands::get_checkup,
            commands::apply_repairs,
            commands::look::set_window_opacity,
            commands::look::sample_backdrop,
            commands::get_tray_settings,
            commands::set_tray_icon,
            commands::set_start_at_login,
            commands::console_key_hint,
            commands::save_console_key,
            commands::remove_console_key,
            commands::get_claude_folders,
            commands::set_claude_folders,
            commands::get_alert_settings,
            commands::set_alert_settings,
            commands::send_test_notification,
            commands::send_test_push,
            commands::check_for_update,
            commands::install_update,
            commands::update_install_kind,
            commands::get_omarchy_theme,
            commands::get_release_notes,
            commands::open_release_page,
            commands::open_dashboard
        ])
        .setup(setup)
        .run(tauri::generate_context!());
    if let Err(err) = result {
        log!("[tokai] error while running tokai: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod display_tests {
    use super::gdk_backend;

    #[test]
    fn unset_means_xwayland_first() {
        assert_eq!(
            gdk_backend(None, None, true).as_deref(),
            Some("x11,wayland")
        );
        assert_eq!(
            gdk_backend(None, Some(""), false).as_deref(),
            Some("x11,wayland")
        );
    }

    #[test]
    fn a_session_preferring_wayland_is_reordered_while_xwayland_runs() {
        // Hyprland's recommended env (#67).
        assert_eq!(
            gdk_backend(None, Some("wayland,x11,*"), true).as_deref(),
            Some("x11,wayland,*")
        );
        assert_eq!(
            gdk_backend(None, Some("wayland"), true).as_deref(),
            Some("x11,wayland")
        );
    }

    #[test]
    fn x11_first_or_no_xwayland_keeps_the_session_value() {
        assert_eq!(gdk_backend(None, Some("x11"), true), None);
        assert_eq!(gdk_backend(None, Some("x11,wayland"), true), None);
        // No XWayland to run on: forcing x11 would leave GTK nothing to open.
        assert_eq!(gdk_backend(None, Some("wayland,x11"), false), None);
    }

    #[test]
    fn tokai_own_choice_always_wins() {
        assert_eq!(
            gdk_backend(Some("wayland"), Some("x11"), true).as_deref(),
            Some("wayland")
        );
        assert_eq!(
            gdk_backend(Some(" "), Some("wayland,x11"), true).as_deref(),
            Some("x11,wayland")
        );
    }
}
