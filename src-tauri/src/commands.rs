#![allow(
    clippy::needless_pass_by_value,
    reason = "Tauri commands receive owned arguments (AppHandle, String) from the IPC layer"
)]

pub(crate) mod look;

use tauri::{AppHandle, Emitter};

use crate::alerts::{self, AlertSettings};
use crate::providers::claude::folders::FolderRow as ClaudeFolderRow;
use crate::providers::{self, UsageSnapshot};
use crate::window;

#[tauri::command]
pub(crate) fn toggle_panel(app: AppHandle) -> Result<(), String> {
    window::toggle_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn show_panel(app: AppHandle) -> Result<(), String> {
    window::show_panel(&app).map_err(|e| e.to_string())
}

/// The panel's X: hide to the tray when there is one, otherwise quit (a
/// hidden window with no tray would have no way back).
#[tauri::command]
pub(crate) fn close_panel(app: AppHandle) -> Result<(), String> {
    if crate::tray::tray_mode() {
        window::hide_panel(&app).map_err(|e| e.to_string())
    } else {
        app.exit(0);
        Ok(())
    }
}

/// Settings → Tray and startup.
#[tauri::command]
pub(crate) fn get_tray_settings(app: AppHandle) -> crate::tray::TraySettings {
    crate::tray::tray_settings(&app)
}

/// Shows or removes the tray / menu-bar icon. Sync: tray and window work on the main thread.
#[tauri::command]
pub(crate) fn set_tray_icon(
    app: AppHandle,
    show: bool,
) -> Result<crate::tray::TraySettings, String> {
    crate::tray::set_show_icon(&app, show)
}

#[tauri::command]
pub(crate) fn set_start_at_login(
    app: AppHandle,
    on: bool,
) -> Result<crate::tray::TraySettings, String> {
    crate::tray::set_start_at_login(&app, on)
}

/// Whether dismissing the panel hides it to a tray icon.
#[tauri::command]
pub(crate) fn tray_mode() -> bool {
    crate::tray::tray_mode()
}

/// The tray tooltip ("Tokai" and a line per tool), the Linux tray menu's
/// status line, and the warning dot. Sync, so it runs on the main thread.
#[tauri::command]
pub(crate) fn set_tray_status(app: AppHandle, tooltip: String, menu: String, warn: bool) {
    crate::tray::set_status(&app, &tooltip, &menu, warn);
}

/// One tray icon per tool, drawn by the panel, each with its hover card; an
/// empty list brings back the Tokai icon. False: a ring's pixels are missing,
/// send them all. Sync, so it runs on the main thread.
#[tauri::command]
pub(crate) fn set_tray_rings(app: AppHandle, rings: Vec<crate::tray::Ring>) -> bool {
    crate::tray::set_rings(&app, rings)
}

/// The hovered ring's card to draw, or None.
#[tauri::command]
pub(crate) fn tray_tip() -> Option<serde_json::Value> {
    crate::tray::tip::card()
}

/// Sizes the tray hover card to its content and shows it beside the icon.
#[tauri::command]
pub(crate) fn place_tray_tip(app: AppHandle, width: f64, height: f64) {
    crate::tray::tip::place(&app, width, height);
}

#[tauri::command]
pub(crate) fn hide_panel(app: AppHandle) -> Result<(), String> {
    window::hide_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn enter_panel_mode(app: AppHandle) -> Result<(), String> {
    window::enter_panel_mode(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn enter_analytics_mode(app: AppHandle) -> Result<(), String> {
    window::enter_analytics_mode(&app).map_err(|e| e.to_string())
}

/// Back to panel starts: Analytics is kept as it is now (#176).
#[tauri::command]
pub(crate) fn leave_analytics(app: AppHandle) {
    window::leave_analytics(&app);
}

#[tauri::command]
pub(crate) fn cancel_panel_snap() {
    // Called by the panel when the user starts dragging it.
    window::panel_dragged();
}

#[tauri::command]
pub(crate) fn reposition_panel(app: AppHandle) -> Result<(), String> {
    window::reposition_panel(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn fit_panel_height(app: AppHandle, height: f64) -> Result<f64, String> {
    window::fit_panel_height(&app, height).map_err(|e| e.to_string())
}

/// The pointer reached the panel: on Hyprland, Sway and the like it may now fold on focus loss (#95).
#[tauri::command]
pub(crate) fn panel_visited() {
    window::panel_visited();
}

#[tauri::command]
pub(crate) fn set_panel_pinned(app: AppHandle, pinned: bool) -> Result<(), String> {
    window::set_panel_pinned(&app, pinned).map_err(|e| e.to_string())
}

/// Measured token history for the last `days` days, from the tools' own logs.
/// The first call scans the logs once (seconds); later calls read only what
/// was appended since.
#[tauri::command]
pub(crate) async fn get_usage_history(
    days: u32,
) -> Result<providers::history::UsageHistory, String> {
    tauri::async_runtime::spawn_blocking(move || providers::history::collect(days))
        .await
        .map_err(|e| format!("history read failed: {e}"))
}

/// Tokai's daily totals for the long ranges (`history::daily`), as kept now.
#[tauri::command]
pub(crate) async fn get_daily_totals() -> Result<Vec<providers::history::daily::DayRow>, String> {
    tauri::async_runtime::spawn_blocking(providers::history::daily::rows)
        .await
        .map_err(|e| format!("daily totals read failed: {e}"))?
}

/// Reads each tool's records older than 30 days into the daily totals, once
/// (`history::older`). Each step is sent as a `daily-totals-progress` event;
/// returns the tools whose read failed or came back short.
#[tauri::command]
pub(crate) async fn fill_daily_totals(
    app: AppHandle,
) -> Result<Vec<providers::history::HistorySource>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        providers::history::older::fill(&|step| {
            let _ = app.emit("daily-totals-progress", step);
        })
    })
    .await
    .map_err(|e| format!("older history read failed: {e}"))
}

/// Settings → Your data: forget Tokai's daily totals and what was left at each reset.
#[tauri::command]
pub(crate) async fn delete_daily_totals() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        providers::history::daily::delete()?;
        crate::reset_log::delete()
    })
    .await
    .map_err(|e| format!("saved history not deleted: {e}"))?
}

/// What each limit had left when it reset, oldest first (`reset_log`).
#[tauri::command]
pub(crate) async fn get_reset_log() -> Result<Vec<crate::reset_log::Window>, String> {
    tauri::async_runtime::spawn_blocking(crate::reset_log::windows)
        .await
        .map_err(|e| format!("limit resets read failed: {e}"))?
}

/// Sessions with activity in the last half hour, read from the tail of each
/// transcript (bounded reads; see `history::sessions`).
#[tauri::command]
pub(crate) async fn get_active_sessions(
) -> Result<providers::history::sessions::ActiveSessions, String> {
    tauri::async_runtime::spawn_blocking(providers::history::sessions::collect)
        .await
        .map_err(|e| format!("session read failed: {e}"))
}

/// Claude Code and Codex settings judged against their targets (reads only).
#[tauri::command]
pub(crate) async fn get_checkup() -> Result<crate::checkup::Checkup, String> {
    tauri::async_runtime::spawn_blocking(crate::checkup::collect)
        .await
        .map_err(|e| format!("checkup failed: {e}"))
}

/// Auto Fix: backs up, then writes the repairs the user ticked.
#[tauri::command]
pub(crate) async fn apply_repairs(ids: Vec<String>) -> Result<crate::checkup::Applied, String> {
    tauri::async_runtime::spawn_blocking(move || crate::checkup::fix(&ids))
        .await
        .map_err(|e| format!("auto fix failed: {e}"))?
}

/// Collection makes several network calls (seconds). Run it off the main
/// thread so the panel keeps painting and handling window events meanwhile.
/// While it runs, each provider that answers is sent as a `usage-partial`
/// event, so a first launch can fill in tool by tool.
#[tauri::command]
pub(crate) async fn get_usage_snapshot(app: AppHandle) -> Result<UsageSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let snapshot = providers::collect_usage_snapshot_with(|partial| {
            let _ = app.emit("usage-partial", partial);
        });
        alerts::process(&app, &snapshot);
        crate::reset_log::record(&snapshot);
        snapshot
    })
    .await
    .map_err(|e| format!("usage collection failed: {e}"))
}

/// The saved Console Admin key's hint ("…a1b2"), or None. Never the key.
#[tauri::command]
pub(crate) fn console_key_hint() -> Option<String> {
    providers::claude::console_cost::key_hint()
}

/// Saves Tokai's own Console Admin key and returns its hint.
#[tauri::command]
pub(crate) fn save_console_key(key: String) -> Result<String, String> {
    providers::claude::console_cost::save_key(&key)
}

/// Deletes Tokai's Console Admin key file.
#[tauri::command]
pub(crate) fn remove_console_key() -> Result<(), String> {
    providers::claude::console_cost::remove_key()
}

/// Every Claude Code folder Tokai found or was given, for Settings.
#[tauri::command]
pub(crate) async fn get_claude_folders() -> Result<Vec<ClaudeFolderRow>, String> {
    tauri::async_runtime::spawn_blocking(providers::claude::folders::rows)
        .await
        .map_err(|e| format!("reading Claude Code folders failed: {e}"))
}

/// Saves which Claude Code folders to add, hide and name; returns the new list.
#[tauri::command]
pub(crate) async fn set_claude_folders(
    prefs: providers::claude::folders::ClaudeFolders,
) -> Result<Vec<ClaudeFolderRow>, String> {
    tauri::async_runtime::spawn_blocking(move || providers::claude::folders::save(&prefs))
        .await
        .map_err(|e| format!("saving Claude Code folders failed: {e}"))?
}

#[tauri::command]
pub(crate) fn get_alert_settings() -> AlertSettings {
    alerts::load_settings()
}

#[tauri::command]
pub(crate) fn set_alert_settings(settings: AlertSettings) -> Result<AlertSettings, String> {
    alerts::save_settings(settings)
}

/// Sends one message now over ntfy or Telegram, with the saved settings, so
/// the user can check the channel. The error never carries the token.
#[tauri::command]
pub(crate) async fn send_test_push(channel: String) -> Result<(), String> {
    let channel = crate::push::Channel::parse(&channel).ok_or("unknown channel")?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::push::send_test(&alerts::load_settings(), channel)
    })
    .await
    .map_err(|e| format!("test send failed: {e}"))?
}

/// Sends one notification now, so the user can see how alerts will look.
#[tauri::command]
pub(crate) fn send_test_notification(app: AppHandle) -> Result<(), String> {
    let t = |key| crate::text::t(key, &[]);
    alerts::notify(&app, &t("alert.test"), &t("alert.testBody"))
}

/// Asks GitHub whether a newer signed version is waiting (async: off the main thread).
#[tauri::command]
pub(crate) async fn check_for_update(
    app: AppHandle,
) -> Result<Option<crate::update::Available>, String> {
    crate::update::check(&app).await
}

/// Downloads and installs the waiting update, then restarts Tokai.
#[tauri::command]
pub(crate) async fn install_update(app: AppHandle) -> Result<(), String> {
    crate::update::install(app).await
}

/// How this copy was installed, and whether it can update itself.
#[tauri::command]
pub(crate) fn update_install_kind() -> crate::update::InstallKind {
    crate::update::install_kind()
}

/// The active Omarchy theme's palette, or null without Omarchy (Settings → Theme → Omarchy).
#[tauri::command]
pub(crate) fn get_omarchy_theme() -> Option<crate::omarchy_theme::OmarchyTheme> {
    crate::omarchy_theme::read()
}

/// Published releases with their notes, for What's new (GitHub, or the cached list offline).
#[tauri::command]
pub(crate) async fn get_release_notes() -> Result<Vec<crate::update::ReleaseNote>, String> {
    tauri::async_runtime::spawn_blocking(crate::update::release_notes)
        .await
        .map_err(|e| e.to_string())?
}

/// Opens a page of Tokai's site or repository (release notes) in the browser.
#[tauri::command]
pub(crate) fn open_release_page(app: AppHandle, url: String) -> Result<(), String> {
    crate::update::open_page(&app, &url)
}

/// Opens a tool's own usage page in the browser, by the tool's name.
#[tauri::command]
pub(crate) fn open_dashboard(app: AppHandle, source: String) -> Result<(), String> {
    crate::dashboards::open(&app, &source)
}
