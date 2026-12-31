//! The Claude desktop app's own sign-in, for people who use the app and not
//! Claude Code. The app does not share `~/.claude`: it keeps its OAuth tokens
//! in its `config.json` under `oauth:tokenCacheV2`, encrypted with Electron's
//! safeStorage (`providers::os_crypt`).
//!
//! The decrypted cache maps `acct:<account>|<org>:…:<scopes>` to `{token,
//! expiresAt, subscriptionType, rateLimitTier, …}`. Only an entry with the
//! `user:profile` scope can read the usage endpoint (an inference-only token
//! is refused), and of those the one that expires last is used.
//!
//! The app's folder: `%LOCALAPPDATA%\Claude-Data\claude_*` (the Microsoft
//! Store build), `%APPDATA%\Claude` (the installer build), `~/Library/
//! Application Support/Claude` (macOS), `~/.config/Claude` (Linux builds).
//! Read-only: Tokai never refreshes the app's token or writes its files.

use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

use crate::providers::{os_crypt, paths, ProviderError};

const CACHE_KEY: &str = "oauth:tokenCacheV2";
const UNREADABLE: &str =
    "The Claude app keeps its sign-in encrypted on this computer, and Tokai could not read it.";

/// What the app's folders held.
pub(super) enum App {
    Absent,
    SignedOut,
    /// A sign-in in Claude Code's credentials shape, and whether it expired.
    Token {
        root: Value,
        expired: bool,
    },
    Unreadable(ProviderError),
    /// Signed in to an account another folder holds (`sign_in::load`): not this one's.
    Elsewhere,
}

/// Whether the app has left a folder here, without reading its sign-in.
pub(super) fn installed() -> bool {
    !data_dirs().is_empty()
}

/// The app's sign-in: a working one before an expired one, before a reason.
pub(super) fn read(now_ms: u64) -> App {
    let mut best = App::Absent;
    for dir in data_dirs() {
        let found = read_dir(&dir, now_ms);
        if rank(&found) > rank(&best) {
            best = found;
        }
    }
    best
}

fn rank(app: &App) -> u8 {
    match app {
        App::Absent | App::Elsewhere => 0,
        App::SignedOut => 1,
        App::Unreadable(_) => 2,
        App::Token { expired: true, .. } => 3,
        App::Token { expired: false, .. } => 4,
    }
}

fn read_dir(dir: &Path, now_ms: u64) -> App {
    let Ok(text) = std::fs::read_to_string(dir.join("config.json")) else {
        return App::Absent;
    };
    let Some(sealed) = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|config| config.get(CACHE_KEY)?.as_str().map(str::to_string))
    else {
        return App::SignedOut;
    };
    let Ok(payload) = STANDARD.decode(sealed.trim()) else {
        return App::Unreadable(ProviderError::Auth(format!(
            "{UNREADABLE} It uses a storage format Tokai does not know yet."
        )));
    };
    let key = os_crypt::App {
        name: "the Claude app",
        dir,
        keychain_service: "Claude Safe Storage",
        keychain_accounts: &["Claude", "Claude Key"],
        linux_apps: &["claude", "Claude"],
    };
    match os_crypt::decrypt(&payload, &key) {
        Ok(cache) => from_cache(&cache, now_ms),
        Err(why) => App::Unreadable(ProviderError::Auth(format!("{UNREADABLE} {why}"))),
    }
}

/// The usable entry of the decrypted token cache, as Claude Code's
/// `{"claudeAiOauth": {…}}` so the usage read treats both alike.
fn from_cache(cache: &str, now_ms: u64) -> App {
    let Ok(Value::Object(entries)) = serde_json::from_str::<Value>(cache) else {
        return App::Unreadable(ProviderError::Parse(
            "the Claude app's sign-in does not parse".into(),
        ));
    };
    let best = entries
        .iter()
        .filter(|(key, _)| key.contains("user:profile"))
        .filter_map(|(key, entry)| {
            let token = entry.get("token")?.as_str().filter(|t| !t.is_empty())?;
            let expires = entry.get("expiresAt").and_then(Value::as_u64).unwrap_or(0);
            Some((key, entry, token, expires))
        })
        .max_by_key(|(_, _, _, expires)| *expires);
    let Some((key, entry, token, expires)) = best else {
        return App::SignedOut;
    };
    let account = key
        .strip_prefix("acct:")
        .and_then(|rest| rest.split('|').next())
        .unwrap_or("");
    let root = json!({ "claudeAiOauth": {
        "accessToken": token,
        "expiresAt": expires,
        "subscriptionType": entry.get("subscriptionType").cloned().unwrap_or(Value::Null),
        "rateLimitTier": entry.get("rateLimitTier").cloned().unwrap_or(Value::Null),
        "accountUuid": account,
    }});
    App::Token {
        root,
        expired: expires <= now_ms,
    }
}

/// The app's data folders on this computer that hold a `config.json`.
fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        if let Some(local) = paths::local_data() {
            // The Microsoft Store build: Claude-Data\claude_<publisher id>.
            dirs.extend(children(&local.join("Claude-Data"), "claude_"));
            for package in children(&local.join("Packages"), "Claude_") {
                dirs.push(package.join("LocalCache").join("Roaming").join("Claude"));
            }
        }
    }
    // %APPDATA%\Claude, ~/Library/Application Support/Claude, ~/.config/Claude.
    dirs.extend(paths::config().map(|config| config.join("Claude")));
    dirs.retain(|dir| dir.join("config.json").is_file());
    dirs
}

fn children(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .map(|e| e.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn cache(entries: &[(&str, &str, u64)]) -> String {
        let map: serde_json::Map<String, Value> = entries
            .iter()
            .map(|(scopes, token, exp)| {
                (
                    format!("acct:acc-1|org-1:client:https://api.anthropic.com:{scopes}"),
                    json!({ "token": token, "expiresAt": exp, "subscriptionType": "max",
                            "rateLimitTier": "default_claude_max_20x" }),
                )
            })
            .collect();
        Value::Object(map).to_string()
    }

    #[test]
    fn uses_the_profile_entry_that_expires_last() {
        let text = cache(&[
            ("user:inference", "inference-only", NOW + 9_000_000),
            (
                "user:inference user:profile user:sessions:claude_code",
                "older",
                NOW + 1_000,
            ),
            ("user:profile", "newer", NOW + 5_000),
        ]);
        let App::Token { root, expired } = from_cache(&text, NOW) else {
            panic!("a profile entry is there");
        };
        assert!(!expired);
        assert_eq!(root["claudeAiOauth"]["accessToken"], "newer");
        assert_eq!(root["claudeAiOauth"]["accountUuid"], "acc-1");
        assert_eq!(root["claudeAiOauth"]["subscriptionType"], "max");
    }

    #[test]
    fn an_inference_only_or_empty_cache_is_signed_out() {
        let only_inference = cache(&[("user:inference", "t", NOW + 1_000)]);
        assert!(matches!(from_cache(&only_inference, NOW), App::SignedOut));
        assert!(matches!(from_cache("{}", NOW), App::SignedOut));
        assert!(matches!(from_cache("[1]", NOW), App::Unreadable(_)));
    }

    #[test]
    fn an_expired_entry_is_kept_and_marked() {
        let text = cache(&[("user:profile", "old", NOW - 1)]);
        assert!(matches!(
            from_cache(&text, NOW),
            App::Token { expired: true, .. }
        ));
    }

    /// The app's real folder on this computer (TOKAI_LIVE_TESTS=1): what it
    /// holds and when it expires, never the token.
    #[test]
    fn reads_this_computers_claude_app() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        log!("claude app folders: {}", data_dirs().len());
        match read(crate::providers::timefmt::now_unix_ms()) {
            App::Token { root, expired } => log!(
                "claude app: token, expired={expired}, expiresAt={}",
                root["claudeAiOauth"]["expiresAt"]
            ),
            App::Absent | App::Elsewhere => log!("claude app: absent"),
            App::SignedOut => log!("claude app: signed out"),
            App::Unreadable(err) => log!("claude app: unreadable: {err}"),
        }
    }
}
