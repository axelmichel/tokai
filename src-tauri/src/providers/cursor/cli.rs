//! Cursor's sign-in as its command-line agent keeps it, for machines with the
//! CLI and no IDE (or an IDE left signed out or uninstalled).
//!
//! - **Cursor CLI** (`agent`, `cursor-agent`): `auth.json` in `%APPDATA%\Cursor`
//!   (Windows), `$XDG_CONFIG_HOME/cursor` (Linux, else `~/.config/cursor`) or
//!   `~/.cursor` (macOS). The file holds the tokens, or only
//!   `{"storedIn":"os-secret-store"}` with them kept in:
//!   - Windows: `auth.dpapi` beside it, `{"version":1,"dpapi":"<base64>"}`,
//!     protected for the signed-in user (DPAPI), holding the same JSON.
//!     (`CURSOR_CLI_WINDOWS_CREDENTIAL_MANAGER=1` moves it to the Windows
//!     PasswordVault instead, which Tokai does not read.)
//!   - Linux: the Secret Service item `service` = `cursor-credentials`,
//!     `account` = `cursor-user`, holding the same JSON.
//!   - macOS: the Keychain, where the CLI keeps no file at all: service
//!     `cursor-access-token`, account `cursor-user`, holding the token.
//! - **Grok host** (what `agent` runs after Cursor switched the CLI to it):
//!   `$GROK_HOME/auth.json`, else `~/.grok/auth.json`, the `key` of its
//!   `cursor::session` entry.
//!
//! Read-only, like every sign-in Tokai reads: the CLI and Grok rotate these
//! tokens themselves, so Tokai never refreshes or writes them.

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::Value;

use super::sign_in::Found;
use crate::providers::{paths, ProviderError};

/// What the Cursor CLI's `auth.json` says.
pub(super) enum CliFile {
    /// The answer, from the file alone.
    Done(Found),
    /// The tokens are in the OS secret store: [`cursor_cli_store`] reads them.
    InStore,
}

/// The Cursor CLI's sign-in from its file, without touching the secret store.
pub(super) fn cursor_cli() -> CliFile {
    let Some(path) = auth_path() else {
        return CliFile::Done(Found::Absent);
    };
    match std::fs::read(&path) {
        Ok(bytes) => from_auth_file(&bytes),
        // On macOS the CLI keeps no file by default; its settings file says it
        // is installed.
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if cfg!(target_os = "macos") && installed_without_file() {
                CliFile::InStore
            } else {
                CliFile::Done(Found::Absent)
            }
        }
        Err(err) => CliFile::Done(Found::Unreadable(ProviderError::Io(format!(
            "could not read the Cursor CLI's sign-in: {err}"
        )))),
    }
}

/// `auth.json`'s place: the CLI's `getAuthFilePath` for its `cursor` domain.
fn auth_path() -> Option<PathBuf> {
    if cfg!(windows) {
        paths::config().map(|dir| dir.join("Cursor").join("auth.json"))
    } else if cfg!(target_os = "macos") {
        paths::home()
            .ok()
            .map(|home| home.join(".cursor").join("auth.json"))
    } else {
        paths::config().map(|dir| dir.join("cursor").join("auth.json"))
    }
}

fn installed_without_file() -> bool {
    paths::home().is_ok_and(|home| home.join(".cursor").join("cli-config.json").is_file())
}

/// The tokens the CLI stores, in its file or as its secret-store item. Only
/// the access token is read.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct CliAuth {
    access_token: Option<String>,
    stored_in: Option<String>,
    signed_out: Option<bool>,
}

fn from_auth_file(bytes: &[u8]) -> CliFile {
    let Ok(auth) = serde_json::from_slice::<CliAuth>(bytes) else {
        return CliFile::Done(Found::Unreadable(ProviderError::Parse(
            "the Cursor CLI's auth.json does not parse".into(),
        )));
    };
    if auth.stored_in.as_deref() == Some("os-secret-store") && auth.signed_out != Some(true) {
        return match token_of(&auth) {
            Some(token) => CliFile::Done(Found::Token(token)),
            None => CliFile::InStore,
        };
    }
    CliFile::Done(found_in(&auth))
}

fn token_of(auth: &CliAuth) -> Option<String> {
    let token = auth.access_token.as_deref()?.trim();
    (!token.is_empty()).then(|| token.to_string())
}

fn found_in(auth: &CliAuth) -> Found {
    match token_of(auth) {
        Some(token) if auth.signed_out != Some(true) => Found::Token(token),
        // Signed out, or only an API key (which the dashboard calls refuse).
        _ => Found::SignedOut,
    }
}

/// The secret-store item: the same JSON as the file.
#[cfg(any(windows, target_os = "linux", test))]
fn from_store_item(text: &str) -> Found {
    serde_json::from_str::<CliAuth>(text).map_or_else(
        |_| {
            Found::Unreadable(ProviderError::Parse(
                "the Cursor CLI's stored sign-in does not parse".into(),
            ))
        },
        |auth| found_in(&auth),
    )
}

/// Windows: `auth.dpapi` beside `auth.json`, opened with DPAPI.
#[cfg(windows)]
pub(super) fn cursor_cli_store() -> Found {
    let Some(path) = auth_path().map(|p| p.with_file_name("auth.dpapi")) else {
        return Found::Absent;
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Found::Unreadable(ProviderError::Auth(
                "The Cursor CLI keeps its sign-in in the Windows PasswordVault, which Tokai does not read. Sign the CLI in without CURSOR_CLI_WINDOWS_CREDENTIAL_MANAGER, or open Cursor.".into(),
            ))
        }
        Err(err) => {
            return Found::Unreadable(ProviderError::Io(format!(
                "could not read the Cursor CLI's auth.dpapi: {err}"
            )))
        }
    };
    dpapi_item(&text).map_or_else(
        || {
            Found::Unreadable(ProviderError::Auth(
                "Windows would not open the Cursor CLI's saved sign-in. Run agent login again."
                    .into(),
            ))
        },
        |item| from_store_item(&item),
    )
}

/// `{"version":1,"dpapi":"<base64>"}` → the protected JSON, in memory only.
#[cfg(windows)]
fn dpapi_item(text: &str) -> Option<String> {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    let file: Value = serde_json::from_str(text).ok()?;
    if file.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let blob = STANDARD.decode(file.get("dpapi")?.as_str()?).ok()?;
    String::from_utf8(crate::providers::os_crypt::dpapi_unprotect(&blob)?).ok()
}

/// Linux: the Secret Service item the CLI labels "Cursor CLI credentials".
#[cfg(target_os = "linux")]
pub(super) fn cursor_cli_store() -> Found {
    let attributes = [
        ("service", "cursor-credentials"),
        ("account", "cursor-user"),
    ];
    match crate::providers::secrets::find(&attributes) {
        Ok(items) => items
            .first()
            .map_or(Found::SignedOut, |item| from_store_item(&String::from_utf8_lossy(item))),
        Err(err) if err.contains("locked") => Found::Unreadable(ProviderError::Auth(
            "Your keyring is locked; unlock it (log in again) and Tokai reads the Cursor CLI on its next refresh.".into(),
        )),
        Err(err) => Found::Unreadable(ProviderError::Io(format!(
            "could not read the Cursor CLI's sign-in from the keyring: {err}"
        ))),
    }
}

/// macOS: the Keychain item holding the access token itself.
#[cfg(target_os = "macos")]
pub(super) fn cursor_cli_store() -> Found {
    match crate::providers::secrets::read("cursor-access-token", "cursor-user") {
        Ok(Some(token)) if !token.trim().is_empty() => Found::Token(token.trim().to_string()),
        Ok(_) => Found::SignedOut,
        Err(_) => Found::Unreadable(ProviderError::Auth(
            "macOS did not let Tokai read the Cursor CLI's sign-in in your Keychain. Choose Always Allow when it asks, and Tokai reads it on its next refresh.".into(),
        )),
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub(super) fn cursor_cli_store() -> Found {
    Found::Absent
}

/// The Grok host's Cursor sign-in.
pub(super) fn grok_host() -> Found {
    let dir = std::env::var_os("GROK_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| paths::home().ok().map(|home| home.join(".grok")));
    let Some(path) = dir.map(|dir| dir.join("auth.json")) else {
        return Found::Absent;
    };
    match std::fs::read(&path) {
        Ok(bytes) => from_grok_file(&bytes),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Found::Absent,
        Err(err) => Found::Unreadable(ProviderError::Io(format!(
            "could not read Grok's sign-in: {err}"
        ))),
    }
}

/// Only the `cursor::session` entry counts: Grok signed in another way is
/// not a Cursor sign-in.
fn from_grok_file(bytes: &[u8]) -> Found {
    let Ok(file) = serde_json::from_slice::<Value>(bytes) else {
        return Found::Unreadable(ProviderError::Parse(
            "Grok's auth.json does not parse".into(),
        ));
    };
    let Some(session) = file.get("cursor::session") else {
        return Found::Absent;
    };
    match session.get("key").and_then(Value::as_str).map(str::trim) {
        Some(token) if !token.is_empty() => Found::Token(token.to_string()),
        _ => Found::SignedOut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(found: &Found) -> Option<&str> {
        match found {
            Found::Token(token) => Some(token),
            _ => None,
        }
    }

    #[test]
    fn the_cli_file_holds_tokens_or_points_at_the_secret_store() {
        let file = |json: &str| from_auth_file(json.as_bytes());
        let CliFile::Done(found) = file(r#"{"accessToken":"a.b.c","refreshToken":"r"}"#) else {
            panic!("tokens in the file need no secret store");
        };
        assert_eq!(token(&found), Some("a.b.c"));
        assert!(matches!(
            file(r#"{"storedIn":"os-secret-store"}"#),
            CliFile::InStore
        ));
        for signed_out in [
            r#"{"signedOut":true}"#,
            r#"{"storedIn":"os-secret-store","signedOut":true}"#,
            r#"{"apiKey":"key_1"}"#,
            r#"{"accessToken":"  "}"#,
        ] {
            assert!(
                matches!(file(signed_out), CliFile::Done(Found::SignedOut)),
                "{signed_out}"
            );
        }
        assert!(matches!(
            file("{not json"),
            CliFile::Done(Found::Unreadable(ProviderError::Parse(_)))
        ));
    }

    #[test]
    fn the_secret_store_item_is_the_same_json() {
        assert_eq!(
            token(&from_store_item(
                r#"{"accessToken":"x.y.z","refreshToken":"r"}"#
            )),
            Some("x.y.z")
        );
        assert!(matches!(from_store_item("{}"), Found::SignedOut));
        assert!(matches!(from_store_item("garbage"), Found::Unreadable(_)));
    }

    #[test]
    fn grok_counts_only_its_cursor_session() {
        let grok = |json: &str| from_grok_file(json.as_bytes());
        let found = grok(r#"{"cursor::session":{"key":"g.h.i","auth_mode":"oidc"}}"#);
        assert_eq!(token(&found), Some("g.h.i"));
        assert!(matches!(
            grok(r#"{"xai::session":{"key":"k"}}"#),
            Found::Absent
        ));
        assert!(matches!(
            grok(r#"{"cursor::session":{"key":""}}"#),
            Found::SignedOut
        ));
        assert!(matches!(grok("{"), Found::Unreadable(_)));
    }

    /// Every place on this computer, read for real (TOKAI_LIVE_TESTS=1). Logs
    /// what each holds and when its token expires, never the token.
    #[test]
    fn reads_this_computers_cli_sign_ins() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        let describe = |found: &Found| match found {
            Found::Token(token) => format!(
                "token, exp {:?}",
                crate::providers::jwt::exp_ms(token).map(|ms| ms / 1000)
            ),
            other => format!("{other:?}"),
        };
        log!("grok host: {}", describe(&grok_host()));
        match cursor_cli() {
            CliFile::Done(found) => log!("cursor cli file: {}", describe(&found)),
            CliFile::InStore => log!("cursor cli store: {}", describe(&cursor_cli_store())),
        }
    }

    /// The Windows file the CLI writes, opened with this user's DPAPI.
    #[cfg(windows)]
    #[test]
    fn a_damaged_dpapi_file_opens_to_nothing() {
        assert_eq!(dpapi_item(r#"{"version":2,"dpapi":"AAAA"}"#), None);
        assert_eq!(dpapi_item(r#"{"version":1,"dpapi":"AAAA"}"#), None);
        assert_eq!(dpapi_item("nope"), None);
    }
}
