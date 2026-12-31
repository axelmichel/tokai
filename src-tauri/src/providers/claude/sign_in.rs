//! Which Claude sign-in Tokai uses for one config folder (`homes.rs`). The
//! folder's Claude Code sign-in (the CLI and its VS Code and JetBrains
//! extensions share it) comes first while it works. The Claude desktop app
//! keeps one sign-in of its own (`desktop.rs`); it stands in for the default
//! folder only, when that folder has none that works. With neither working,
//! the one that is there is still returned so the last figures show with their age.

use serde_json::Value;

use super::desktop::{self, App};
use super::homes::{self, ClaudeHome};
use crate::providers::checks::{self, check};
use crate::providers::timefmt::now_unix_ms;
use crate::providers::{CheckState, ProviderError};

pub(super) const CODE: &str = "Claude Code";
pub(super) const APP: &str = "Claude app";
pub(super) const CODE_EXPIRED: &str =
    "Claude Code's sign-in has expired. Open Claude Code once to refresh it.";
const APP_EXPIRED: &str =
    "The Claude app's sign-in has expired. Open the Claude app once to refresh it.";

/// Where the sign-in in use came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Code,
    App,
}

impl Source {
    /// What an expired sign-in from here says.
    pub(super) fn expired_note(self) -> &'static str {
        match self {
            Self::Code => CODE_EXPIRED,
            Self::App => APP_EXPIRED,
        }
    }
}

/// Claude Code leaves its folder (and `~/.claude.json` for the default) behind once it has run.
fn code_installed(home: &ClaudeHome) -> bool {
    home.dir.exists() || home.claude_json().is_some_and(|json| json.exists())
}

/// The sign-in to read with: `(credentials, where they came from)`.
pub(super) fn load(home: &ClaudeHome) -> Result<(Value, Source), ProviderError> {
    let code = code_credentials(home);
    if !home.is_default() {
        return match code {
            Ok(Some(root)) => Ok((root, Source::Code)),
            Ok(None) => Err(ProviderError::Missing(missing_note(home))),
            Err(err) => Err(err),
        };
    }
    let now = now_unix_ms();
    let code_state = match &code {
        Ok(Some(root)) if root.get("claudeAiOauth").is_none() => CheckState::SignedOut,
        Ok(Some(root)) if token_expired(root) => CheckState::Expired,
        Ok(Some(_)) => CheckState::Ready,
        Ok(None) if code_installed(home) => CheckState::SignedOut,
        Ok(None) => CheckState::NotFound,
        Err(_) => CheckState::Unreadable,
    };
    if code_state == CheckState::Ready {
        let app = if desktop::installed() {
            CheckState::Skipped
        } else {
            CheckState::NotFound
        };
        checks::record(
            "claude",
            vec![check(CODE, CheckState::Used), check(APP, app)],
        );
        return code.map(|root| (root.unwrap_or_default(), Source::Code));
    }
    // The app keeps one sign-in, often another account's (a personal one beside
    // a Team login here): it stands in only for this folder's own account.
    let own = homes::account_id(home).or_else(|| match &code {
        Ok(Some(root)) => oauth_account(root),
        _ => None,
    });
    let app = match desktop::read(now) {
        App::Token { root, .. } if !app_fits(own.as_deref(), oauth_account(&root).as_deref()) => {
            App::Elsewhere
        }
        app => app,
    };
    let app_state = match &app {
        App::Absent => CheckState::NotFound,
        App::Elsewhere => CheckState::Present,
        App::SignedOut => CheckState::SignedOut,
        App::Token { expired: true, .. } => CheckState::Expired,
        App::Token { .. } => CheckState::Used,
        App::Unreadable(_) => CheckState::Unreadable,
    };
    checks::record(
        "claude",
        vec![check(CODE, code_state), check(APP, app_state)],
    );
    match (code, app) {
        (
            _,
            App::Token {
                root,
                expired: false,
            },
        ) => Ok((root, Source::App)),
        // Claude Code's, expired or without a plan login: as before.
        (Ok(Some(root)), _) => Ok((root, Source::Code)),
        (_, App::Token { root, .. }) => Ok((root, Source::App)),
        (Err(err), _) | (_, App::Unreadable(err)) => Err(err),
        _ => Err(ProviderError::Missing(missing_note(home))),
    }
}

/// What to do when no sign-in was found, by what is installed. Only the
/// default folder can fall back to the Claude app.
pub(super) fn missing_note(home: &ClaudeHome) -> String {
    if !home.is_default() {
        let login = home.login_step();
        return if code_installed(home) {
            format!("Claude Code is not signed in here. Run {login}.")
        } else {
            format!("Install Claude Code, then run {login}.")
        };
    }
    match (code_installed(home), desktop::installed()) {
        (true, false) => "Claude Code is installed but not signed in. Run claude auth login.",
        (false, true) => "The Claude app is installed but not signed in. Open it and sign in.",
        (true, true) => "Claude is installed but not signed in. Run claude auth login, or sign in to the Claude app.",
        (false, false) => "Install Claude Code (then run claude auth login) or the Claude app, and sign in.",
    }
    .into()
}

/// The folder's Claude Code sign-in: a file on Linux and Windows, a Keychain
/// item on macOS. Ok(None) when there is none.
pub(super) fn code_credentials(home: &ClaudeHome) -> Result<Option<Value>, ProviderError> {
    match home.load_credentials() {
        Ok(root) => Ok(Some(root)),
        Err(ProviderError::Missing(_)) => Ok(None),
        Err(err) => Err(err),
    }
}

pub(super) fn token_expired(root: &Value) -> bool {
    let expires_at = root
        .pointer("/claudeAiOauth/expiresAt")
        .and_then(|v| v.as_u64())
        .unwrap_or(u64::MAX);
    // Claude Code writes milliseconds; accept seconds too.
    let expires_ms = if expires_at < 100_000_000_000 {
        expires_at.saturating_mul(1000)
    } else {
        expires_at
    };
    expires_ms <= now_unix_ms()
}

/// The account a sign-in belongs to, when it says.
fn oauth_account(root: &Value) -> Option<String> {
    root.pointer("/claudeAiOauth/accountUuid")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(String::from)
}

/// Whether the Claude app's sign-in may stand in for a folder: it is the
/// folder's own account, or the folder names none.
fn app_fits(own: Option<&str>, app: Option<&str>) -> bool {
    match (own, app) {
        (None, _) => true,
        (Some(own), Some(app)) => own == app,
        (Some(_), None) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::app_fits;

    #[test]
    fn the_app_stands_in_only_for_the_same_account() {
        assert!(app_fits(None, Some("a")));
        assert!(app_fits(Some("a"), Some("a")));
        assert!(!app_fits(Some("a"), Some("b")), "another account's figures");
        assert!(!app_fits(Some("a"), None), "an account the app cannot name");
    }
}
