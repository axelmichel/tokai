//! Restarting an AppImage (#113). Tauri's restart starts the new AppImage with
//! this process's environment, which the old AppImage's AppRun pointed into its
//! mount (`LD_LIBRARY_PATH`, `GTK_PATH`, `XDG_DATA_DIRS`, …). Whatever starts
//! next loads the old AppImage's libraries: AppImageLauncher, which opens
//! AppImages on many Arch systems, crashed on its `libxkbcommon`, and Tokai
//! never came back. So the new one starts with the environment as it was
//! before the old AppImage ran.

use std::process::{Command, Stdio};

use tauri::AppHandle;

/// Set by the AppImage runtime and AppRun for the copy that is running.
const OWN: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

/// Starts the new AppImage and exits. Returns only if it could not start,
/// and the caller falls back to Tauri's restart.
pub(super) fn restart(app: &AppHandle) {
    let Some(appimage) = std::env::var_os("APPIMAGE") else {
        return;
    };
    let appdir = std::env::var("APPDIR").unwrap_or_default();
    let mut text = Vec::new();
    let mut other = Vec::new();
    for (key, value) in std::env::vars_os() {
        match (key.into_string(), value.into_string()) {
            (Ok(k), Ok(v)) => text.push((k, v)),
            (k, v) => other.push((
                k.unwrap_or_else(|k| k.to_string_lossy().into_owned()),
                v.map(Into::into).unwrap_or_else(|v| v),
            )),
        }
    }
    // The new copy must find no running instance, so the lock goes first,
    // as tauri-plugin-single-instance documents for an exit outside Tauri's.
    tauri_plugin_single_instance::destroy(app);
    let started = Command::new(&appimage)
        .args(std::env::args_os().skip(1))
        .env_clear()
        .envs(clean_env(text, &appdir))
        .envs(other)
        .stdin(Stdio::null())
        .spawn();
    match started {
        Ok(_) => app.exit(0),
        Err(e) => log!("[tokai] could not start the new AppImage: {e}"),
    }
}

/// The environment without this AppImage: its own variables dropped, its
/// mount's entries taken out of `:`-separated lists, and anything else
/// that only pointed into the mount dropped.
pub(super) fn clean_env(vars: Vec<(String, String)>, appdir: &str) -> Vec<(String, String)> {
    let inside = |entry: &str| {
        !appdir.is_empty()
            && (entry == appdir
                || entry
                    .strip_prefix(appdir)
                    .is_some_and(|rest| rest.starts_with('/')))
    };
    vars.into_iter()
        .filter(|(key, _)| !OWN.contains(&key.as_str()))
        .filter_map(|(key, value)| {
            if appdir.is_empty() || !value.contains(appdir) {
                return Some((key, value));
            }
            let kept: Vec<&str> = value.split(':').filter(|e| !inside(e)).collect();
            let left = kept.join(":");
            (value.contains(':') && !left.trim_matches(':').is_empty()).then_some((key, left))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appimage_restarts_without_the_old_mount() {
        let appdir = "/tmp/.mount_tokai_Ab12";
        let vars = [
            ("HOME", "/home/me"),
            ("APPDIR", appdir),
            ("APPIMAGE", "/home/me/Apps/tokai.AppImage"),
            ("ARGV0", "tokai"),
            ("OWD", "/home/me"),
            (
                "PATH",
                "/tmp/.mount_tokai_Ab12/usr/bin:/usr/local/bin:/usr/bin",
            ),
            (
                "XDG_DATA_DIRS",
                "/tmp/.mount_tokai_Ab12/usr/share:/usr/local/share:/usr/share",
            ),
            ("LD_LIBRARY_PATH", "/tmp/.mount_tokai_Ab12/usr/lib"),
            ("GTK_PATH", "/tmp/.mount_tokai_Ab12/usr/lib/gtk-3.0"),
            (
                "GDK_PIXBUF_MODULE_FILE",
                "/tmp/.mount_tokai_Ab12/usr/lib/loaders.cache",
            ),
            // A neighbor's mount whose name starts the same is not ours.
            ("OTHER_PATH", "/tmp/.mount_tokai_Ab123/lib:/opt/x"),
            ("GDK_BACKEND", "x11,wayland"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .to_vec();
        let env = clean_env(vars, appdir);
        let get = |k: &str| {
            env.iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.as_str())
        };
        for gone in [
            "APPDIR",
            "APPIMAGE",
            "ARGV0",
            "OWD",
            "LD_LIBRARY_PATH",
            "GTK_PATH",
            "GDK_PIXBUF_MODULE_FILE",
        ] {
            assert_eq!(get(gone), None, "{gone} kept");
        }
        assert_eq!(get("PATH"), Some("/usr/local/bin:/usr/bin"));
        assert_eq!(get("XDG_DATA_DIRS"), Some("/usr/local/share:/usr/share"));
        assert_eq!(
            get("OTHER_PATH"),
            Some("/tmp/.mount_tokai_Ab123/lib:/opt/x")
        );
        assert_eq!(get("HOME"), Some("/home/me"));
        assert_eq!(get("GDK_BACKEND"), Some("x11,wayland"));
        assert!(
            env.iter()
                .all(|(_, v)| !v.contains("/tmp/.mount_tokai_Ab12/")),
            "{env:?}"
        );
    }

    #[test]
    fn without_a_mount_only_the_appimage_variables_go() {
        let vars = vec![
            ("PATH".to_string(), "/usr/bin".to_string()),
            ("APPIMAGE".to_string(), "/x".to_string()),
        ];
        assert_eq!(
            clean_env(vars, ""),
            vec![("PATH".to_string(), "/usr/bin".to_string())]
        );
    }
}
