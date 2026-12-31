//! Where other tools keep their files, per OS.
//!
//! | | Linux | macOS | Windows |
//! |---|---|---|---|
//! | home | `$HOME` | `$HOME` | `%USERPROFILE%` |
//! | config | `~/.config` | `~/Library/Application Support` | `%APPDATA%` |
//! | cache | `~/.cache` | `~/Library/Caches` | `%LOCALAPPDATA%` |
//! | state | `~/.local/state` | none | none |

use std::path::PathBuf;

use crate::providers::ProviderError;

/// The user's home folder. Windows has no `HOME`; this uses the real profile folder.
pub(crate) fn home() -> Result<PathBuf, ProviderError> {
    dirs::home_dir().ok_or_else(|| ProviderError::Missing("home folder not found".into()))
}

/// Per-user application config folder (where Cursor keeps `User/globalStorage`).
pub(crate) fn config() -> Option<PathBuf> {
    dirs::config_dir()
}

/// Per-user state folder (`$XDG_STATE_HOME`), Linux only: where Omarchy keeps
/// its agent accounts. macOS and Windows have none, so this is `None` there.
pub(crate) fn state() -> Option<PathBuf> {
    dirs::state_dir()
}

/// A path with the home folder shown as `~`.
pub(crate) fn shown(path: &std::path::Path) -> String {
    let home = home().ok();
    match home.as_deref().and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) => std::path::Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

/// A path typed by the user, with a leading `~` meaning the home folder.
pub(crate) fn expand(typed: &str) -> Option<PathBuf> {
    let typed = typed.trim();
    match typed.strip_prefix('~') {
        Some(rest) => {
            let rest = rest.trim_start_matches(['/', '\\']);
            Some(home().ok()?.join(rest))
        }
        None if typed.is_empty() => None,
        None => Some(PathBuf::from(typed)),
    }
}

/// Per-user local app-data folder: `%LOCALAPPDATA%` on Windows (where
/// installers such as agy's put per-user programs), `~/.local/share` on
/// Linux, `~/Library/Application Support` on macOS.
pub(crate) fn local_data() -> Option<PathBuf> {
    dirs::data_local_dir()
}

/// Tokai's own cache folder.
pub(crate) fn tokai_cache() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("tokai"))
}

/// Writes `bytes` to `path` so only the user can read it (`0600` on Linux and
/// macOS; Windows keeps a profile folder's own access rules), through a
/// temporary file and a rename so a crash never leaves half a file.
pub(crate) fn write_private(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let dir = path.parent().ok_or("no folder for Tokai's files")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    drop(file);
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        // An older file keeps its mode through the rename target; set it again.
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
