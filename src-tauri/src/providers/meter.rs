//! Shared shape for plans that report only a few percent meters (OpenCode Go,
//! Google AI through agy): rows in, one bundle out.

use super::timefmt::format_resets_in_unix;
use super::{
    AccountInfo, AccountMode, Confidence, IndividualTier, PlanMode, ProviderBundle, ProviderStatus,
    ProviderUsage, UsageLimit,
};

/// Whole percent for display and alerts. Rounds, but a reading below the cap
/// stays at 99: 100 means the limit is reached, and alerts and plan mode key off it.
pub(super) fn percent(value: f64) -> u32 {
    if value >= 100.0 {
        100
    } else {
        value.round().clamp(0.0, 99.0) as u32
    }
}

/// One meter row. `resets_at` is unix seconds; None when the tool names no reset.
pub(super) fn limit(
    label: &str,
    used_percent: f64,
    resets_at: Option<i64>,
    window_secs: Option<i64>,
) -> UsageLimit {
    UsageLimit {
        label: label.into(),
        used_percent: percent(used_percent),
        resets_in: resets_at
            .map(format_resets_in_unix)
            .unwrap_or_else(|| "n/a".into()),
        detail: None,
        resets_at,
        window_secs,
    }
}

/// The meter closest to blocking the user; a tie keeps the earlier (shorter) row.
fn hero(limits: &[UsageLimit]) -> Option<String> {
    limits
        .iter()
        .fold(None::<&UsageLimit>, |best, l| match best {
            Some(b) if b.used_percent >= l.used_percent => Some(b),
            _ => Some(l),
        })
        .map(|l| l.label.clone())
}

pub(super) struct Meters<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub symbol: &'a str,
    pub plan: &'a str,
    pub note: String,
    pub updated_at: Option<String>,
}

pub(super) fn bundle(meta: Meters<'_>, limits: Vec<UsageLimit>) -> ProviderBundle {
    let confidence = if limits.is_empty() {
        Confidence::Unavailable
    } else {
        Confidence::High
    };
    ProviderBundle {
        provider: ProviderUsage {
            id: meta.id.into(),
            name: meta.name.into(),
            symbol: meta.symbol.into(),
            plan: meta.plan.into(),
            account_type: "Personal".into(),
            has_api: false,
            source: meta.id.into(),
            hero_label: hero(&limits),
            limits,
            confidence: confidence.clone(),
            note: meta.note.clone(),
            info: Vec::new(),
            fetched_at: None,
            status: ProviderStatus::Connected,
            ..Default::default()
        },
        models: Vec::new(),
        account: AccountInfo {
            mode: AccountMode::Unknown,
            tier: IndividualTier::Unknown,
            plan_label: meta.plan.into(),
            plan_mode: PlanMode::Unknown,
            plan_mode_note: String::new(),
            pockets: Vec::new(),
        },
        session_used_percent: None,
        session_resets_in: None,
        weekly_used_percent: None,
        weekly_resets_in: None,
        extra_used_percent: None,
        extra_detail: None,
        api_used_percent: None,
        api_detail: None,
        resets_in: None,
        reset_detail: None,
        confidence,
        note: meta.note,
        updated_at: meta.updated_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_below_the_cap_never_shows_as_reached() {
        let pct = |v: f64| limit("Weekly", v, None, None).used_percent;
        assert_eq!(pct(99.4), 99);
        assert_eq!(pct(99.6), 99, "99.6% must not round up to the 100% cap");
        assert_eq!(pct(99.99), 99);
        assert_eq!(pct(100.0), 100);
        assert_eq!(pct(130.0), 100);
        assert_eq!(pct(79.6), 80);
        assert_eq!(pct(-3.0), 0);
    }
}
