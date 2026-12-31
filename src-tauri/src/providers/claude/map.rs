//! Shared Claude usage mapping, aligned with Claude Monitor's
//! `mapApiUsageToStoredShape` / `mapLimitsArray` / `mapExtraUsage`.
//!
//! Prefer the `limits` array (what claude.ai/settings/usage renders), fall back
//! to legacy flat buckets (`five_hour`, `seven_day`, …). Fable has no flat
//! bucket; it only appears as `weekly_scoped`. Extra credits are minor units
//! (cents).

use crate::providers::claude::account::{resolve_account, AccountSignals};
use crate::providers::timefmt::{format_resets_in, parse_iso_to_unix};

const SESSION_SECS: i64 = 5 * 3600;
const WEEK_SECS: i64 = 7 * 86_400;
use crate::providers::{
    AccountInfo, Confidence, InfoRow, ModelUsage, PlanMode, ProviderBundle, ProviderUsage,
    UsageLimit,
};

#[derive(Debug, Clone, Default)]
pub(super) struct UsageWindows {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub seven_day_opus: Option<Window>,
    pub seven_day_sonnet: Option<Window>,
    pub seven_day_omelette: Option<Window>,
    pub extra: Option<ExtraCredits>,
    pub limits: Vec<LimitRow>,
}

#[derive(Debug, Clone)]
pub(super) struct Window {
    pub utilization: Option<f64>,
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct ExtraCredits {
    /// None when the payload omits it (older caches). Treated as enabled.
    pub is_enabled: Option<bool>,
    /// The user switched credits off in settings.
    pub user_disabled: bool,
    /// Credits hit their own monthly cap.
    pub spend_limit_reached: bool,
    pub used_credits: f64,
    /// None or 0 when spend has no monthly cap.
    pub monthly_limit: Option<f64>,
    pub utilization: Option<f64>,
    pub currency: String,
    /// Minor units per major unit, as a power of ten. Absent means cents (2).
    pub decimal_places: Option<u32>,
}

#[derive(Debug, Clone)]
pub(super) struct LimitRow {
    pub kind: Option<String>,
    pub percent: Option<u32>,
    pub percent_precise: Option<f64>,
    pub resets_at: Option<String>,
    pub model_display_name: Option<String>,
}

#[derive(Debug, Clone)]
struct Bucket {
    utilization: f64,
    resets_at: Option<String>,
}

pub(super) fn bundle_from_windows(
    windows: &UsageWindows,
    subscription: &str,
    rate_tier: Option<&str>,
    signals: &AccountSignals,
    note: &str,
    updated_at: Option<String>,
) -> ProviderBundle {
    let identity = resolve_account(subscription, rate_tier, signals);
    let Buckets {
        session: session_bucket,
        weekly: weekly_bucket,
        opus: opus_bucket,
        sonnet: sonnet_bucket,
        fable: fable_bucket,
        design: design_bucket,
    } = pick_buckets(windows, identity.no_session_plan);

    let session = session_bucket
        .as_ref()
        .map(|b| normalize_pct(b.utilization));
    let weekly = weekly_bucket.as_ref().map(|b| normalize_pct(b.utilization));
    let session_reset = session_bucket.as_ref().and_then(|b| b.resets_at.as_deref());
    let weekly_reset = weekly_bucket.as_ref().and_then(|b| b.resets_at.as_deref());

    let has_session = session.is_some();
    let plan_label = identity.plan_label.clone();

    let extra = map_extra(windows.extra.as_ref());
    let (extra_pct, extra_detail, credits_offered) =
        (extra.percent, extra.detail.clone(), extra.percent.is_some());
    // Enterprise is billed by what it spends, so its extra usage is the bill itself.
    let enterprise = matches!(identity.mode, crate::providers::AccountMode::Enterprise);
    // A wallet that is switched off or already spent cannot carry the user past
    // a plan limit, even though its meter still shows.
    let credits_usable = credits_offered
        && windows.extra.as_ref().is_some_and(|extra| {
            extra.is_enabled != Some(false) && !extra.user_disabled && !extra.spend_limit_reached
        })
        && extra_pct.is_some_and(|pct| pct < 100);

    let plan_mode = resolve_plan_mode(session, weekly, credits_usable);
    let plan_mode_note = if plan_label == "Free" && session.is_none() && weekly.is_none() {
        "Usage page is empty on Free. Limits show up on the next reply.".into()
    } else {
        plan_mode_note(&plan_mode, &plan_label, weekly_reset, credits_offered)
    };
    let has_api = identity
        .pockets
        .iter()
        .any(|pocket| matches!(pocket, crate::providers::AccountPocket::Api));
    let api_detail = api_meter_detail(&plan_label, has_api);

    let primary_reset = if has_session {
        session_reset.or(weekly_reset)
    } else {
        weekly_reset.or(session_reset)
    };
    let reset_detail = primary_reset
        .map(|s| s.to_string())
        .unwrap_or_else(|| "No reset timestamp from usage API".into());

    let named = [
        ("Fable", &fable_bucket),
        ("Opus", &opus_bucket),
        ("Sonnet", &sonnet_bucket),
        ("Design", &design_bucket),
    ];
    let mut limits: Vec<UsageLimit> = session_bucket
        .iter()
        .map(|b| bucket_limit("Current Session".into(), b, SESSION_SECS))
        .chain(
            weekly_bucket
                .iter()
                .map(|b| bucket_limit("Weekly · all models".into(), b, WEEK_SECS)),
        )
        .chain(named.iter().filter_map(|(name, bucket)| {
            bucket
                .as_ref()
                .map(|b| bucket_limit(format!("{name} weekly"), b, WEEK_SECS))
        }))
        .collect();
    limits.extend(extra_limit(&extra, enterprise));
    let info = extra_info(&extra, enterprise);

    let mut models = Vec::new();
    for (name, bucket) in named {
        push_model(
            &mut models,
            name,
            bucket.as_ref().map(|b| normalize_pct(b.utilization)),
        );
    }

    ProviderBundle {
        provider: claude_provider(plan_label.clone(), limits, info),
        models,
        account: AccountInfo {
            mode: identity.mode,
            tier: identity.tier,
            plan_label,
            plan_mode,
            plan_mode_note,
            pockets: identity.pockets,
        },
        session_used_percent: session,
        // A window with no reset time still exists; the UI keys rows off this.
        session_resets_in: session.map(|_| reset_label(session_reset)),
        weekly_used_percent: weekly,
        weekly_resets_in: weekly.map(|_| reset_label(weekly_reset)),
        extra_used_percent: extra_pct,
        extra_detail,
        api_used_percent: None,
        api_detail,
        resets_in: Some(reset_label(primary_reset)),
        reset_detail: Some(reset_detail),
        confidence: Confidence::High,
        note: note.into(),
        updated_at,
    }
}

struct Buckets {
    session: Option<Bucket>,
    weekly: Option<Bucket>,
    opus: Option<Bucket>,
    sonnet: Option<Bucket>,
    fable: Option<Bucket>,
    design: Option<Bucket>,
}

/// One bucket per window: the scoped `limits` array wins over the legacy fields.
fn pick_buckets(windows: &UsageWindows, no_session_plan: bool) -> Buckets {
    let scoped = map_limits_array(&windows.limits);
    let no_session = no_session_plan
        && !windows.limits.is_empty()
        && !windows
            .limits
            .iter()
            .any(|limit| limit.kind.as_deref() == Some("session"));
    Buckets {
        session: if no_session {
            None
        } else {
            pick_bucket(scoped.session.as_ref(), windows.five_hour.as_ref())
        },
        weekly: pick_bucket(scoped.weekly.as_ref(), windows.seven_day.as_ref()),
        opus: pick_bucket(scoped.opus.as_ref(), windows.seven_day_opus.as_ref()),
        sonnet: pick_bucket(scoped.sonnet.as_ref(), windows.seven_day_sonnet.as_ref()),
        fable: scoped.fable,
        design: pick_bucket(None, windows.seven_day_omelette.as_ref()),
    }
}

/// The Claude Code row in the quick panel.
fn claude_provider(plan: String, limits: Vec<UsageLimit>, info: Vec<InfoRow>) -> ProviderUsage {
    ProviderUsage {
        id: "claude-code".into(),
        name: "Claude Code".into(),
        symbol: "*".into(),
        plan,
        account_type: String::new(),
        has_api: false,
        source: "claude".into(),
        limits,
        note: String::new(),
        hero_label: None,
        info,
        fetched_at: None,
        status: crate::providers::ProviderStatus::Connected,
        confidence: Confidence::High,
        ..Default::default()
    }
}

/// The Extra Credits meter (Spend on Enterprise), when the plan offers one.
fn extra_limit(extra: &ExtraView, enterprise: bool) -> Option<UsageLimit> {
    extra.percent.map(|p| UsageLimit {
        label: if enterprise { "Spend" } else { "Extra Credits" }.into(),
        used_percent: p.min(100),
        resets_in: "monthly".into(),
        detail: extra.detail.clone(),
        resets_at: None,
        window_secs: None,
    })
}

/// Uncapped extra spend is a value, not a bar.
fn extra_info(extra: &ExtraView, enterprise: bool) -> Vec<InfoRow> {
    let Some(spent) = &extra.uncapped_spent else {
        return Vec::new();
    };
    vec![InfoRow {
        label: if enterprise {
            "Spend".into()
        } else {
            "Extra usage spent".into()
        },
        detail: format!("{spent} this month"),
    }]
}

fn plan_mode_note(
    plan_mode: &PlanMode,
    plan_label: &str,
    weekly_reset: Option<&str>,
    credits_offered: bool,
) -> String {
    match plan_mode {
        PlanMode::OnCredits => {
            let when = weekly_reset
                .map(format_resets_in)
                .unwrap_or_else(|| "the weekly reset".into());
            format!("Limit hit. Using usage credits until week resets ({when}).")
        }
        PlanMode::LimitHit if credits_offered => {
            "Plan limit reached and Extra Credits are off or used up.".into()
        }
        PlanMode::LimitHit => "Plan limit reached.".into(),
        PlanMode::OnPlan => format!("{plan_label} plan"),
        PlanMode::Unknown => "No usage windows yet.".into(),
    }
}

fn bucket_limit(label: String, bucket: &Bucket, window_secs: i64) -> UsageLimit {
    UsageLimit {
        label,
        used_percent: normalize_pct(bucket.utilization),
        resets_in: reset_label(bucket.resets_at.as_deref()),
        detail: None,
        resets_at: bucket.resets_at.as_deref().and_then(parse_iso_to_unix),
        window_secs: Some(window_secs),
    }
}

fn reset_label(resets_at: Option<&str>) -> String {
    resets_at
        .map(format_resets_in)
        .unwrap_or_else(|| "unknown".into())
}

/// Claude Code signed in with a Console API key only. No plan windows exist;
/// the API row is the whole picture.
pub(super) fn api_only_bundle(note: &str) -> ProviderBundle {
    let mut bundle = bundle_from_windows(
        &UsageWindows::default(),
        "",
        None,
        &AccountSignals {
            has_api: true,
            ..Default::default()
        },
        note,
        None,
    );
    bundle.account.plan_mode_note =
        "API key account. Plan limits do not apply; Console spend is billed separately.".into();
    bundle.provider.confidence = Confidence::Medium;
    bundle.confidence = Confidence::Medium;
    bundle.resets_in = None;
    bundle.reset_detail = None;
    bundle
}

#[derive(Default)]
struct ScopedBuckets {
    session: Option<Bucket>,
    weekly: Option<Bucket>,
    fable: Option<Bucket>,
    opus: Option<Bucket>,
    sonnet: Option<Bucket>,
}

/// Mirrors Claude Monitor `mapLimitsArray`.
fn map_limits_array(limits: &[LimitRow]) -> ScopedBuckets {
    let mut out = ScopedBuckets::default();
    for limit in limits {
        // Claude Monitor uses `limit.percent` (integer) as utilization; precise
        // is only a fallback when percent is absent.
        let utilization = limit.percent.map(|p| p as f64).or(limit.percent_precise);
        let Some(utilization) = utilization else {
            continue;
        };
        let entry = Bucket {
            utilization,
            resets_at: limit.resets_at.clone(),
        };
        match limit.kind.as_deref() {
            Some("session") => out.session = Some(entry),
            Some("weekly_all") => out.weekly = Some(entry),
            Some("weekly_scoped") => {
                let model = limit
                    .model_display_name
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if model.contains("fable") {
                    out.fable = Some(entry);
                } else if model.contains("opus") {
                    out.opus = Some(entry);
                } else if model.contains("sonnet") {
                    out.sonnet = Some(entry);
                }
            }
            _ => {}
        }
    }
    out
}

/// Prefer limits-array entry; fall back to legacy flat bucket.
fn pick_bucket(scoped: Option<&Bucket>, flat: Option<&Window>) -> Option<Bucket> {
    if let Some(b) = scoped {
        return Some(b.clone());
    }
    flat.and_then(|w| {
        let utilization = w.utilization?;
        Some(Bucket {
            utilization,
            resets_at: w.resets_at.clone(),
        })
    })
}

#[derive(Default)]
struct ExtraView {
    /// Percent of the monthly cap. None when there is no cap.
    percent: Option<u32>,
    /// "$312.06 / $400.00".
    detail: Option<String>,
    /// Spend with no cap to measure against, e.g. "$41.20".
    uncapped_spent: Option<String>,
}

/// Amounts are minor units; `decimal_places` says how many (cents when absent).
/// A wallet the user switched off shows nothing: it cannot pay for anything.
fn map_extra(extra: Option<&ExtraCredits>) -> ExtraView {
    let Some(extra) = extra else {
        return ExtraView::default();
    };
    if extra.is_enabled == Some(false) || extra.user_disabled {
        return ExtraView::default();
    }
    let minor = 10f64.powi(extra.decimal_places.unwrap_or(2).min(6) as i32);
    let currency = if extra.currency.is_empty() {
        "USD"
    } else {
        extra.currency.as_str()
    };
    let used_major = extra.used_credits / minor;
    let Some(limit) = extra.monthly_limit.filter(|l| *l > 0.0) else {
        return ExtraView {
            uncapped_spent: (used_major > 0.0).then(|| format_money(used_major, currency)),
            ..Default::default()
        };
    };
    let raw_pct = extra
        .utilization
        .unwrap_or((extra.used_credits / limit) * 100.0);
    ExtraView {
        // Spend can pass the cap; below it, 100 is never shown early.
        percent: Some(if raw_pct < 100.0 {
            crate::providers::meter::percent(raw_pct)
        } else {
            raw_pct.round().min(9999.0) as u32
        }),
        detail: Some(format!(
            "{} / {}",
            format_money(used_major, currency),
            format_money(limit / minor, currency)
        )),
        uncapped_spent: None,
    }
}

fn format_money(major: f64, currency: &str) -> String {
    match currency {
        "EUR" => format!("€{major:.2}"),
        "USD" => format!("${major:.2}"),
        other => format!("{major:.2} {other}"),
    }
}

fn normalize_pct(value: f64) -> u32 {
    crate::providers::meter::percent(value)
}

fn push_model(models: &mut Vec<ModelUsage>, name: &str, percent: Option<u32>) {
    let Some(percent) = percent else {
        return;
    };
    models.push(ModelUsage {
        id: format!("claude-{}", name.to_ascii_lowercase()),
        name: name.into(),
        source: "claude".into(),
        used_percent: percent,
        tokens_label: "plan".into(),
        remaining_percent: 100u32.saturating_sub(percent),
    });
}

/// Included Console credit is a known plan fact. Live spend needs the Cost
/// Analytics API, which an individual claude.ai login cannot call.
fn api_meter_detail(plan_label: &str, has_api: bool) -> Option<String> {
    if !has_api {
        return None;
    }
    Some(match super::console_cost::included_credit(plan_label) {
        Some(usd) => format!("${usd} included this month"),
        None => "Console spend is separate from the plan".into(),
    })
}

fn resolve_plan_mode(session: Option<u32>, weekly: Option<u32>, credits_usable: bool) -> PlanMode {
    let exhausted = session.unwrap_or(0) >= 100 || weekly.unwrap_or(0) >= 100;
    if exhausted && credits_usable {
        PlanMode::OnCredits
    } else if exhausted {
        PlanMode::LimitHit
    } else if session.is_some() || weekly.is_some() {
        PlanMode::OnPlan
    } else {
        PlanMode::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::IndividualTier;

    #[test]
    fn extra_credits_below_the_cap_never_show_as_spent() {
        let extra = |utilization: f64| ExtraCredits {
            is_enabled: Some(true),
            user_disabled: false,
            spend_limit_reached: false,
            used_credits: 0.0,
            monthly_limit: Some(40000.0),
            utilization: Some(utilization),
            currency: "USD".into(),
            decimal_places: None,
        };
        assert_eq!(map_extra(Some(&extra(99.6))).percent, Some(99));
        assert_eq!(map_extra(Some(&extra(100.0))).percent, Some(100));
        assert_eq!(map_extra(Some(&extra(130.4))).percent, Some(130));
    }

    fn sample_ultra_on_credits() -> UsageWindows {
        UsageWindows {
            five_hour: None,
            seven_day: Some(Window {
                utilization: Some(100.0),
                resets_at: Some("2026-12-07T06:00:00Z".into()),
            }),
            seven_day_opus: None,
            seven_day_sonnet: None,
            seven_day_omelette: None,
            extra: Some(ExtraCredits {
                is_enabled: Some(true),
                user_disabled: false,
                spend_limit_reached: false,
                used_credits: 30881.0,
                monthly_limit: Some(40000.0),
                utilization: Some(77.2025),
                currency: "USD".into(),
                decimal_places: None,
            }),
            limits: vec![
                LimitRow {
                    kind: Some("weekly_all".into()),
                    percent: Some(100),
                    percent_precise: Some(100.0),
                    resets_at: Some("2026-12-07T06:00:00Z".into()),
                    model_display_name: None,
                },
                LimitRow {
                    kind: Some("weekly_scoped".into()),
                    percent: Some(57),
                    percent_precise: Some(56.3),
                    resets_at: Some("2026-12-07T05:59:59Z".into()),
                    model_display_name: Some("Fable".into()),
                },
            ],
        }
    }

    #[test]
    fn prefers_limits_array_and_maps_fable_and_cents() {
        let bundle = bundle_from_windows(
            &sample_ultra_on_credits(),
            "max",
            Some("default_claude_max_20x"),
            &AccountSignals {
                organization_type: Some("claude_max".into()),
                plan_display_name: Some("Ultra".into()),
                has_api: true,
                ..Default::default()
            },
            "test",
            None,
        );
        assert_eq!(bundle.account.tier, IndividualTier::Ultra);
        assert_eq!(bundle.account.plan_mode, PlanMode::OnCredits);
        assert_eq!(bundle.session_used_percent, None);
        assert_eq!(bundle.weekly_used_percent, Some(100));
        assert_eq!(bundle.extra_used_percent, Some(77));
        assert_eq!(bundle.extra_detail.as_deref(), Some("$308.81 / $400.00"));
        assert_eq!(bundle.models.len(), 1);
        assert_eq!(bundle.models[0].name, "Fable");
        assert_eq!(bundle.models[0].used_percent, 57);
        assert_eq!(
            bundle.account.pockets,
            vec![
                crate::providers::AccountPocket::Individual,
                crate::providers::AccountPocket::Api
            ]
        );
    }

    #[test]
    fn max_plan_keeps_session_from_limits() {
        let windows = UsageWindows {
            five_hour: Some(Window {
                utilization: Some(10.0),
                resets_at: Some("2026-12-06T12:00:00Z".into()),
            }),
            seven_day: Some(Window {
                utilization: Some(50.0),
                resets_at: None,
            }),
            seven_day_opus: None,
            seven_day_sonnet: None,
            seven_day_omelette: None,
            extra: Some(ExtraCredits {
                is_enabled: Some(true),
                user_disabled: false,
                spend_limit_reached: false,
                used_credits: 62.0,
                monthly_limit: Some(100.0),
                utilization: None,
                currency: "EUR".into(),
                decimal_places: None,
            }),
            limits: vec![
                LimitRow {
                    kind: Some("session".into()),
                    percent: Some(34),
                    percent_precise: Some(34.2),
                    resets_at: Some("2026-12-06T14:00:00Z".into()),
                    model_display_name: None,
                },
                LimitRow {
                    kind: Some("weekly_all".into()),
                    percent: Some(64),
                    percent_precise: Some(64.0),
                    resets_at: None,
                    model_display_name: None,
                },
                LimitRow {
                    kind: Some("weekly_scoped".into()),
                    percent: Some(46),
                    percent_precise: Some(46.0),
                    resets_at: None,
                    model_display_name: Some("Fable".into()),
                },
            ],
        };
        let bundle = bundle_from_windows(
            &windows,
            "max",
            Some("default_claude_max_5x"),
            &AccountSignals::default(),
            "test",
            None,
        );
        assert_eq!(bundle.account.tier, IndividualTier::Max);
        assert_eq!(bundle.session_used_percent, Some(34));
        assert_eq!(bundle.weekly_used_percent, Some(64));
        assert_eq!(bundle.extra_used_percent, Some(62));
        assert_eq!(bundle.extra_detail.as_deref(), Some("€0.62 / €1.00"));
        assert_eq!(bundle.models[0].used_percent, 46);
    }

    fn limit(kind: &str, percent: u32, resets_at: Option<&str>, model: Option<&str>) -> LimitRow {
        LimitRow {
            kind: Some(kind.into()),
            percent: Some(percent),
            percent_precise: Some(percent as f64),
            resets_at: resets_at.map(Into::into),
            model_display_name: model.map(Into::into),
        }
    }

    fn credits(used: f64, limit: f64) -> ExtraCredits {
        ExtraCredits {
            is_enabled: Some(true),
            user_disabled: false,
            spend_limit_reached: false,
            used_credits: used,
            monthly_limit: Some(limit),
            utilization: None,
            currency: "USD".into(),
            decimal_places: None,
        }
    }

    fn snapshot_of(bundle: ProviderBundle) -> crate::providers::UsageSnapshot {
        crate::providers::merge_bundles(vec![bundle], &[], Confidence::High, None)
    }

    const LATER: &str = "2099-01-01T00:00:00Z";

    #[test]
    fn pro_session_drives_the_ring_and_weekly_stays_a_row() {
        let windows = UsageWindows {
            limits: vec![
                limit("session", 42, Some(LATER), None),
                limit("weekly_all", 18, Some(LATER), None),
            ],
            ..Default::default()
        };
        let bundle = bundle_from_windows(
            &windows,
            "pro",
            Some("default_claude_ai"),
            &AccountSignals::default(),
            "t",
            None,
        );
        assert_eq!(bundle.account.tier, IndividualTier::Pro);
        assert_eq!(bundle.account.plan_mode, PlanMode::OnPlan);
        let snap = snapshot_of(bundle);
        assert_eq!(snap.kpis.primary_label, "Current Session");
        assert_eq!(snap.kpis.primary_used_percent, 42);
        assert_eq!(snap.kpis.weekly_used_percent, 18);
        assert_ne!(snap.kpis.weekly_resets_in, "n/a");
    }

    #[test]
    fn spent_week_beats_a_quiet_session_on_the_ring() {
        let windows = UsageWindows {
            limits: vec![
                limit("session", 20, Some(LATER), None),
                limit("weekly_all", 100, Some(LATER), None),
            ],
            ..Default::default()
        };
        let bundle = bundle_from_windows(
            &windows,
            "max",
            Some("default_claude_max_5x"),
            &AccountSignals::default(),
            "t",
            None,
        );
        assert_eq!(bundle.account.plan_mode, PlanMode::LimitHit);
        let snap = snapshot_of(bundle);
        assert_eq!(snap.kpis.primary_label, "Weekly · all models");
        assert_eq!(snap.kpis.primary_used_percent, 100);
        assert_eq!(snap.kpis.session_used_percent, Some(20));
    }

    #[test]
    fn credits_that_are_off_or_spent_do_not_count_as_on_credits() {
        for extra in [
            ExtraCredits {
                is_enabled: Some(false),
                ..credits(10.0, 1000.0)
            },
            ExtraCredits {
                user_disabled: true,
                ..credits(10.0, 1000.0)
            },
            ExtraCredits {
                spend_limit_reached: true,
                ..credits(10.0, 1000.0)
            },
            credits(1000.0, 1000.0),
        ] {
            let windows = UsageWindows {
                extra: Some(extra),
                limits: vec![limit("weekly_all", 100, Some(LATER), None)],
                ..Default::default()
            };
            let bundle = bundle_from_windows(
                &windows,
                "max",
                Some("default_claude_max_20x"),
                &AccountSignals::default(),
                "t",
                None,
            );
            assert_eq!(bundle.account.plan_mode, PlanMode::LimitHit);
            let snap = snapshot_of(bundle);
            assert_eq!(snap.kpis.primary_label, "Weekly · all models");
        }
    }

    #[test]
    fn ultra_on_credits_puts_extra_credits_on_the_ring() {
        let snap = snapshot_of(bundle_from_windows(
            &sample_ultra_on_credits(),
            "max",
            Some("default_claude_max_20x"),
            &AccountSignals::default(),
            "t",
            None,
        ));
        assert_eq!(snap.kpis.primary_label, "Extra Credits");
        assert_eq!(snap.kpis.primary_used_percent, 77);
        assert_eq!(snap.kpis.session_used_percent, None);
    }

    #[test]
    fn ultra_ring_takes_a_fuller_model_cap() {
        let windows = UsageWindows {
            limits: vec![
                limit("weekly_all", 30, Some(LATER), None),
                limit("weekly_scoped", 70, Some(LATER), Some("Fable")),
            ],
            ..Default::default()
        };
        let snap = snapshot_of(bundle_from_windows(
            &windows,
            "max",
            Some("default_claude_max_20x"),
            &AccountSignals::default(),
            "t",
            None,
        ));
        assert_eq!(snap.kpis.primary_label, "Fable weekly");
        assert_eq!(snap.kpis.primary_used_percent, 70);
        assert_eq!(snap.kpis.session_used_percent, None);
    }

    #[test]
    fn weekly_without_a_reset_time_still_shows() {
        let windows = UsageWindows {
            limits: vec![limit("weekly_all", 64, None, None)],
            ..Default::default()
        };
        let bundle =
            bundle_from_windows(&windows, "pro", None, &AccountSignals::default(), "t", None);
        assert_eq!(bundle.weekly_resets_in.as_deref(), Some("unknown"));
        let snap = snapshot_of(bundle);
        assert_eq!(snap.kpis.weekly_used_percent, 64);
        assert_eq!(snap.kpis.weekly_resets_in, "unknown");
    }

    #[test]
    fn free_with_an_empty_usage_page_explains_itself() {
        let bundle = bundle_from_windows(
            &UsageWindows::default(),
            "",
            Some("default_claude_ai"),
            &AccountSignals::default(),
            "t",
            None,
        );
        assert_eq!(bundle.account.tier, IndividualTier::Free);
        assert_eq!(bundle.account.plan_mode, PlanMode::Unknown);
        assert!(bundle.account.plan_mode_note.contains("Free"));
        assert!(bundle.provider.limits.is_empty());
    }

    #[test]
    fn team_seat_keeps_session_and_team_identity() {
        let windows = UsageWindows {
            limits: vec![
                limit("session", 5, Some(LATER), None),
                limit("weekly_all", 9, Some(LATER), None),
            ],
            ..Default::default()
        };
        let bundle = bundle_from_windows(
            &windows,
            "team",
            Some("default_claude_max_20x"),
            &AccountSignals {
                organization_type: Some("claude_team".into()),
                ..Default::default()
            },
            "t",
            None,
        );
        assert_eq!(bundle.account.mode, crate::providers::AccountMode::Team);
        assert_eq!(bundle.account.plan_label, "Team");
        assert_eq!(bundle.session_used_percent, Some(5));
        assert!(bundle.api_detail.is_none());
    }

    #[test]
    fn api_only_login_has_an_api_row_and_no_plan_meters() {
        let bundle = api_only_bundle("t");
        assert_eq!(bundle.account.mode, crate::providers::AccountMode::Api);
        assert_eq!(
            bundle.account.pockets,
            vec![crate::providers::AccountPocket::Api]
        );
        assert_eq!(bundle.account.plan_label, "API");
        assert!(bundle.api_detail.is_some());
        assert!(bundle.provider.limits.is_empty());
        let snap = snapshot_of(bundle);
        assert_eq!(snap.kpis.weekly_resets_in, "n/a");
        assert!(snap.kpis.session_used_percent.is_none());
    }
}
