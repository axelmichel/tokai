//! Provider adapters normalize into [`snapshot::UsageSnapshot`].
//!
//! Each provider can expose multiple sources (live API, local cache, measured
//! reconstruction). Prefer live reported data; fall back without inventing numbers.

mod agy;
pub(crate) mod checks;
pub(crate) mod claude;
mod codex;
mod collect;
mod cursor;
mod error;
mod hero;
pub(crate) mod history;
mod jwt;
mod merge;
mod meter;
mod net;
mod opencode;
mod os_crypt;
pub(crate) mod paths;
mod registry;
pub(crate) mod reset_feed;
mod secrets;
mod snapshot;
mod timefmt;
mod unavailable;

pub(crate) use error::ProviderError;
pub(crate) use snapshot::*;

/// One provider's contribution before merge.
#[derive(Debug, Clone)]
pub(crate) struct ProviderBundle {
    pub provider: ProviderUsage,
    pub models: Vec<ModelUsage>,
    pub account: AccountInfo,
    pub session_used_percent: Option<u32>,
    pub session_resets_in: Option<String>,
    pub weekly_used_percent: Option<u32>,
    pub weekly_resets_in: Option<String>,
    pub extra_used_percent: Option<u32>,
    pub extra_detail: Option<String>,
    /// Console API spend against the included monthly credit. None until an Admin key can read it.
    pub api_used_percent: Option<u32>,
    pub api_detail: Option<String>,
    pub resets_in: Option<String>,
    pub reset_detail: Option<String>,
    pub confidence: Confidence,
    pub note: String,
    pub updated_at: Option<String>,
}

pub(crate) trait UsageProvider: Send + Sync {
    fn collect(&self) -> Result<ProviderBundle, ProviderError>;
}

/// Collect from every registered adapter and merge into one snapshot.
type Collected = Result<ProviderBundle, ProviderError>;

pub(crate) use collect::{collect_sources, collect_usage_snapshot_with};
#[cfg(test)]
pub(crate) use merge::merge_bundles;

/// Tokai's own cache folder, for app state outside the providers.
pub(crate) fn tokai_cache_dir() -> Option<std::path::PathBuf> {
    paths::tokai_cache()
}

/// Tests that read this machine's real sign-ins and call the providers run only
/// with `TOKAI_LIVE_TESTS=1`, so a plain `cargo test` never touches anyone's accounts.
#[cfg(test)]
pub(crate) fn live_tests_enabled() -> bool {
    std::env::var("TOKAI_LIVE_TESTS").is_ok_and(|v| v == "1")
}

#[cfg(test)]
mod read_only_tests {
    /// Tokai must never write another tool's sign-in: rotating or rewriting a
    /// token can sign that tool out. Guard against it coming back.
    #[test]
    fn no_adapter_writes_or_refreshes_credentials() {
        let sources = [
            include_str!("claude/oauth.rs"),
            include_str!("claude/sign_in.rs"),
            include_str!("claude/desktop.rs"),
            include_str!("codex/wsl.rs"),
            include_str!("codex/entry.rs"),
            include_str!("claude/local.rs"),
            include_str!("claude/account.rs"),
            include_str!("claude/homes.rs"),
            include_str!("claude/folders.rs"),
            include_str!("codex/mod.rs"),
            include_str!("cursor/mod.rs"),
            include_str!("cursor/safe_storage.rs"),
            include_str!("cursor/sign_in.rs"),
            include_str!("cursor/cli.rs"),
            include_str!("os_crypt/mod.rs"),
            include_str!("os_crypt/cbc.rs"),
            include_str!("opencode/mod.rs"),
            include_str!("agy/mod.rs"),
        ];
        for source in sources {
            let code: String = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            for banned in [
                "grant_type",
                "refresh_token\":",
                "set_password",
                "delete_credential",
            ] {
                assert!(!code.contains(banned), "found {banned:?} in an adapter");
            }
        }
    }
}

#[cfg(test)]
mod snapshot_ipc_tests {
    #[test]
    fn live_snapshot_serializes_for_ipc() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        let snap = super::collect_usage_snapshot_with(|_| {});
        let json = serde_json::to_string(&snap).expect("snapshot serializes");
        log!(
            "snapshot json bytes={} providers={}",
            json.len(),
            snap.providers.len()
        );
        log!("account note: {}", snap.account.plan_mode_note);
        for p in &snap.providers {
            log!(
                "provider {} status={:?} type={:?} plan={:?} conf={:?} limits={} info={} note={:?}",
                p.source,
                p.status,
                p.account_type,
                p.plan,
                p.confidence,
                p.limits.len(),
                p.info.len(),
                p.note
            );
        }
    }
}
