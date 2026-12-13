//! Follow the Omarchy theme (Settings → Theme → Omarchy).
//!
//! `omarchy-theme-set` stages the chosen theme into
//! `~/.local/state/omarchy/current/theme/` (its palette is `colors.toml`) and
//! then writes the theme's name to `current/theme.name`, last. Tokai reads the
//! palette (only `#rrggbb` values of the keys it uses) and watches `current/`
//! with inotify, so a switch reaches the panel at once without polling. Both
//! are read-only: Tokai adds nothing to Omarchy's theme hooks or templates.
//! Off Linux, and on Linux without Omarchy, there is nothing to read or watch.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;

/// The active Omarchy theme, as the panel receives it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OmarchyTheme {
    /// `theme.name`, e.g. `tokyo-night`.
    pub(crate) name: String,
    /// A light theme (`mode = "light"` or a `light.mode` file): Tokai keeps its last dark look.
    pub(crate) light: bool,
    /// The palette keys Tokai maps, each a checked `#rrggbb`.
    pub(crate) colors: BTreeMap<String, String>,
}

/// The `colors.toml` keys the panel maps onto its own (see `src/lib/omarchyPalette.ts`).
const KEYS: &[&str] = &[
    "background",
    "lighter_background",
    "foreground",
    "light_foreground",
    "bright_foreground",
    "muted",
    "selection",
    "accent",
    "blue",
];

/// Omarchy's state folder for the current theme. Omarchy writes it under
/// `$HOME/.local/state` itself (not `$XDG_STATE_HOME`), so Tokai reads the same.
fn current_dir() -> Option<PathBuf> {
    let home = crate::providers::paths::home().ok()?;
    Some(home.join(".local/state/omarchy/current"))
}

/// The active theme, or `None` without Omarchy (or off Linux). A small file
/// read, fine from a sync command.
pub(crate) fn read() -> Option<OmarchyTheme> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let dir = current_dir()?;
    let raw = std::fs::read_to_string(dir.join("theme/colors.toml")).ok()?;
    let (colors, light_mode) = parse(&raw)?;
    let name = std::fs::read_to_string(dir.join("theme.name"))
        .map(|n| n.trim().to_string())
        .unwrap_or_default();
    Some(OmarchyTheme {
        name,
        light: light_mode || dir.join("theme/light.mode").exists(),
        colors,
    })
}

/// The keys Tokai uses from a `colors.toml`, and whether it says `mode = "light"`.
/// A color that is not exactly `#rrggbb` is left out (themes installed from git
/// are strangers' files, and these values end up in the page's styles).
fn parse(raw: &str) -> Option<(BTreeMap<String, String>, bool)> {
    let doc = raw.parse::<toml_edit::DocumentMut>().ok()?;
    let colors: BTreeMap<String, String> = KEYS
        .iter()
        .filter_map(|key| {
            let value = doc.get(key)?.as_str()?;
            is_hex_color(value).then(|| (key.to_string(), value.to_ascii_lowercase()))
        })
        .collect();
    let light = doc.get("mode").and_then(|m| m.as_str()) == Some("light");
    colors.contains_key("background").then_some((colors, light))
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Sends `omarchy-theme` (the new theme) to the page after each switch. A
/// background thread blocked on inotify; started only when Omarchy's folder is
/// there. If the watch cannot start, the panel still reads the theme at launch.
pub(crate) fn watch(app: tauri::AppHandle) {
    #[cfg(target_os = "linux")]
    {
        let Some(dir) = current_dir().filter(|d| d.is_dir()) else {
            return;
        };
        let spawned = std::thread::Builder::new()
            .name("omarchy-theme".into())
            .spawn(move || {
                use tauri::Emitter;
                let result = inotify::watch(&dir, || {
                    let _ = app.emit("omarchy-theme", read());
                });
                if let Err(e) = result {
                    log!("omarchy theme watch stopped: {e}");
                }
            });
        if let Err(e) = spawned {
            log!("omarchy theme watch did not start: {e}");
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}

#[cfg(target_os = "linux")]
mod inotify {
    use std::ffi::CString;
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    /// Calls `on_switch` each time `theme.name` is written or moved into `dir`.
    /// Returns only on an error.
    pub(super) fn watch(dir: &Path, mut on_switch: impl FnMut()) -> std::io::Result<()> {
        let path = CString::new(dir.as_os_str().as_bytes())?;
        // SAFETY: a plain syscall; the descriptor it returns is owned by `file` below.
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: `fd` is a fresh, valid descriptor nothing else owns; `file` closes it on drop.
        let mut file = unsafe { File::from_raw_fd(fd) };
        // SAFETY: `fd` is valid and `path` is a NUL-terminated string that outlives the call.
        let wd = unsafe {
            libc::inotify_add_watch(fd, path.as_ptr(), libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO)
        };
        if wd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut buf = [0u8; 4096];
        loop {
            let n = file.read(&mut buf)?;
            if names(&buf[..n]).any(|name| name == b"theme.name") {
                on_switch();
            }
        }
    }

    /// The file names in a buffer of inotify events: each a 16-byte header
    /// (watch, mask, cookie, name length, native-endian) and a NUL-padded name.
    pub(super) fn names(buf: &[u8]) -> impl Iterator<Item = &[u8]> {
        const HEADER: usize = 16;
        let mut at = 0;
        std::iter::from_fn(move || {
            let header = buf.get(at..at + HEADER)?;
            let len = u32::from_ne_bytes(header[12..16].try_into().ok()?) as usize;
            let name = buf.get(at + HEADER..at + HEADER + len)?;
            at += HEADER + len;
            let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            Some(&name[..end])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKYO: &str = r##"mode = "dark"

accent = "#7aa2f7"
selection = "#292e42"
muted = "#414868"
background = "#1a1b26"
lighter_background = "#24283b"
foreground = "#a9b1d6"
bright_foreground = "#C0CAF5"
red = "#f7768e"
"##;

    #[test]
    fn reads_the_keys_tokai_maps_in_lowercase() {
        let (colors, light) = parse(TOKYO).unwrap();
        assert!(!light);
        assert_eq!(colors["background"], "#1a1b26");
        assert_eq!(colors["bright_foreground"], "#c0caf5");
        assert_eq!(colors["accent"], "#7aa2f7");
        // Keys Tokai does not map are not sent.
        assert!(!colors.contains_key("red"));
    }

    #[test]
    fn a_light_theme_says_so() {
        let raw = TOKYO.replace(r#"mode = "dark""#, r#"mode = "light""#);
        assert!(parse(&raw).unwrap().1);
    }

    #[test]
    fn only_exact_hex_colors_are_kept() {
        let raw = r##"background = "#1a1b26"
accent = "red; background: url(x)"
muted = "#41486"
foreground = "#a9b1d6ff"
selection = 12
"##;
        let (colors, _) = parse(raw).unwrap();
        assert_eq!(colors.keys().collect::<Vec<_>>(), vec!["background"]);
    }

    #[test]
    fn no_background_or_broken_toml_means_no_theme() {
        assert!(parse(r##"accent = "#7aa2f7""##).is_none());
        assert!(parse("background = ").is_none());
        assert!(parse("").is_none());
    }

    /// The real watch on a temp folder: Omarchy's writes in its order (the
    /// generation first, the name last); only the name's write is a switch.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_theme_name_write_is_seen_once() {
        use std::sync::mpsc;
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("tokai-omarchy-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, rx) = mpsc::channel();
        let watched = dir.clone();
        std::thread::spawn(move || {
            let _ = inotify::watch(&watched, || {
                let _ = tx.send(());
            });
        });
        std::thread::sleep(Duration::from_millis(100));
        std::fs::write(dir.join("theme.generation"), "2\n").unwrap();
        std::fs::write(dir.join("theme.name"), "gruvbox\n").unwrap();
        assert!(
            rx.recv_timeout(Duration::from_secs(2)).is_ok(),
            "the switch is seen"
        );
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "and only once"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn inotify_event_names_are_split_and_unpadded() {
        fn event(name: &str, padded: usize) -> Vec<u8> {
            let mut e = Vec::new();
            for field in [1u32, 8, 0, padded as u32] {
                e.extend_from_slice(&field.to_ne_bytes());
            }
            let mut n = name.as_bytes().to_vec();
            n.resize(padded, 0);
            e.extend(n);
            e
        }
        let mut buf = event("theme.generation", 32);
        buf.extend(event("theme.name", 16));
        let names: Vec<&[u8]> = inotify::names(&buf).collect();
        assert_eq!(
            names,
            vec![b"theme.generation".as_slice(), b"theme.name".as_slice()]
        );
        // A cut-off event ends the list instead of reading past the buffer.
        assert_eq!(inotify::names(&buf[..20]).count(), 0);
    }
}
