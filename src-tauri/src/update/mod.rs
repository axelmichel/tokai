//! Over-the-air updates from the latest GitHub release.
//!
//! The release workflow signs every installer and publishes `latest.json`
//! beside them; `tauri.conf.json` points the updater there and carries the
//! public key, so a download that the release workflow did not sign is
//! refused. The panel asks for checks (at launch and every few hours while
//! automatic checks are on, or from Settings) and installs only on a click.
//! Checks and downloads are async commands: nothing here runs on, or waits
//! on, the main thread.
//!
//! What is installed is the same package the user installed with: the
//! AppImage is replaced in place, a `.deb` or `.rpm` goes through `pkexec`
//! (the system asks for a password), Windows runs the installer passively,
//! and macOS swaps the `.app`. A build that came from none of them
//! (`tauri dev`, a hand-built binary) can check but never installs.
//!
//! The AUR's `tokai-bin` repackages the `.deb`, so its binary still says
//! `deb`. When pacman owns the running binary, the copy checks but leaves
//! installing to the system's own updates: `pkexec` with a `.deb` cannot
//! work there, and pacman must stay the one that put the files in.

#[cfg(target_os = "linux")]
mod appimage;
mod notes;

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Wry};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::text::t;

pub(crate) use notes::{release_notes, ReleaseNote};

/// The check itself: a small JSON file.
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
/// The whole download: up to ~100 MB on a slow line.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Progress events at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(80);

/// The update the last check found, kept for the install click.
static PENDING: Mutex<Option<Update>> = Mutex::new(None);
/// The tray menus' update items, one per tray icon, retitled when a check finds one.
static MENU_ITEMS: Mutex<Vec<MenuItem<Wry>>> = Mutex::new(Vec::new());

/// A newer version waiting on GitHub.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Available {
    pub(crate) version: String,
    pub(crate) current: String,
}

/// How this copy of Tokai was installed, and so how an update goes in.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallKind {
    /// `appimage`, `deb`, `rpm`, `nsis`, `msi`, `app`, `pacman` or `none`.
    pub(crate) kind: &'static str,
    pub(crate) can_install: bool,
    /// One line for the update card about what happens on Install.
    pub(crate) note: &'static str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Worked out once: the Settings card asks from a sync command (main
/// thread), and the answer cannot change while Tokai runs.
pub(crate) fn install_kind() -> InstallKind {
    static KIND: OnceLock<InstallKind> = OnceLock::new();
    KIND.get_or_init(|| {
        use tauri::utils::config::BundleType;
        let bundle = tauri::utils::platform::bundle_type().map(|b| match b {
            BundleType::AppImage => "appimage",
            BundleType::Deb => "deb",
            BundleType::Rpm => "rpm",
            BundleType::Nsis => "nsis",
            BundleType::Msi => "msi",
            BundleType::App | BundleType::Dmg => "app",
            _ => "none",
        });
        kind_for(match bundle {
            Some("deb") if pacman::owns_this_binary() => Some("pacman"),
            other => other,
        })
    })
    .clone()
}

fn kind_for(kind: Option<&'static str>) -> InstallKind {
    let (kind, can_install, note) = match kind {
        Some("appimage") => ("appimage", true, "Tokai replaces its AppImage and restarts."),
        Some(k @ ("deb" | "rpm")) => (
            k,
            true,
            "Your system asks for your password to install the package, then Tokai restarts.",
        ),
        Some(k @ ("nsis" | "msi")) => (k, true, "The installer runs on its own, then Tokai restarts."),
        Some("app") => ("app", true, "Tokai replaces itself and restarts."),
        Some("pacman") => (
            "pacman",
            false,
            "Pacman installed this copy, so it updates with the rest of your system (yay -Syu).",
        ),
        _ => (
            "none",
            false,
            "This copy was not installed from a release package, so it cannot update itself. Download the new version instead.",
        ),
    };
    InstallKind {
        kind,
        can_install,
        note,
    }
}

/// Asks GitHub for `latest.json`. Some: a newer, correctly signed version is waiting.
pub(crate) async fn check(app: &AppHandle) -> Result<Option<Available>, String> {
    let updater = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let found = updater
        .check()
        .await
        .map_err(|e| friendly(&e.to_string()))?;
    let available = found.as_ref().map(|u| Available {
        version: u.version.clone(),
        current: u.current_version.clone(),
    });
    *lock(&PENDING) = found;
    retitle_menu(app, available.as_ref().map(|a| a.version.as_str()));
    Ok(available)
}

/// Downloads the waiting update with `update-progress` events, installs it
/// (`update-installing` once the download is verified) and restarts Tokai.
pub(crate) async fn install(app: AppHandle) -> Result<(), String> {
    if !install_kind().can_install {
        return Err(install_kind().note.to_string());
    }
    let mut update = lock(&PENDING)
        .clone()
        .ok_or("No update is waiting. Check again.")?;
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let (on_chunk, on_done) = (app.clone(), app.clone());
    let mut downloaded = 0u64;
    let mut last: Option<Instant> = None;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let due = last.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY);
                if due || total == Some(downloaded) {
                    last = Some(Instant::now());
                    let _ = on_chunk.emit("update-progress", Progress { downloaded, total });
                }
            },
            move || {
                let _ = on_done.emit("update-installing", ());
            },
        )
        .await
        .map_err(|e| friendly(&e.to_string()))?;
    log!("[tokai] update to {} installed; restarting", update.version);
    #[cfg(target_os = "linux")]
    if install_kind().kind == "appimage" {
        appimage::restart(&app);
    }
    // From this async thread: lets every plugin clean up (the single-instance
    // lock included) before the new version starts.
    app.request_restart();
    Ok(())
}

/// The updater's errors in words a user can act on.
fn friendly(err: &str) -> String {
    let lower = err.to_lowercase();
    if lower.contains("signature") {
        "The download did not match Tokai's signature, so it was not installed.".into()
    } else if lower.contains("dns")
        || lower.contains("connect")
        || lower.contains("timed out")
        || lower.contains("network")
    {
        "GitHub could not be reached. Check your connection and try again.".into()
    } else if lower.contains("pkexec") || lower.contains("dismissed") || lower.contains("authoriz")
    {
        "The install was cancelled at the password prompt.".into()
    } else {
        format!("The update failed: {err}")
    }
}

/// The tray item's title: what a click does now.
pub(crate) fn menu_title() -> String {
    title_for(lock(&PENDING).as_ref().map(|u| u.version.as_str()))
}

fn title_for(version: Option<&str>) -> String {
    match version {
        Some(version) => t("tray.update", &[("version", &version)]),
        None => t("tray.checkUpdates", &[]),
    }
}

/// Remembers a tray menu's update item, so a check can retitle it.
pub(crate) fn keep_menu_item(item: MenuItem<Wry>) {
    lock(&MENU_ITEMS).push(item);
}

/// The language changed: every tray menu's update item says the same in the new one.
pub(crate) fn relabel(app: &AppHandle) {
    let version = lock(&PENDING).as_ref().map(|u| u.version.clone());
    retitle_menu(app, version.as_deref());
}

/// Retitles every tray menu's update item, on the main thread, without waiting.
fn retitle_menu(app: &AppHandle, version: Option<&str>) {
    let title = title_for(version);
    let items = lock(&MENU_ITEMS).clone();
    let _ = app.run_on_main_thread(move || {
        for item in items {
            let _ = item.set_text(&title);
        }
    });
}

/// The tray item: shows the panel on its update card, which checks if none is waiting.
pub(crate) fn open_from_tray(app: &AppHandle) {
    let _ = crate::window::show_panel(app);
    let _ = app.emit("tray-update", ());
}

/// Pages that open from the panel: Tokai's site, and GitHub (release pages,
/// issues and the contributors thanked in the notes). Mirrors `canOpen` in updates.ts.
const OPENABLE: [&str; 2] = ["https://rsaz.github.io/tokai/", "https://github.com/"];

fn openable(url: &str) -> bool {
    OPENABLE.iter().any(|prefix| url.starts_with(prefix)) && !url.contains(char::is_whitespace)
}

/// Opens a page in the browser: only Tokai's site and GitHub.
pub(crate) fn open_page(app: &AppHandle, url: &str) -> Result<(), String> {
    if !openable(url) {
        return Err("Only Tokai's site and GitHub open from here.".into());
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Whether pacman installed the running binary (the AUR's `tokai-bin`).
mod pacman {
    /// Pacman's record of installed packages: one folder per package.
    #[cfg(target_os = "linux")]
    const LOCAL_DB: &str = "/var/lib/pacman/local";

    /// Reads only the database folders named `tokai*`: a plain file lookup,
    /// no `pacman -Qo` process, so it is cheap on the main thread. Debian,
    /// Fedora and every other distro have no such folder and answer false.
    #[cfg(target_os = "linux")]
    pub(super) fn owns_this_binary() -> bool {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let Ok(entries) = std::fs::read_dir(LOCAL_DB) else {
            return false;
        };
        entries.flatten().any(|entry| {
            entry.file_name().to_string_lossy().starts_with("tokai")
                && std::fs::read_to_string(entry.path().join("files"))
                    .is_ok_and(|files| lists(&files, &exe.to_string_lossy()))
        })
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn owns_this_binary() -> bool {
        false
    }

    /// Whether a package's `files` record (`%FILES%`, then one path per line
    /// without the leading `/`) lists `exe`.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(super) fn lists(files: &str, exe: &str) -> bool {
        let exe = exe.trim_start_matches('/');
        !exe.is_empty() && files.lines().any(|line| line == exe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_release_package_can_install_and_a_dev_build_cannot() {
        for kind in ["appimage", "deb", "rpm", "nsis", "msi", "app"] {
            assert!(kind_for(Some(kind)).can_install, "{kind}");
        }
        assert!(!kind_for(None).can_install);
        assert_eq!(kind_for(Some("snap")).kind, "none");
    }

    #[test]
    fn a_pacman_copy_checks_but_leaves_installing_to_the_system() {
        let kind = kind_for(Some("pacman"));
        assert_eq!(kind.kind, "pacman");
        assert!(!kind.can_install);
        assert!(kind.note.contains("yay -Syu"));
    }

    #[test]
    fn pacman_owns_only_the_exact_path_it_lists() {
        let files = "%FILES%\nusr/\nusr/bin/\nusr/bin/tokai\nusr/share/applications/Tokai.desktop\n\n%BACKUP%\n";
        assert!(pacman::lists(files, "/usr/bin/tokai"));
        assert!(!pacman::lists(files, "/usr/bin/tok"));
        assert!(!pacman::lists(files, "/home/me/.local/bin/tokai"));
        assert!(!pacman::lists(files, ""));
        assert!(!pacman::lists("", "/usr/bin/tokai"));
    }

    #[test]
    fn linux_packages_say_a_password_is_asked() {
        assert!(kind_for(Some("deb")).note.contains("password"));
        assert!(!kind_for(Some("appimage")).note.contains("password"));
    }

    #[test]
    fn errors_are_said_plainly() {
        assert!(friendly("signature verification failed").contains("signature"));
        assert!(friendly("error sending request: dns error").contains("could not be reached"));
        assert!(friendly("something odd").starts_with("The update failed"));
    }

    #[test]
    fn only_tokai_pages_and_github_open() {
        assert!(openable("https://rsaz.github.io/tokai/whats-new/#v1.9.0"));
        assert!(openable("https://github.com/jonit-dev"));
        assert!(!openable("https://rsaz.github.io.evil.example/"));
        assert!(!openable("http://github.com/rsaz/tokai"));
        assert!(!openable("file:///etc/passwd"));
    }

    #[test]
    fn nothing_waiting_means_check() {
        assert_eq!(menu_title(), "Check for updates…");
    }
}
