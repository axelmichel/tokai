//! Claude Code live usage via Anthropic's OAuth usage endpoint.
//!
//! Same path Claude Code's `/usage` screen uses:
//! `GET https://api.anthropic.com/api/oauth/usage`
//! with Claude Code's bearer token, read from the account's config folder
//! ([`ClaudeHome::load_credentials`]).
//!
//! Read-only: Tokai never refreshes or rewrites Claude Code's sign-in, so it
//! can never sign Claude Code out. When the token has expired, Tokai shows the
//! last live result (with its age) until Claude Code renews the token.
//!
//! Mapping matches Claude Monitor's org `/usage` parser (prefer `limits[]`,
//! Fable from `weekly_scoped`, credits in minor units).

use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::Value;

use crate::providers::claude::account::load_account_signals;
use crate::providers::claude::homes::ClaudeHome;
use crate::providers::claude::map::{
    bundle_from_windows, ExtraCredits, LimitRow, UsageWindows, Window,
};
use crate::providers::timefmt::{format_resets_in_unix, now_unix_ms, parse_iso_to_unix};
use crate::providers::{
    Confidence, InfoRow, ProviderBundle, ProviderError, ResetGrant, UsageProvider,
};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_BETA: &str = "oauth-2025-04-20";
const EXPIRED: &str = "Claude Code's sign-in has expired. Open Claude Code once to refresh it.";
const USER_AGENT: &str = "claude-code/2.1.337";

/// The live usage of the account signed in to this folder.
pub(crate) struct ClaudeOauthProvider<'a>(pub &'a ClaudeHome);

impl UsageProvider for ClaudeOauthProvider<'_> {
    fn collect(&self) -> Result<ProviderBundle, ProviderError> {
        let root = self.0.load_credentials()?;
        if root.get("claudeAiOauth").is_none() {
            return Err(ProviderError::Missing(
                "claudeAiOauth missing (API key mode?)".into(),
            ));
        }
        let expired = token_expired(&root);

        let access = oauth_string(&root, "accessToken")?;
        let subscription = root
            .pointer("/claudeAiOauth/subscriptionType")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let rate_tier = root
            .pointer("/claudeAiOauth/rateLimitTier")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let account = cache_identity(&root);
        let file = cache_file(self.0);

        let (raw, fetched_ms) = match live_or_cached(&access, &file, &account, expired)? {
            Live::Fetched(raw, at) | Live::Cached(raw, at) => (raw, at),
        };
        let usage: OauthUsage = serde_json::from_value(raw)
            .map_err(|e| ProviderError::Parse(format!("oauth usage json: {e}")))?;

        let access = oauth_string(&root, "accessToken")?;
        let age_secs = now_unix_ms().saturating_sub(fetched_ms) / 1000;
        let note = if age_secs < MIN_LIVE_INTERVAL_MS / 1000 {
            "Claude usage via OAuth".to_string()
        } else {
            format!("Claude usage via OAuth, last read {} ago", ago(age_secs))
        };
        let mut bundle = bundle_from_windows(
            &usage.into_windows(),
            &subscription,
            rate_tier.as_deref(),
            &load_account_signals(self.0),
            &note,
            Some(format!("{}Z", fetched_ms / 1000)),
        );
        if age_secs > STALE_AFTER_SECS {
            bundle.confidence = Confidence::Medium;
            bundle.provider.confidence = Confidence::Medium;
        }
        let (row, grants) = reset_grants(&access, &file, &account);
        if let Some(row) = row {
            bundle.provider.info.insert(0, row);
        }
        bundle.provider.resets = grants;
        Ok(bundle)
    }
}

/// Claude Code's reset-offer check. Anthropic rate-limits it hard and only
/// answers a Claude Code client, so it is read at most hourly per account.
const RESET_GRANTS_URL: &str =
    "https://api.anthropic.com/api/oauth/usage?cedar_ember=1&skip_spend=1";
const RESET_GRANTS_USER_AGENT: &str = "claude-cli/2.1.337 (external, cli)";
const RESET_GRANTS_EVERY_MS: u64 = 60 * 60 * 1000;

/// "Limit resets · 1 · expires in 92d". Read at most hourly; between reads,
/// and when a read fails, the last good list stands (expired grants still drop
/// out by date). None when there are no resets left.
fn reset_grants(access: &str, file: &str, account: &str) -> (Option<InfoRow>, Vec<ResetGrant>) {
    let now = now_unix_ms();
    let mut cache = load_live_cache(file, account);
    if now >= cache.grants_attempt_ms + RESET_GRANTS_EVERY_MS {
        cache.grants_attempt_ms = now;
        match fetch_reset_grants(access) {
            Some(fresh) => cache.grants = Some(fresh),
            // Nothing known yet: try again in 10 minutes rather than an hour.
            None if cache.grants.is_none() => {
                cache.grants_attempt_ms = now - (RESET_GRANTS_EVERY_MS - 10 * 60 * 1000);
            }
            None => {}
        }
        save_live_cache(&cache);
    }
    match cache.grants.as_ref() {
        Some(cedar) => {
            let now = (now / 1000) as i64;
            (summarize_grants(cedar, now), live_grants(cedar, now))
        }
        None => (None, Vec::new()),
    }
}

/// Each grant with resets left that is neither paused nor expired.
fn live_grants(cedar: &Value, now: i64) -> Vec<ResetGrant> {
    if cedar.get("eligible").and_then(|v| v.as_bool()) == Some(false) {
        return Vec::new();
    }
    let Some(grants) = cedar.get("grants").and_then(|g| g.as_array()) else {
        return Vec::new();
    };
    let time = |grant: &Value, key: &str| {
        grant
            .get(key)
            .and_then(|v| v.as_str())
            .and_then(parse_iso_to_unix)
    };
    grants
        .iter()
        .filter_map(|grant| {
            let left = grant
                .get("resets_left")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let paused = grant
                .get("paused")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let expires_at = time(grant, "ends_at")?;
            if left == 0 || paused || expires_at <= now {
                return None;
            }
            Some(ResetGrant {
                title: grant
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Limit reset")
                    .to_string(),
                granted_at: time(grant, "starts_at"),
                expires_at,
                count: left as u32,
            })
        })
        .collect()
}

fn fetch_reset_grants(access: &str) -> Option<Value> {
    let body: Value = ureq::get(RESET_GRANTS_URL)
        .set("Authorization", &format!("Bearer {access}"))
        .set("anthropic-beta", OAUTH_BETA)
        .set("Accept", "application/json")
        .set("User-Agent", RESET_GRANTS_USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .call()
        .map_err(|e| log!("[tokai] claude reset grants skipped: {e}"))
        .ok()?
        .into_json()
        .ok()?;
    body.get("cedar_ember").filter(|v| v.is_object()).cloned()
}

/// Counts resets still left on live grants and names the soonest expiry.
fn summarize_grants(cedar: &Value, now: i64) -> Option<InfoRow> {
    if cedar.get("eligible").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let mut count = 0u64;
    let mut soonest: Option<i64> = None;
    for grant in cedar.get("grants")?.as_array()? {
        let left = grant
            .get("resets_left")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let paused = grant
            .get("paused")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let ends = grant
            .get("ends_at")
            .and_then(|v| v.as_str())
            .and_then(parse_iso_to_unix);
        if left == 0 || paused || ends.is_some_and(|at| at <= now) {
            continue;
        }
        count += left;
        if let Some(at) = ends {
            soonest = Some(soonest.map_or(at, |s| s.min(at)));
        }
    }
    if count == 0 {
        return None;
    }
    Some(InfoRow {
        label: "Limit resets".into(),
        detail: match soonest {
            Some(at) => format!("{count} · expires in {}", format_resets_in_unix(at)),
            None => format!("{count} available"),
        },
    })
}

fn oauth_string(root: &Value, field: &str) -> Result<String, ProviderError> {
    root.pointer(&format!("/claudeAiOauth/{field}"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .ok_or_else(|| ProviderError::Missing(format!("{field} missing")))
}

/// Claude Code polls the same endpoint, so Tokai reads it at most this often.
/// Refreshes in between reuse the last live result.
const MIN_LIVE_INTERVAL_MS: u64 = 3 * 60 * 1000;
/// A remembered live result older than this is shown with Medium confidence.
const STALE_AFTER_SECS: u64 = 15 * 60;
/// Wait after a 429 when the response names no Retry-After.
const DEFAULT_BACKOFF_SECS: u64 = 300;

enum Live {
    /// Just read from the endpoint, at this unix ms.
    Fetched(Value, u64),
    /// The last live result, read at this unix ms (recent, or the endpoint is
    /// rate limited or unreachable right now).
    Cached(Value, u64),
}

/// The last live usage body, kept on disk so a restart or a 429 shows that
/// instead of Claude Code's older cache. Percentages only; no tokens.
#[derive(serde::Serialize, Deserialize, Default)]
struct LiveCache {
    /// The cache file's name; one file per config folder.
    #[serde(skip)]
    file: String,
    account: String,
    fetched_ms: u64,
    backoff_until_ms: u64,
    usage: Option<Value>,
    /// Last good `cedar_ember` (reset grants) object, and when it was last asked for.
    #[serde(default)]
    grants: Option<Value>,
    #[serde(default)]
    grants_attempt_ms: u64,
}

/// `claude-usage.json` for the default folder, `claude-usage-<key>.json` for the others.
fn cache_file(home: &ClaudeHome) -> String {
    match home.is_default() {
        true => "claude-usage.json".into(),
        false => format!("claude-usage-{}.json", home.key),
    }
}

fn live_cache_path(file: &str) -> Option<PathBuf> {
    Some(crate::providers::paths::tokai_cache()?.join(file))
}

fn load_live_cache(file: &str, account: &str) -> LiveCache {
    let mut cache = live_cache_path(file)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<LiveCache>(&raw).ok())
        .filter(|c| c.account == account)
        .unwrap_or_else(|| LiveCache {
            account: account.to_string(),
            ..Default::default()
        });
    cache.file = file.to_string();
    cache
}

fn save_live_cache(cache: &LiveCache) {
    let Some(path) = live_cache_path(&cache.file) else {
        return;
    };
    let Some(dir) = path.parent() else { return };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!(".{}.tmp", cache.file));
    let Ok(body) = serde_json::to_vec(cache) else {
        return;
    };
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

fn live_or_cached(
    access: &str,
    file: &str,
    account: &str,
    expired: bool,
) -> Result<Live, ProviderError> {
    let now = now_unix_ms();
    let mut cache = load_live_cache(file, account);
    let remembered = |cache: &LiveCache| {
        cache
            .usage
            .clone()
            .map(|u| Live::Cached(u, cache.fetched_ms))
    };

    // An expired token would only earn a 401; wait for Claude Code to renew it.
    if expired {
        return remembered(&cache).ok_or_else(|| ProviderError::Auth(EXPIRED.into()));
    }

    if now < cache.fetched_ms + MIN_LIVE_INTERVAL_MS {
        if let Some(live) = remembered(&cache) {
            return Ok(live);
        }
    }
    if now < cache.backoff_until_ms {
        let secs = (cache.backoff_until_ms - now) / 1000;
        return remembered(&cache).ok_or_else(|| {
            ProviderError::Io(format!("oauth usage rate limited; retrying in {secs}s"))
        });
    }

    let result = ureq::get(USAGE_URL)
        .timeout(std::time::Duration::from_secs(10))
        .set("Authorization", &format!("Bearer {access}"))
        .set("anthropic-beta", OAUTH_BETA)
        .set("User-Agent", USER_AGENT)
        .set("Content-Type", "application/json")
        .call();
    match result {
        Ok(response) => {
            let raw: Value = response
                .into_json()
                .map_err(|e| ProviderError::Parse(format!("oauth usage json: {e}")))?;
            let live = accept_usage(&mut cache, raw, now);
            save_live_cache(&cache);
            live
        }
        Err(ureq::Error::Status(401 | 403, _)) => {
            remembered(&cache).ok_or_else(|| ProviderError::Auth(EXPIRED.into()))
        }
        Err(ureq::Error::Status(429, response)) => {
            let wait_secs = response
                .header("retry-after")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(DEFAULT_BACKOFF_SECS)
                .clamp(30, 3600);
            cache.backoff_until_ms = now + wait_secs * 1000;
            save_live_cache(&cache);
            log!("[tokai] claude oauth usage 429; backing off {wait_secs}s");
            remembered(&cache).ok_or_else(|| {
                ProviderError::Io(format!(
                    "oauth usage rate limited; retrying in {wait_secs}s"
                ))
            })
        }
        Err(other) => {
            log!("[tokai] claude oauth usage failed: {other}");
            remembered(&cache)
                .ok_or_else(|| ProviderError::Io(format!("oauth usage request failed: {other}")))
        }
    }
}

/// Whose figures the on-disk cache holds: the account id. Older logins have
/// none, and an organization id is shared by every seat of a Team, so they
/// key on a hash of their own refresh (else access) token instead; a refresh
/// then costs one cache miss. The token itself is never written.
fn cache_identity(root: &Value) -> String {
    use sha2::{Digest, Sha256};
    let field = |name: &str| {
        root.pointer(&format!("/claudeAiOauth/{name}"))
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
    };
    if let Some(account) = field("accountUuid") {
        return account.to_string();
    }
    let token = field("refreshToken")
        .or_else(|| field("accessToken"))
        .unwrap_or("");
    let digest = Sha256::digest(token.as_bytes());
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("token:{hex}")
}

/// Records a fresh usage body in `cache` only when it decodes, so a malformed
/// reply never replaces the last good figures.
fn accept_usage(cache: &mut LiveCache, raw: Value, now: u64) -> Result<Live, ProviderError> {
    if let Err(e) = serde_json::from_value::<OauthUsage>(raw.clone()) {
        log!("[tokai] claude oauth usage body rejected: {e}");
        return cache
            .usage
            .clone()
            .map(|u| Live::Cached(u, cache.fetched_ms))
            .ok_or_else(|| ProviderError::Parse(format!("oauth usage json: {e}")));
    }
    cache.fetched_ms = now;
    cache.backoff_until_ms = 0;
    cache.usage = Some(raw.clone());
    Ok(Live::Fetched(raw, now))
}

fn ago(secs: u64) -> String {
    match secs {
        s if s < 3_600 => format!("{}m", (s / 60).max(1)),
        s if s < 86_400 => format!("{}h", s / 3_600),
        s => format!("{}d", s / 86_400),
    }
}

fn token_expired(root: &Value) -> bool {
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

#[derive(Debug, Deserialize)]
struct OauthUsage {
    five_hour: Option<UsageWindow>,
    seven_day: Option<UsageWindow>,
    seven_day_opus: Option<UsageWindow>,
    seven_day_sonnet: Option<UsageWindow>,
    seven_day_omelette: Option<UsageWindow>,
    extra_usage: Option<ExtraUsage>,
    #[serde(default)]
    limits: Vec<LimitEntry>,
}

impl OauthUsage {
    fn into_windows(self) -> UsageWindows {
        UsageWindows {
            five_hour: self.five_hour.map(Into::into),
            seven_day: self.seven_day.map(Into::into),
            seven_day_opus: self.seven_day_opus.map(Into::into),
            seven_day_sonnet: self.seven_day_sonnet.map(Into::into),
            seven_day_omelette: self.seven_day_omelette.map(Into::into),
            extra: self.extra_usage.and_then(|e| e.into_credits()),
            limits: self
                .limits
                .into_iter()
                .map(|l| LimitRow {
                    kind: l.kind,
                    percent: l.percent,
                    percent_precise: l.percent_precise,
                    resets_at: l.resets_at,
                    model_display_name: l.scope.and_then(|s| s.model).and_then(|m| m.display_name),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct UsageWindow {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

impl From<UsageWindow> for Window {
    fn from(w: UsageWindow) -> Self {
        Window {
            utilization: w.utilization,
            resets_at: w.resets_at,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ExtraUsage {
    decimal_places: Option<u32>,
    is_enabled: Option<bool>,
    user_disabled: Option<bool>,
    spend_limit_reached: Option<bool>,
    utilization: Option<f64>,
    used_credits: Option<f64>,
    monthly_limit: Option<f64>,
    currency: Option<String>,
}

impl ExtraUsage {
    fn into_credits(self) -> Option<ExtraCredits> {
        let used = self.used_credits?;
        Some(ExtraCredits {
            is_enabled: self.is_enabled,
            user_disabled: self.user_disabled.unwrap_or(false),
            spend_limit_reached: self.spend_limit_reached.unwrap_or(false),
            used_credits: used,
            monthly_limit: self.monthly_limit,
            decimal_places: self.decimal_places,
            utilization: self.utilization,
            currency: self.currency.unwrap_or_else(|| "USD".into()),
        })
    }
}

#[derive(Debug, Deserialize)]
struct LimitEntry {
    kind: Option<String>,
    percent: Option<u32>,
    percent_precise: Option<f64>,
    resets_at: Option<String>,
    scope: Option<LimitScope>,
}

#[derive(Debug, Deserialize)]
struct LimitScope {
    model: Option<LimitModel>,
}

#[derive(Debug, Deserialize)]
struct LimitModel {
    display_name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::UsageProvider;

    #[test]
    fn two_seats_never_share_a_cache_identity() {
        let creds = |account: Option<&str>, org: &str, refresh: &str| {
            let mut o = serde_json::json!({ "organizationUuid": org, "refreshToken": refresh, "accessToken": "a" });
            if let Some(a) = account {
                o["accountUuid"] = a.into();
            }
            serde_json::json!({ "claudeAiOauth": o })
        };
        // The account id wins and is stable across token refreshes.
        assert_eq!(
            cache_identity(&creds(Some("acc-1"), "org", "r1")),
            cache_identity(&creds(Some("acc-1"), "org", "r2"))
        );
        // Without an account id, two seats in one Team organization differ.
        assert_ne!(
            cache_identity(&creds(None, "org", "seat-a")),
            cache_identity(&creds(None, "org", "seat-b")),
            "two seats of one organization share a cache"
        );
        // The token itself is never written.
        assert!(!cache_identity(&creds(None, "org", "seat-a")).contains("seat-a"));
        // The bare organization id never matches an account's figures.
        assert_ne!(cache_identity(&creds(None, "org", "r")), "org");
    }

    #[test]
    fn a_malformed_usage_body_keeps_the_last_good_one() {
        let good = serde_json::json!({ "seven_day": { "utilization": 40.0 } });
        let mut cache = LiveCache {
            account: "a".into(),
            fetched_ms: 1_000,
            usage: Some(good.clone()),
            ..Default::default()
        };
        let bad = serde_json::json!({ "seven_day": { "utilization": "forty" } });
        let live = accept_usage(&mut cache, bad, 9_000);
        assert_eq!(
            cache.usage,
            Some(good.clone()),
            "bad body replaced the cache"
        );
        assert_eq!(cache.fetched_ms, 1_000);
        assert!(matches!(live, Ok(Live::Cached(v, 1_000)) if v == good));
        // With nothing cached the error surfaces.
        let mut empty = LiveCache::default();
        let bad = serde_json::json!({ "seven_day": { "utilization": "forty" } });
        assert!(matches!(
            accept_usage(&mut empty, bad, 9_000),
            Err(ProviderError::Parse(_))
        ));
        assert!(empty.usage.is_none());
    }

    #[test]
    fn expiry_reads_milliseconds_or_seconds() {
        let now = now_unix_ms();
        let at = |ms: u64| serde_json::json!({"claudeAiOauth": {"expiresAt": ms}});
        assert!(token_expired(&at(now - 1_000)));
        assert!(!token_expired(&at(now + 3_600_000)));
        assert!(!token_expired(&at(now / 1000 + 3_600)), "seconds");
        assert!(
            !token_expired(&serde_json::json!({"claudeAiOauth": {}})),
            "no expiry: try it"
        );
    }

    #[test]
    fn reset_grants_count_only_live_resets() {
        let now = parse_iso_to_unix("2026-12-07T12:00:00Z").unwrap();
        let cedar = serde_json::json!({
            "eligible": true,
            "grants": [
                {"resets_left": 0, "paused": false, "ends_at": "2026-12-10T22:00:00+00:00"},
                {"resets_left": 1, "paused": false, "ends_at": "2027-03-09T07:59:00+00:00"},
                {"resets_left": 2, "paused": true, "ends_at": "2027-01-01T00:00:00+00:00"},
                {"resets_left": 1, "paused": false, "ends_at": "2026-12-01T00:00:00+00:00"}
            ]
        });
        let row = summarize_grants(&cedar, now).expect("one live reset");
        let grants = live_grants(&cedar, now);
        assert_eq!(grants.len(), 1);
        assert_eq!(
            grants[0].expires_at,
            parse_iso_to_unix("2027-03-09T07:59:00Z").unwrap()
        );
        assert_eq!(row.label, "Limit resets");
        assert!(row.detail.starts_with("1 · expires in "), "{}", row.detail);
        assert!(
            summarize_grants(&serde_json::json!({"eligible": false, "grants": []}), now).is_none()
        );
        assert!(
            summarize_grants(&serde_json::json!({"eligible": true, "grants": []}), now).is_none()
        );
    }

    #[test]
    fn reads_live_oauth_usage_when_creds_present() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        let Some(home) = crate::providers::claude::homes::accounts()
            .into_iter()
            .next()
        else {
            return;
        };
        if home.load_credentials().is_err() {
            return;
        }
        let bundle = match ClaudeOauthProvider(&home).collect() {
            Ok(b) => b,
            Err(err) => {
                log!("claude oauth skipped: {err}");
                return;
            }
        };
        assert_eq!(bundle.provider.source, "claude");
        assert_eq!(
            bundle.account.mode,
            crate::providers::AccountMode::Individual
        );
        assert!(
            bundle.weekly_used_percent.is_some()
                || bundle.session_used_percent.is_some()
                || !bundle.provider.limits.is_empty(),
            "expected live plan windows"
        );
        log!(
            "claude oauth ok tier={:?} mode={:?} session={:?} weekly={:?} extra={:?} detail={:?} models={:?}",
            bundle.account.tier,
            bundle.account.plan_mode,
            bundle.session_used_percent,
            bundle.weekly_used_percent,
            bundle.extra_used_percent,
            bundle.extra_detail,
            bundle
                .models
                .iter()
                .map(|m| format!("{}={}", m.name, m.used_percent))
                .collect::<Vec<_>>()
        );
    }
}
