//! Which Claude sign-in Tokai uses for one config folder (`homes.rs`). The
//! folder's Claude Code sign-in (the CLI and its VS Code and JetBrains
//! extensions share it) comes first while it works. The Claude desktop app
//! keeps one sign-in of its own (`desktop.rs`); it stands in for the default
//! folder only, when that folder has none that works. With neither working,
//! the one that is there is still returned so the last figures show with their age.

use serde_json::Value;

use super::desktop::{self, App};
use super::homes::ClaudeHome;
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
    let app = desktop::read(now);
    let app_state = match &app {
        App::Absent => CheckState::NotFound,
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
