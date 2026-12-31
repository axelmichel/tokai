//! The weekly pace: how fast a tool's weekly limit can burn and how fast it
//! does, as the Live gauge in src/lib/burn.ts computes it. Shared by the
//! burn-spike alert (`alerts::spikes`) and the agent report (`mcp`).

use crate::providers::history::sessions::ActiveSession;
use crate::providers::history::{HourBucket, BUCKET_SECS};
use crate::providers::{ProviderUsage, UsageLimit};

/// A weekly window is 6 to 8 days long, as in `weeklyOf` (src/lib/burn.ts).
const WEEK_MIN_SECS: i64 = 6 * 86_400;
const WEEK_MAX_SECS: i64 = 8 * 86_400;

/// How fast a provider's weekly limit can burn and how fast it does. The
/// week's own ratio (used % / tokens measured since the window began) turns
/// tokens into % of the limit, as the Live gauge does: an estimate.
pub(crate) struct Pace<'a> {
    pub limit: &'a UsageLimit,
    /// Window start, unix seconds.
    pub start: i64,
    /// Used % of the weekly limit, from the meter.
    pub used: f64,
    /// Tokens (input + output + cache write) measured since the window began.
    pub measured: u64,
    pub hours_left: f64,
    /// %/h that lasts exactly to the reset.
    pub ideal: f64,
}

impl Pace<'_> {
    /// `tokens` as % of the weekly limit.
    pub(crate) fn rate(&self, tokens: u64) -> f64 {
        self.used * tokens as f64 / self.measured as f64
    }

    /// Estimated %/h over the last `hours` hours, as `recentRate` in
    /// src/lib/burn.ts: whole 15-minute slots, never before the window began.
    pub(crate) fn recent(
        &self,
        buckets: &[HourBucket],
        of: &ProviderUsage,
        now: i64,
        hours: i64,
    ) -> f64 {
        let slot = |t: i64| t.div_euclid(BUCKET_SECS) * BUCKET_SECS;
        let from = slot(now - hours * 3_600).max(slot(self.start));
        let span = ((now - from) as f64 / 3_600.0).max(1.0 / 6.0);
        self.rate(tokens_between(buckets, of, from, now)) / span
    }
}

/// None with no weekly limit, an empty or full meter, no measured tokens, or a past reset.
pub(crate) fn pace<'a>(
    provider: &'a ProviderUsage,
    buckets: &[HourBucket],
    now: i64,
) -> Option<Pace<'a>> {
    let limit = weekly_of(provider)?;
    let (end, window) = (limit.resets_at?, limit.window_secs?);
    let used = f64::from(limit.used_percent);
    let measured = tokens_between(buckets, provider, end - window, now);
    if used <= 0.0 || used >= 100.0 || measured == 0 || now >= end {
        return None;
    }
    let hours_left = ((end - now) as f64 / 3_600.0).max(1.0 / 6.0);
    Some(Pace {
        limit,
        start: end - window,
        used,
        measured,
        hours_left,
        ideal: (100.0 - used) / hours_left,
    })
}

/// The Claude account a provider entry shows ("" for the default and other tools).
pub(crate) fn account_of(provider: &ProviderUsage) -> &str {
    provider.id.strip_prefix("claude-code@").unwrap_or("")
}

/// Whether tokens or a session of `source` / `account` count for this entry.
pub(crate) fn owns(provider: &ProviderUsage, source: &str, account: &str) -> bool {
    provider.source == source && account_of(provider) == account
}

/// The sessions that count for a provider entry.
pub(crate) fn sessions_of<'a>(
    provider: &'a ProviderUsage,
    sessions: &'a [ActiveSession],
) -> impl Iterator<Item = &'a ActiveSession> {
    sessions
        .iter()
        .filter(|s| owns(provider, &s.source, &s.account))
}

/// Tokens a provider entry used in buckets that overlap `[from, to)`.
fn tokens_between(buckets: &[HourBucket], of: &ProviderUsage, from: i64, to: i64) -> u64 {
    buckets
        .iter()
        .filter(|b| owns(of, &b.source, &b.account) && b.hour + BUCKET_SECS > from && b.hour < to)
        .map(|b| b.input + b.output + b.cache_write)
        .sum()
}

/// A provider's overall weekly limit, as `weeklyOf` in src/lib/burn.ts: a
/// 6-to-8-day window labelled "Weekly…", else the most-used weekly group
/// (Antigravity), unless the plan is monthly (Cursor).
pub(crate) fn weekly_of(provider: &ProviderUsage) -> Option<&UsageLimit> {
    let weekly = || {
        provider.limits.iter().filter(|l| {
            l.resets_at.is_some()
                && l.window_secs
                    .is_some_and(|w| (WEEK_MIN_SECS..=WEEK_MAX_SECS).contains(&w))
        })
    };
    let monthly = provider
        .limits
        .iter()
        .any(|l| l.window_secs.is_some_and(|w| w > WEEK_MAX_SECS));
    weekly()
        .find(|l| l.label.to_lowercase().starts_with("weekly"))
        .or_else(|| {
            if monthly {
                None
            } else {
                weekly().max_by_key(|l| l.used_percent)
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{Confidence, ProviderStatus};

    fn claude(id: &str) -> ProviderUsage {
        ProviderUsage {
            id: id.into(),
            name: "Claude Code".into(),
            symbol: "*".into(),
            plan: "Max".into(),
            account_type: String::new(),
            has_api: false,
            source: "claude".into(),
            limits: Vec::new(),
            confidence: Confidence::High,
            note: String::new(),
            hero_label: None,
            info: Vec::new(),
            fetched_at: None,
            status: ProviderStatus::Connected,
            offline: false,
            resets: Vec::new(),
        }
    }

    #[test]
    fn each_claude_account_counts_only_its_own_tokens() {
        let bucket = |account: &str, output: u64| HourBucket {
            source: "claude".into(),
            account: account.into(),
            model: "m".into(),
            hour: 0,
            output,
            ..HourBucket::default()
        };
        let buckets = [bucket("", 10), bucket("e2f85c65", 7)];
        let (default, work) = (claude("claude-code"), claude("claude-code@e2f85c65"));
        assert_eq!(tokens_between(&buckets, &default, 0, 900), 10);
        assert_eq!(tokens_between(&buckets, &work, 0, 900), 7);
        assert!(owns(&work, "claude", "e2f85c65"));
        assert!(!owns(&work, "claude", ""));
    }
}
