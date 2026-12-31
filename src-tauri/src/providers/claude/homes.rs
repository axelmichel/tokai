//! Claude Code config folders: one per sign-in.
//!
//! Claude Code keeps everything for one sign-in in a config folder: `~/.claude`
//! by default, the folder `CLAUDE_CONFIG_DIR` names otherwise. Tokai lists
//! `~/.claude`, `CLAUDE_CONFIG_DIR`, every `~/.claude-*` folder Claude Code has
//! used, and the folders added in Settings, minus the hidden ones.
//!
//! | | `~/.claude` | any other folder |
//! |---|---|---|
//! | sign-in file | `~/.claude/.credentials.json` | `<dir>/.credentials.json` |
//! | macOS Keychain | `Claude Code-credentials` | `Claude Code-credentials-<key>` |
//! | account file | `~/.claude.json` | `<dir>/.claude.json` |
//! | transcripts | `~/.claude/projects`, `~/.config/claude/projects` | `<dir>/projects` |
//!
//! `<key>` is the first 8 hex digits of the SHA-256 of the folder path, the
//! suffix Claude Code gives its Keychain item. Read-only, like every adapter.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::folders::{self, ClaudeFolders};
use crate::providers::{paths, ProviderError};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClaudeHome {
    pub dir: PathBuf,
    /// "" for the default folder, else the folder's Keychain suffix.
    pub key: String,
    /// The folder whose entry shows this sign-in: the first folder signed in
    /// to the same account. Equal to `key` unless two folders share an account.
    pub account: String,
    /// What the panel calls the account: the folder name, or the user's name for it.
    pub label: String,
    /// Hidden in Settings: listed there, read nowhere else.
    pub hidden: bool,
    /// Added in Settings rather than found.
    pub added: bool,
}

impl ClaudeHome {
    pub(crate) fn is_default(&self) -> bool {
        self.key.is_empty()
    }

    /// The provider id the panel and alerts key on. The default keeps the id
    /// Tokai has always used, so remembered alerts carry over.
    pub(crate) fn provider_id(&self) -> String {
        provider_id(&self.account)
    }

    /// `~/.claude.json` for the default folder; Claude Code keeps it inside any other.
    pub(crate) fn claude_json(&self) -> Option<PathBuf> {
        if self.is_default() {
            Some(paths::home().ok()?.join(".claude.json"))
        } else {
            Some(self.dir.join(".claude.json"))
        }
    }

    pub(crate) fn settings_file(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    /// Where this folder's transcripts live, given the home and platform
    /// config folders. The default also has the XDG folders.
    pub(crate) fn roots_in(&self, home: Option<&Path>, config: Option<&Path>) -> Vec<PathBuf> {
        let mut roots = vec![self.dir.join("projects")];
        if self.is_default() {
            roots.extend(config.map(|c| c.join("claude").join("projects")));
            // macOS: config() is Application Support, but ~/.config/claude is used too.
            roots.extend(home.map(|h| h.join(".config").join("claude").join("projects")));
        }
        roots
    }

    /// Claude Code's sign-in for this folder: a file on Linux and Windows, a
    /// Keychain item on macOS (where the first read asks the user to let Tokai use it).
    pub(crate) fn load_credentials(&self) -> Result<Value, ProviderError> {
        let path = self.dir.join(".credentials.json");
        if path.exists() {
            let raw = std::fs::read_to_string(&path)
                .map_err(|e| ProviderError::Io(format!("read {}: {e}", path.display())))?;
            return serde_json::from_str(&raw)
                .map_err(|e| ProviderError::Parse(format!("parse {}: {e}", path.display())));
        }
        for service in self.keychain_services() {
            if let Some(raw) = keychain(&service)? {
                return serde_json::from_str(&raw).map_err(|e| {
                    ProviderError::Parse(format!("parse Claude Code Keychain item: {e}"))
                });
            }
        }
        Err(ProviderError::Missing(format!(
            "missing {}",
            paths::shown(&path)
        )))
    }

    /// The Keychain item names Claude Code may have used for this folder: the
    /// folder as typed, with or without a trailing slash.
    fn keychain_services(&self) -> Vec<String> {
        if self.is_default() {
            return vec!["Claude Code-credentials".into()];
        }
        let typed = self.dir.to_string_lossy().to_string();
        let mut services = vec![format!("Claude Code-credentials-{}", self.key)];
        services.push(format!(
            "Claude Code-credentials-{}",
            key_of(&format!("{typed}/"))
        ));
        services
    }

    /// How to sign this folder in, for a setup note.
    pub(crate) fn login_step(&self) -> String {
        if self.is_default() {
            "claude auth login".into()
        } else {
            format!(
                "CLAUDE_CONFIG_DIR={} claude auth login",
                paths::shown(&self.dir)
            )
        }
    }
}

/// `claude-code` for the default account, `claude-code@<key>` for the others.
pub(crate) fn provider_id(account: &str) -> String {
    if account.is_empty() {
        "claude-code".into()
    } else {
        format!("claude-code@{account}")
    }
}

/// Claude Code's Keychain suffix for a config folder path.
pub(crate) fn key_of(dir: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(dir.as_bytes());
    digest.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

/// macOS only; compiled everywhere so Linux builds type-check it.
fn keychain(service: &str) -> Result<Option<String>, ProviderError> {
    if !cfg!(target_os = "macos") {
        return Ok(None);
    }
    let Some(user) = std::env::var("USER").ok().filter(|u| !u.is_empty()) else {
        return Ok(None);
    };
    crate::providers::secrets::read(service, &user).map_err(|e| {
        ProviderError::Auth(format!(
            "Could not read Claude Code's sign-in from the Keychain ({e}). Allow Tokai to use it."
        ))
    })
}

/// Folders change rarely; every refresh, history read and Checkup shares one scan.
const REUSE_FOR: Duration = Duration::from_secs(30);
static SCAN: Mutex<Option<(Instant, Vec<ClaudeHome>)>> = Mutex::new(None);

/// Every Claude Code folder, hidden ones included, default first.
pub(crate) fn all() -> Vec<ClaudeHome> {
    let mut scan = SCAN.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((at, homes)) = scan.as_ref() {
        if at.elapsed() < REUSE_FOR {
            return homes.clone();
        }
    }
    let homes = paths::home()
        .map(|home| {
            let env = std::env::var_os("CLAUDE_CONFIG_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from);
            let config = paths::config();
            discover(&home, config.as_deref(), env, &folders::load(), &account_id)
        })
        .unwrap_or_default();
    *scan = Some((Instant::now(), homes.clone()));
    homes
}

/// The folders Tokai reads: every one not hidden.
pub(crate) fn shown() -> Vec<ClaudeHome> {
    all().into_iter().filter(|h| !h.hidden).collect()
}

/// The folders whose entries the panel shows: one per account.
pub(crate) fn accounts() -> Vec<ClaudeHome> {
    shown().into_iter().filter(|h| h.key == h.account).collect()
}

/// Settings changed: scan again on the next read.
pub(crate) fn forget_scan() {
    *SCAN.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

/// The account id in a folder's `.claude.json`, if it is signed in.
pub(crate) fn account_id(home: &ClaudeHome) -> Option<String> {
    let raw = std::fs::read_to_string(home.claude_json()?).ok()?;
    let root: Value = serde_json::from_str(&raw).ok()?;
    root.pointer("/oauthAccount/accountUuid")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(String::from)
}

/// The folders under `home`. `account_of` reads a folder's account id.
pub(super) fn discover(
    home: &Path,
    config: Option<&Path>,
    env: Option<PathBuf>,
    prefs: &ClaudeFolders,
    account_of: &dyn Fn(&ClaudeHome) -> Option<String>,
) -> Vec<ClaudeHome> {
    let dot = home.join(".claude");
    let xdg = home.join(".config").join("claude");
    let default_dir = [&dot, &xdg]
        .into_iter()
        .find(|d| d.is_dir())
        .unwrap_or(&dot)
        .clone();
    // Folders the default already reads; naming one again would count it twice.
    let mut taken: Vec<PathBuf> = [
        Some(dot.clone()),
        Some(xdg),
        config.map(|c| c.join("claude")),
    ]
    .into_iter()
    .flatten()
    .map(|d| canonical(&d))
    .collect();

    let mut found: Vec<(PathBuf, bool)> = Vec::new();
    found.extend(env.map(|dir| (dir, false)));
    let mut scanned: Vec<PathBuf> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(".claude-"))
        })
        .filter(|p| p.join(".claude.json").is_file() || p.join("projects").is_dir())
        .collect();
    scanned.sort();
    found.extend(scanned.into_iter().map(|dir| (dir, false)));
    found.extend(
        prefs
            .extra
            .iter()
            .filter_map(|t| paths::expand(t))
            .map(|d| (d, true)),
    );

    let mut homes = Vec::new();
    let default_exists =
        dot.is_dir() || default_dir.is_dir() || home.join(".claude.json").is_file();
    for (dir, added) in found {
        let real = canonical(&dir);
        if taken.contains(&real) || !(added || dir.is_dir()) {
            continue;
        }
        taken.push(real);
        let key = key_of(&dir.to_string_lossy());
        homes.push(home_for(dir, key, added, prefs));
    }
    if default_exists || homes.is_empty() {
        homes.insert(0, home_for(default_dir, String::new(), false, prefs));
    }

    // Two folders signed in to one account show as one entry: the first one's.
    let mut owners: Vec<(String, String)> = Vec::new();
    for home in homes.iter_mut().filter(|h| !h.hidden) {
        let Some(id) = account_of(home) else { continue };
        match owners.iter().find(|(owner, _)| *owner == id) {
            Some((_, key)) => home.account = key.clone(),
            None => owners.push((id, home.key.clone())),
        }
    }
    homes
}

fn home_for(dir: PathBuf, key: String, added: bool, prefs: &ClaudeFolders) -> ClaudeHome {
    let shown = paths::shown(&dir);
    let label = prefs
        .names
        .get(&shown)
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| default_label(&dir, key.is_empty()));
    ClaudeHome {
        hidden: prefs.hidden.contains(&shown),
        account: key.clone(),
        dir,
        key,
        label,
        added,
    }
}

/// `default` for `~/.claude`; `~/.claude-work` is `work`; other folders keep their name.
fn default_label(dir: &Path, is_default: bool) -> String {
    if is_default {
        return "default".into();
    }
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let short = name.trim_start_matches('.');
    let short = short.strip_prefix("claude-").unwrap_or(short);
    if short.is_empty() {
        name
    } else {
        short.to_string()
    }
}

fn canonical(dir: &Path) -> PathBuf {
    std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

#[cfg(test)]
mod tests;
