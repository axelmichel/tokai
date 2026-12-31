//! Where Codex keeps the sign-in it uses now, Omarchy's accounts included (#106).
//!
//! Omarchy can hold several Codex sign-ins. The first stays in `~/.codex`;
//! each added one gets a folder of its own under
//! `$XDG_STATE_HOME/omarchy/agents/accounts/codex/<id>/` holding only its
//! `auth.json` (sessions, `config.toml` and the rest link back to `~/.codex`).
//! Omarchy starts Codex with `CODEX_HOME` set to the active account's folder,
//! so Tokai, opened from the launcher without it, would read the first
//! account while sessions spend another. This finds the folder Codex runs in
//! from Omarchy's account list, `accounts/codex.json`, the way Omarchy's own
//! `omarchy-agent-account-home codex` does. The list is only read, never
//! written; with no list (every system but Omarchy) nothing changes, and
//! macOS and Windows have no state folder to look in at all.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::providers::ProviderError;

/// `CODEX_HOME` when Tokai was started with it, else the active Omarchy
/// account's folder, else `~/.codex`. On Windows, when `~/.codex` holds
/// no sign-in (no `auth.json` and nothing in Credential Manager), a
/// signed-in Codex inside a running WSL distro (`wsl.rs`). History reads
/// the same folder.
pub(crate) fn codex_home() -> Result<PathBuf, ProviderError> {
    if let Some(dir) = std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    if let Some(dir) = active_home() {
        return Ok(dir);
    }
    let default = crate::providers::paths::home()?.join(".codex");
    if cfg!(windows) && !signed_in_here(&default) {
        if let Some(dir) = super::wsl::signed_in_home() {
            return Ok(dir);
        }
    }
    Ok(default)
}

/// Whether Codex is signed in in this folder: its `auth.json`, or its entry
/// in the credential store (keyring mode). A store that cannot be read counts
/// as signed in, so its error shows rather than another sign-in's figures.
fn signed_in_here(home: &Path) -> bool {
    let store =
        || crate::providers::secrets::read(super::KEYRING_SERVICE, &super::keyring_account(home));
    signed_in(home.join("auth.json").is_file(), store)
}

fn signed_in(file: bool, store: impl FnOnce() -> Result<Option<String>, String>) -> bool {
    file || !matches!(store(), Ok(None))
}

/// The active added account's folder, or `None` for `~/.codex` (no list,
/// the first account active, a list Tokai cannot follow, or a folder that
/// is gone).
fn active_home() -> Option<PathBuf> {
    let list = crate::providers::paths::state()?.join("omarchy/agents/accounts/codex.json");
    let raw = std::fs::read_to_string(list).ok()?;
    active_home_in(&raw).filter(|home| home.is_dir())
}

/// The same choice as `omarchy-agent-account-home codex`: the account named by
/// `active` (`main` when missing; `primary` names the first sign-in), else the
/// first account. The first sign-in, or an account without a `home`, means
/// `~/.codex`. A malformed list (where Omarchy falls back to its slower
/// reader) also keeps `~/.codex`.
fn active_home_in(raw: &str) -> Option<PathBuf> {
    let root: Value = serde_json::from_str(raw).ok()?;
    let accounts = root.get("accounts")?.as_array()?;
    let valid = |a: &Value| {
        a.get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.is_empty())
    };
    if !accounts.iter().all(valid) {
        return None;
    }
    let is_primary = |a: &Value| a.get("primary").and_then(Value::as_bool) == Some(true);
    let primary = accounts.iter().find(|a| is_primary(a))?;
    let wanted = root.get("active").and_then(Value::as_str).unwrap_or("main");
    let active = accounts
        .iter()
        .find(|a| a.get("id").and_then(Value::as_str) == Some(wanted))
        .or((wanted == "primary").then_some(primary))
        .or(accounts.first())?;
    if is_primary(active) {
        return None;
    }
    let home = active
        .get("home")
        .and_then(Value::as_str)
        .filter(|h| !h.is_empty())?;
    Some(Path::new(home).to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codex in WSL is looked for only when this folder has no sign-in at all:
    /// a keyring-mode sign-in has no auth.json but must still win.
    #[test]
    fn a_keyring_sign_in_keeps_codex_on_windows() {
        let unused = || -> Result<Option<String>, String> { panic!("the file already answers") };
        assert!(signed_in(true, unused));
        assert!(signed_in(false, || Ok(Some("{}".into()))));
        assert!(signed_in(false, || Err("store locked".into())));
        assert!(!signed_in(false, || Ok(None)));
    }

    const WORK: &str = "/home/me/.local/state/omarchy/agents/accounts/codex/work";

    fn list(active: &str) -> String {
        format!(
            r#"{{"active": {active}, "threshold": 95, "accounts": [
                {{"id": "main", "label": "Main", "primary": true, "home": "/home/me/.codex"}},
                {{"id": "work", "label": "Work", "home": "{WORK}"}}
            ]}}"#
        )
    }

    #[test]
    fn an_added_account_reads_its_own_folder() {
        assert_eq!(
            active_home_in(&list(r#""work""#)),
            Some(PathBuf::from(WORK))
        );
    }

    #[test]
    fn the_first_sign_in_keeps_dot_codex() {
        assert_eq!(active_home_in(&list(r#""main""#)), None);
        assert_eq!(active_home_in(&list(r#""primary""#)), None);
        // No `active` means `main`.
        let no_active = list(r#""main""#).replace(r#""active": "main", "#, "");
        assert_eq!(active_home_in(&no_active), None);
    }

    #[test]
    fn an_unknown_active_id_falls_to_the_first_account() {
        assert_eq!(active_home_in(&list(r#""gone""#)), None);
        let work_first = format!(
            r#"{{"active": "gone", "accounts": [
                {{"id": "work", "home": "{WORK}"}},
                {{"id": "main", "primary": true}}
            ]}}"#
        );
        assert_eq!(active_home_in(&work_first), Some(PathBuf::from(WORK)));
    }

    #[test]
    fn an_added_account_without_a_home_means_dot_codex() {
        let raw = r#"{"active": "work", "accounts": [
            {"id": "main", "primary": true}, {"id": "work", "home": ""}
        ]}"#;
        assert_eq!(active_home_in(raw), None);
    }

    #[test]
    fn a_list_tokai_cannot_follow_keeps_dot_codex() {
        for raw in [
            "",
            "not json",
            "[]",
            r#"{"active": "work"}"#,
            r#"{"active": "work", "accounts": {}}"#,
            // No primary account.
            r#"{"active": "work", "accounts": [{"id": "work", "home": "/x"}]}"#,
            // An entry without an id.
            r#"{"active": "work", "accounts": [{"id": "main", "primary": true}, {"home": "/x"}]}"#,
        ] {
            assert_eq!(active_home_in(raw), None, "{raw}");
        }
    }
}
