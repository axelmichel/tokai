//! Claude Code adapters, one read per account (config folder, see `homes`).
//!
//! Prefer the live OAuth usage endpoint (same as `/usage`). Fall back to the
//! folder's local `.claude.json` cache when the network/auth path fails.

mod account;
pub(crate) mod console_cost;
pub(crate) mod folders;
pub(crate) mod homes;
mod local;
mod map;
mod oauth;

pub(super) use local::ClaudeLocalProvider;
pub(super) use oauth::ClaudeOauthProvider;

use homes::ClaudeHome;

use crate::providers::{ProviderBundle, ProviderError, UsageProvider};

/// Collect one account's Claude usage: OAuth first, local cache as redundancy.
/// A machine that only has a Console API login still gets an API account
/// instead of an error. Console spend reads Tokai's one Admin key, so it goes
/// with the default folder only.
pub(super) fn collect_claude(home: &ClaudeHome) -> Result<ProviderBundle, ProviderError> {
    let mut bundle = collect_plan(home)?;
    if home.is_default() {
        console_cost::apply(
            &mut bundle,
            (crate::providers::timefmt::now_unix_ms() / 1000) as i64,
        );
    }
    tag(&mut bundle, home);
    Ok(bundle)
}

/// Each account's entry and model rows get ids of their own, so two accounts never collide.
fn tag(bundle: &mut ProviderBundle, home: &ClaudeHome) {
    bundle.provider.id = home.provider_id();
    if !home.is_default() {
        for model in &mut bundle.models {
            model.id = format!("{}@{}", model.id, home.account);
        }
    }
}

fn collect_plan(home: &ClaudeHome) -> Result<ProviderBundle, ProviderError> {
    let oauth_err = match ClaudeOauthProvider(home).collect() {
        Ok(bundle) => return Ok(bundle),
        Err(err) => err,
    };
    log!("[tokai] claude oauth failed ({oauth_err}); falling back to local cache");
    let local_err = match ClaudeLocalProvider(home).collect() {
        Ok(bundle) => return Ok(bundle),
        Err(err) => err,
    };
    let signals = account::load_account_signals(home);
    let has_plan_login = signals.organization_type.is_some() || signals.plan_display_name.is_some();
    if signals.has_api && !has_plan_login {
        return Ok(map::api_only_bundle("Claude Console API login"));
    }
    log!("[tokai] claude local cache failed ({local_err})");
    let login = home.login_step();
    Err(match oauth_err {
        ProviderError::Missing(_) => ProviderError::Missing(if claude_installed(home) {
            format!("Claude Code is installed but not signed in. Run {login}.")
        } else {
            format!("Install Claude Code, then run {login}.")
        }),
        other => other,
    })
}

/// Claude Code leaves its folder (and `~/.claude.json` for the default) behind once it has run.
fn claude_installed(home: &ClaudeHome) -> bool {
    home.dir.exists() || home.claude_json().is_some_and(|json| json.exists())
}
