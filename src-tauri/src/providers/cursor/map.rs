//! Map Cursor's current-period payload into provider limits.
//!
//! Included spend, Auto, and API are separate pools. On-demand is a third
//! wallet and stays off the included percent.

use serde_json::Value;

use crate::providers::timefmt::{
    format_resets_in_unix, format_resets_in_unix_ms, parse_iso_to_unix,
};
use crate::providers::InfoRow;
use crate::providers::{
    AccountInfo, AccountMode, Confidence, IndividualTier, PlanMode, ProviderBundle, ProviderUsage,
    UsageLimit,
};

/// A pool billed on the cycle; `apply_billing_cycle` fills in its window.
fn cycle_limit(label: &str, percent: u32, resets: &str, detail: Option<String>) -> UsageLimit {
    UsageLimit {
        label: label.into(),
        used_percent: percent,
        resets_in: resets.into(),
        detail,
        resets_at: None,
        window_secs: None,
    }
}

/// The included pools: Auto and API when reported, else included spend.
fn included_pools(usage: &Value, resets: &str) -> Vec<UsageLimit> {
    let pools: Vec<UsageLimit> = [
        ("Cursor models", "autoPercentUsed"),
        ("Other models", "apiPercentUsed"),
    ]
    .into_iter()
    .filter_map(|(label, key)| {
        json_percent(usage, key).map(|percent| cycle_limit(label, percent, resets, None))
    })
    .collect();
    if pools.is_empty() {
        included_usage(usage, resets).into_iter().collect()
    } else {
        pools
    }
}

fn cursor_note(identity: &CursorIdentity, empty: bool) -> String {
    let seat = match &identity.option {
        Some(option) => format!("{} {option}", identity.account_type),
        None => identity.account_type.clone(),
    };
    if empty {
        format!("Cursor {seat} is signed in, but this period has no usage figures.")
    } else {
        format!("Cursor {seat} usage for this billing period.")
    }
}

/// The usage summary's on-demand wallet, when the period payload had none.
fn summary_on_demand_rows(limits: &mut Vec<UsageLimit>, info: &mut Vec<InfoRow>, summary: &Value) {
    let has_on_demand = limits
        .iter()
        .any(|limit| limit.label == "On-demand" || limit.label == "Team spend")
        || !info.is_empty();
    if has_on_demand {
        return;
    }
    if let Some((percent, detail)) = summary_on_demand(summary) {
        let resets = resets_for(limits);
        limits.push(cycle_limit("On-demand", percent, &resets, Some(detail)));
    }
    info.extend(summary_uncapped_spend(summary));
}

/// Everything but Grok Bot runs on the billing cycle. A row that already
/// knows its window (Grok's week) keeps it even without a reset time.
fn apply_billing_cycle(limits: &mut [UsageLimit], period: &Value, cycle_end: Option<i64>) {
    let cycle_start = json_i64(period, "billingCycleStart").map(|raw| to_unix_ms(raw) / 1000);
    let cycle_end_secs = cycle_end.map(|raw| to_unix_ms(raw) / 1000);
    let cycle_secs = match (cycle_start, cycle_end_secs) {
        (Some(start), Some(end)) if end > start => Some(end - start),
        _ => None,
    };
    for limit in limits
        .iter_mut()
        .filter(|l| l.resets_at.is_none() && l.window_secs.is_none())
    {
        limit.resets_at = cycle_end_secs;
        limit.window_secs = cycle_secs;
    }
}

pub(super) fn bundle_from_cursor(
    membership: &str,
    plan_info: &Value,
    period: &Value,
    grok_bot: &Value,
    summary: &Value,
    updated_at: Option<String>,
) -> ProviderBundle {
    let plan_name = plan_info
        .pointer("/planInfo/planName")
        .and_then(|v| v.as_str());
    let summary_membership = summary.get("membershipType").and_then(|v| v.as_str());
    let identity = resolve_cursor_account(membership, plan_name, summary_membership, period);
    let plan = identity
        .option
        .clone()
        .unwrap_or_else(|| identity.account_type.clone());
    let usage = period.get("planUsage").unwrap_or(period);
    let cycle_end = json_i64(period, "billingCycleEnd")
        .or_else(|| json_i64(plan_info, "/planInfo/billingCycleEnd"));
    let resets = cycle_end
        .map(|raw| format_resets_in_unix_ms(to_unix_ms(raw)))
        .unwrap_or_else(|| "n/a".into());

    let mut limits = included_pools(usage, &resets);
    let mut info = Vec::new();
    match on_demand(period.get("spendLimitUsage")) {
        Some(OnDemand::Capped {
            percent,
            detail,
            pooled,
        }) => limits.push(cycle_limit(
            // A pooled limit is the team's wallet, not this seat's.
            if pooled { "Team spend" } else { "On-demand" },
            percent,
            &resets,
            Some(detail),
        )),
        Some(OnDemand::Uncapped { spent }) => info.push(InfoRow {
            label: "On-demand spent".into(),
            detail: format!("{spent} this cycle"),
        }),
        None => {}
    }
    if let Some(limit) = grok_bot_weekly(grok_bot) {
        limits.push(limit);
    }
    if !limits
        .iter()
        .any(|limit| PLAN_LABELS.contains(&limit.label.as_str()))
    {
        limits.splice(0..0, summary_plan_limits(summary, &resets));
    }
    summary_on_demand_rows(&mut limits, &mut info, summary);
    // A seat with spend but no meter has no bar to carry the reset or the
    // kind of plan, so they get rows of their own.
    if limits.is_empty() && !info.is_empty() {
        info.extend(pooled_seat_rows(plan_info, grok_bot, summary));
    }

    let empty = limits.is_empty() && info.is_empty();
    let confidence = if empty {
        Confidence::Unavailable
    } else {
        Confidence::High
    };
    let note = cursor_note(&identity, empty);

    apply_billing_cycle(&mut limits, period, cycle_end);
    let hero_label = hero_label(&limits);
    ProviderBundle {
        provider: ProviderUsage {
            id: "cursor".into(),
            name: "Cursor".into(),
            symbol: "Cu".into(),
            plan: plan.clone(),
            account_type: identity.account_type,
            has_api: identity.has_api,
            source: "cursor".into(),
            limits,
            note: String::new(),
            hero_label,
            info,
            fetched_at: None,
            status: crate::providers::ProviderStatus::Connected,
            confidence: confidence.clone(),
            ..Default::default()
        },
        models: Vec::new(),
        account: AccountInfo {
            mode: AccountMode::Unknown,
            tier: IndividualTier::Unknown,
            plan_label: plan,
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
        note,
        updated_at,
    }
}

struct CursorIdentity {
    account_type: String,
    option: Option<String>,
    has_api: bool,
}

fn resolve_cursor_account(
    membership: &str,
    plan_name: Option<&str>,
    summary_membership: Option<&str>,
    period: &Value,
) -> CursorIdentity {
    let sources = [
        membership,
        plan_name.unwrap_or(""),
        summary_membership.unwrap_or(""),
    ];
    let words: Vec<String> = sources.iter().flat_map(|source| words_of(source)).collect();
    let has_api = words.iter().any(|word| is_api_word(word));
    let enterprise = words.iter().any(|word| word == "enterprise");
    let team = words
        .iter()
        .any(|word| matches!(word.as_str(), "team" | "teams" | "business"))
        || period
            .pointer("/spendLimitUsage/limitType")
            .and_then(|v| v.as_str())
            .is_some_and(|kind| kind.eq_ignore_ascii_case("team"))
        || period
            .pointer("/spendLimitUsage/pooledLimit")
            .and_then(json_number)
            .unwrap_or(0.0)
            > 0.0;
    let account_type = if enterprise {
        "Enterprise"
    } else if team {
        "Team"
    } else if has_api && option_in(&words, false).is_none() {
        "API"
    } else {
        "Personal"
    };
    let option = match account_type {
        "Team" => option_in(&words, true),
        "Personal" => option_in(&words, false),
        _ => None,
    };
    CursorIdentity {
        account_type: account_type.into(),
        option,
        has_api: has_api && account_type != "API",
    }
}

/// Words are split on `_`, so `usage_api` arrives as `usage`, `api`.
fn is_api_word(word: &str) -> bool {
    word == "api"
}

fn option_in(words: &[String], team: bool) -> Option<String> {
    let order: &[&str] = if team {
        &["ultra", "super", "premium"]
    } else {
        &[
            "ultra", "super", "premium", "proplus", "plus", "pro", "free",
        ]
    };
    for key in order {
        if words.iter().any(|word| word == key) {
            return Some(option_label(key).into());
        }
    }
    None
}

fn option_label(key: &str) -> &'static str {
    match key {
        "ultra" => "Ultra",
        "super" => "Super",
        "premium" => "Premium",
        "plus" => "Plus",
        "proplus" => "Pro+",
        "pro" => "Pro",
        _ => "Free",
    }
}

fn words_of(source: &str) -> Vec<String> {
    source
        .to_ascii_lowercase()
        .replace("pro+", " proplus ")
        .replace("pro_plus", "proplus")
        .replace("pro plus", "proplus")
        .replace("pro-plus", "proplus")
        .replace("supergrok", "super")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| match word {
            "hobby" | "trial" => "free".to_string(),
            other => other.to_string(),
        })
        .collect()
}

/// The ring shows the fullest included-plan row; without one, the first row.
fn hero_label(limits: &[UsageLimit]) -> Option<String> {
    limits
        .iter()
        .filter(|limit| PLAN_LABELS.contains(&limit.label.as_str()))
        .fold(None::<&UsageLimit>, |best, limit| match best {
            Some(best) if best.used_percent >= limit.used_percent => Some(best),
            _ => Some(limit),
        })
        .or_else(|| limits.first())
        .map(|limit| limit.label.clone())
}

/// Rows that measure the included plan, as opposed to on-demand or side pools.
pub(crate) const PLAN_LABELS: [&str; 4] = ["Cursor models", "Other models", "Included", "Requests"];

/// Seats without the Auto / API split still report one included total.
/// Only used when the split is missing, so separate pools are never blended.
fn included_usage(plan: &Value, resets: &str) -> Option<UsageLimit> {
    let spend = json_f64(plan, "includedSpend");
    let limit = json_f64(plan, "limit").filter(|limit| *limit > 0.0);
    let percent = json_f64(plan, "totalPercentUsed")
        .filter(|p| p.is_finite())
        .or_else(|| Some(spend? / limit? * 100.0))?;
    let detail = match (spend, limit) {
        (Some(spend), Some(limit)) => Some(format!("{} / {}", money(spend), money(limit))),
        _ => None,
    };
    Some(UsageLimit {
        label: "Included".into(),
        used_percent: cap_percent(percent),
        resets_in: resets.into(),
        detail,
        resets_at: None,
        window_secs: None,
    })
}

fn summary_plan_limits(summary: &Value, resets: &str) -> Vec<UsageLimit> {
    let Some(plan) = summary
        .pointer("/individualUsage/plan")
        .or_else(|| summary.pointer("/teamUsage/plan"))
    else {
        return Vec::new();
    };
    let mut limits = Vec::new();
    if let Some(percent) = json_percent(plan, "autoPercentUsed") {
        limits.push(UsageLimit {
            label: "Cursor models".into(),
            used_percent: percent,
            resets_in: resets.into(),
            detail: None,
            resets_at: None,
            window_secs: None,
        });
    }
    if let Some(percent) = json_percent(plan, "apiPercentUsed") {
        limits.push(UsageLimit {
            label: "Other models".into(),
            used_percent: percent,
            resets_in: resets.into(),
            detail: None,
            resets_at: None,
            window_secs: None,
        });
    }
    if limits.is_empty() {
        if let Some(included) = json_f64(plan, "totalPercentUsed")
            .is_some()
            .then(|| included_usage(plan, resets))
            .flatten()
        {
            limits.push(included);
        } else if let (Some(used), Some(limit)) = (json_f64(plan, "used"), json_f64(plan, "limit"))
        {
            if limit > 0.0 {
                limits.push(UsageLimit {
                    label: "Requests".into(),
                    used_percent: cap_percent(used / limit * 100.0),
                    resets_in: resets.into(),
                    detail: Some(format!("{used:.0} / {limit:.0}")),
                    resets_at: None,
                    window_secs: None,
                });
            }
        }
    }
    limits
}

fn summary_on_demand(summary: &Value) -> Option<(u32, String)> {
    let node = summary
        .pointer("/individualUsage/onDemand")
        .or_else(|| summary.pointer("/teamUsage/onDemand"))?;
    let limit = json_f64(node, "limit")?;
    if limit <= 0.0 {
        return None;
    }
    let used = json_f64(node, "used").unwrap_or(0.0);
    Some((
        cap_percent(used / limit * 100.0),
        format!("{} / {}", money(used), money(limit)),
    ))
}

/// Seats on a pooled contract (Enterprise, token based) have no cap of their
/// own: the summary reports what was spent and a null limit. Spend with no
/// cap is a value, never a bar. "Your spend" is this seat's own; "Team spend"
/// is the whole organisation's usage-billed spend, every seat together.
fn summary_uncapped_spend(summary: &Value) -> Vec<InfoRow> {
    let spent = |pointer: &str| {
        let node = summary.pointer(pointer)?;
        if json_f64(node, "limit").is_some_and(|limit| limit > 0.0) {
            return None;
        }
        json_f64(node, "used").filter(|cents| *cents > 0.0)
    };
    [
        ("Your spend", "/individualUsage/overall"),
        ("On-demand spent", "/individualUsage/onDemand"),
        ("Team spend", "/teamUsage/onDemand"),
    ]
    .into_iter()
    .filter_map(|(label, pointer)| {
        Some(InfoRow {
            label: label.into(),
            detail: format!("{} this cycle", money(spent(pointer)?)),
        })
    })
    .collect()
}

/// When the billing cycle ends and how the seat is billed, for a seat whose
/// figures are values only. The period call repeats "now" as both ends of the
/// cycle for these seats, so the dates come from the summary or the plan.
fn pooled_seat_rows(plan_info: &Value, grok_bot: &Value, summary: &Value) -> Vec<InfoRow> {
    let mut rows = Vec::new();
    let cycle_end = summary
        .get("billingCycleEnd")
        .and_then(|v| v.as_str())
        .and_then(parse_iso_to_unix)
        .or_else(|| {
            json_i64(plan_info, "/planInfo/billingCycleEnd").map(|raw| to_unix_ms(raw) / 1000)
        });
    if let Some(left) = cycle_end
        .map(format_resets_in_unix)
        .filter(|left| left != "now")
    {
        rows.push(InfoRow {
            label: "Billing cycle".into(),
            detail: format!("resets in {left}"),
        });
    }
    let flag = |value: &Value, pointer: &str| value.pointer(pointer).and_then(|v| v.as_bool());
    let pooled = flag(grok_bot, "/usesPooledEnterpriseAllowance") == Some(true);
    let on_demand = flag(summary, "/teamUsage/onDemand/enabled")
        .or_else(|| flag(grok_bot, "/onDemandSettings/enabled"));
    let billing = match (pooled, on_demand) {
        (true, Some(true)) => Some("Pooled, on-demand on"),
        (true, Some(false)) => Some("Pooled, on-demand off"),
        (true, None) => Some("Pooled across the team"),
        (false, Some(true)) => Some("On-demand on"),
        (false, _) => None,
    };
    if let Some(billing) = billing {
        rows.push(InfoRow {
            label: "Billing".into(),
            detail: billing.into(),
        });
    }
    rows
}

fn resets_for(limits: &[UsageLimit]) -> String {
    limits
        .iter()
        .find(|limit| limit.resets_in != "n/a")
        .map(|limit| limit.resets_in.clone())
        .unwrap_or_else(|| "n/a".into())
}

fn grok_bot_weekly(sand: &Value) -> Option<UsageLimit> {
    if sand.is_null() {
        return None;
    }
    if sand.get("isUnified").and_then(|v| v.as_bool()) == Some(true) {
        return None;
    }
    if sand.get("includedLimitZero").and_then(|v| v.as_bool()) == Some(true) {
        return None;
    }
    if sand
        .get("hasNonZeroIncludedLimit")
        .and_then(|v| v.as_bool())
        == Some(false)
    {
        return None;
    }
    let percent = json_percent(sand, "usagePercent")?;
    // Shipped as an ISO string ("2026-12-10T00:00:00.001Z"); older builds sent unix time.
    let reset_at = |key: &str| {
        json_i64(sand, key)
            .map(|raw| to_unix_ms(raw) / 1000)
            .or_else(|| {
                sand.get(key)
                    .and_then(|v| v.as_str())
                    .and_then(parse_iso_to_unix)
            })
    };
    let resets_at = reset_at("nextResetTimestampUtc");
    let window_secs = match (reset_at("currentPeriodStart"), resets_at) {
        (Some(start), Some(end)) if end > start => Some(end - start),
        _ => Some(7 * 86_400),
    };
    Some(UsageLimit {
        label: "Grok Bot weekly".into(),
        used_percent: percent,
        resets_in: resets_at
            .map(format_resets_in_unix)
            .unwrap_or_else(|| "weekly".into()),
        detail: None,
        resets_at,
        window_secs,
    })
}

enum OnDemand {
    Capped {
        percent: u32,
        detail: String,
        pooled: bool,
    },
    /// Spend with no limit set: a value, never a bar.
    Uncapped { spent: String },
}

fn on_demand(spend: Option<&Value>) -> Option<OnDemand> {
    let spend = spend?;
    let (used_key, limit_key, pooled) = if json_f64(spend, "individualLimit").unwrap_or(0.0) > 0.0 {
        ("individualUsed", "individualLimit", false)
    } else if json_f64(spend, "pooledLimit").unwrap_or(0.0) > 0.0 {
        ("pooledUsed", "pooledLimit", true)
    } else {
        let spent = ["individualUsed", "totalSpend", "pooledUsed"]
            .iter()
            .filter_map(|key| json_f64(spend, key))
            .find(|cents| *cents > 0.0)?;
        return Some(OnDemand::Uncapped {
            spent: money(spent),
        });
    };
    let limit = json_f64(spend, limit_key)?;
    let used = json_f64(spend, used_key).unwrap_or(0.0);
    Some(OnDemand::Capped {
        percent: cap_percent(used / limit * 100.0),
        detail: format!("{} / {}", money(used), money(limit)),
        pooled,
    })
}

/// Plan facts from cursor.com's Stripe view and the credit-grant balance:
/// credits left, a pending cancellation, a failed payment. Missing pieces
/// (signed-out cookie, network) add nothing.
pub(super) fn apply_billing(bundle: &mut ProviderBundle, stripe: &Value, grants: &Value, now: i64) {
    let mut rows = Vec::new();

    let grant_cents = if grants.get("hasCreditGrants").and_then(|v| v.as_bool()) == Some(true) {
        let total = json_f64(grants, "totalCents").unwrap_or(0.0);
        let used = json_f64(grants, "usedCents").unwrap_or(0.0);
        (total - used).max(0.0)
    } else {
        0.0
    };
    // Stripe keeps account credit as a negative customer balance.
    let stripe_cents = json_f64(stripe, "customerBalance")
        .filter(|b| *b < 0.0)
        .map(f64::abs)
        .unwrap_or(0.0);
    if grant_cents + stripe_cents > 0.0 {
        rows.push(InfoRow {
            label: "Credits".into(),
            detail: money(grant_cents + stripe_cents),
        });
    }

    if let Some(at) = stripe
        .get("pendingCancellationDate")
        .and_then(|v| match v {
            Value::String(s) => {
                parse_iso_to_unix(s).or_else(|| s.parse::<i64>().ok().map(|n| to_unix_ms(n) / 1000))
            }
            Value::Number(n) => n.as_i64().map(|n| to_unix_ms(n) / 1000),
            _ => None,
        })
        .filter(|at| *at > now)
    {
        rows.push(InfoRow {
            label: "Plan ends".into(),
            detail: format!("in {} (cancelled)", format_resets_in_unix(at)),
        });
    }
    if stripe.get("lastPaymentFailed").and_then(|v| v.as_bool()) == Some(true) {
        rows.push(InfoRow {
            label: "Payment".into(),
            detail: "Last payment failed".into(),
        });
    }
    bundle.provider.info.extend(rows);
}

/// Words that mark a team seat in the Stripe view, added to the membership
/// before the seat is resolved.
pub(super) fn stripe_seat_words(stripe: &Value) -> String {
    if stripe.get("isTeamMember").and_then(|v| v.as_bool()) != Some(true) {
        return String::new();
    }
    let kind = stripe
        .get("teamMembershipType")
        .and_then(|v| v.as_str())
        .unwrap_or("team");
    format!("team {kind}")
}

fn json_percent(value: &Value, key: &str) -> Option<u32> {
    let number = json_f64(value, key)?;
    if !number.is_finite() {
        return None;
    }
    Some(cap_percent(number))
}

fn json_f64(value: &Value, key: &str) -> Option<f64> {
    json_number(value.get(key)?)
}

fn json_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn json_i64(value: &Value, pointer: &str) -> Option<i64> {
    let found = if pointer.starts_with('/') {
        value.pointer(pointer)
    } else {
        value.get(pointer)
    }?;
    match found {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|n| n as i64)),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

/// Cursor sends unix milliseconds, but a few fields have shipped as seconds.
fn to_unix_ms(raw: i64) -> i64 {
    if raw < 1_000_000_000_000 {
        raw.saturating_mul(1000)
    } else {
        raw
    }
}

fn cap_percent(value: f64) -> u32 {
    crate::providers::meter::percent(value)
}

fn money(cents: f64) -> String {
    format!("${:.2}", cents / 100.0)
}

#[cfg(test)]
mod tests {
    use super::super::team::{apply_team, resolve};
    use super::*;
    use serde_json::json;

    #[test]
    fn grok_weekly_keeps_its_own_window_without_a_reset_time() {
        let plan = json!({"planInfo": {"planName": "Ultra"}});
        let period = json!({
            "billingCycleStart": "1767225600000",
            "billingCycleEnd": "1769817600000",
            "planUsage": { "includedSpend": 100, "limit": 40000, "totalPercentUsed": 1, "apiPercentUsed": 2 }
        });
        let grok =
            json!({ "usagePercent": 35, "isUnified": false, "hasNonZeroIncludedLimit": true });
        let bundle = bundle_from_cursor("ultra", &plan, &period, &grok, &Value::Null, None);
        let grok = bundle
            .provider
            .limits
            .iter()
            .find(|l| l.label == "Grok Bot weekly")
            .expect("grok row");
        assert_eq!(grok.window_secs, Some(7 * 86_400));
        assert_eq!(
            grok.resets_at, None,
            "weekly row took the monthly billing reset"
        );
    }

    #[test]
    fn ultra_period_keeps_pools_separate() {
        let plan = json!({"planInfo": {"planName": "Ultra", "billingCycleEnd": "1771077734000"}});
        let period = json!({
            "billingCycleEnd": "1771077734000",
            "planUsage": {
                "includedSpend": 23222,
                "limit": 40000,
                "totalPercentUsed": 15.48,
                "autoPercentUsed": 0,
                "apiPercentUsed": 46.444
            },
            "spendLimitUsage": {
                "individualLimit": 0,
                "individualUsed": 0
            }
        });
        let grok = json!({
            "usagePercent": 35,
            "nextResetTimestampUtc": "2099-01-01T00:00:00.001Z",
            "isUnified": false,
            "hasNonZeroIncludedLimit": true
        });
        let bundle = bundle_from_cursor("ultra", &plan, &period, &grok, &Value::Null, None);
        assert_eq!(bundle.provider.account_type, "Personal");
        assert_eq!(bundle.provider.plan, "Ultra");
        assert_eq!(bundle.provider.limits.len(), 3);
        assert_eq!(bundle.provider.limits[0].label, "Cursor models");
        assert_eq!(bundle.provider.limits[0].used_percent, 0);
        assert_eq!(bundle.provider.limits[1].label, "Other models");
        assert_eq!(bundle.provider.limits[1].used_percent, 46);
        assert_eq!(bundle.provider.limits[2].label, "Grok Bot weekly");
        assert_eq!(bundle.provider.hero_label.as_deref(), Some("Other models"));
        assert_eq!(bundle.provider.limits[2].used_percent, 35);
        assert!(
            bundle.provider.limits[2].resets_in.contains('d'),
            "ISO reset parsed"
        );
        assert!(bundle.session_used_percent.is_none());
        assert!(bundle.weekly_used_percent.is_none());
    }

    #[test]
    fn team_membership_wins_over_a_pro_plan_name() {
        let plan = json!({"planInfo": {"planName": "Pro"}});
        let period = json!({
            "planUsage": {"totalPercentUsed": 10, "limit": 2000, "includedSpend": 200},
            "spendLimitUsage": {"pooledLimit": 50000, "pooledUsed": 12500, "limitType": "team"}
        });
        let bundle = bundle_from_cursor("team", &plan, &period, &Value::Null, &Value::Null, None);
        assert_eq!(bundle.provider.account_type, "Team");
        assert_eq!(bundle.provider.plan, "Team");
        let on_demand = bundle
            .provider
            .limits
            .iter()
            .find(|limit| limit.label == "Team spend")
            .expect("pooled team spend");
        assert_eq!(on_demand.used_percent, 25);
        assert_eq!(on_demand.detail.as_deref(), Some("$125.00 / $500.00"));
    }

    #[test]
    fn personal_options_cover_free_plus_premium_super_and_ultra() {
        for (membership, option) in [
            ("free", "Free"),
            ("plus", "Plus"),
            ("premium", "Premium"),
            ("super", "Super"),
            ("ultra", "Ultra"),
        ] {
            let plan = json!({"planInfo": {"planName": option}});
            let bundle = bundle_from_cursor(
                membership,
                &plan,
                &json!({}),
                &Value::Null,
                &Value::Null,
                None,
            );
            assert_eq!(bundle.provider.account_type, "Personal");
            assert_eq!(bundle.provider.plan, option);
        }
    }

    #[test]
    fn team_keeps_premium_super_or_ultra() {
        let plan = json!({"planInfo": {"planName": "Ultra"}});
        let bundle =
            bundle_from_cursor("team", &plan, &json!({}), &Value::Null, &Value::Null, None);
        assert_eq!(bundle.provider.account_type, "Team");
        assert_eq!(bundle.provider.plan, "Ultra");

        let premium = bundle_from_cursor(
            "business",
            &json!({"planInfo": {"planName": "Premium"}}),
            &json!({}),
            &Value::Null,
            &Value::Null,
            None,
        );
        assert_eq!(premium.provider.account_type, "Team");
        assert_eq!(premium.provider.plan, "Premium");
    }

    #[test]
    fn enterprise_ignores_a_pro_plan_name_and_reads_requests() {
        let summary = json!({
            "membershipType": "enterprise",
            "individualUsage": {
                "plan": {"used": 120, "limit": 500},
                "onDemand": {"used": 2500, "limit": 10000}
            }
        });
        let bundle = bundle_from_cursor(
            "pro",
            &json!({"planInfo": {"planName": "Pro"}}),
            &json!({}),
            &Value::Null,
            &summary,
            None,
        );
        assert_eq!(bundle.provider.account_type, "Enterprise");
        assert_eq!(bundle.provider.plan, "Enterprise");
        assert!(!bundle.provider.has_api);
        let requests = bundle
            .provider
            .limits
            .iter()
            .find(|limit| limit.label == "Requests")
            .expect("request meter");
        assert_eq!(requests.used_percent, 24);
        assert_eq!(requests.detail.as_deref(), Some("120 / 500"));
        let on_demand = bundle
            .provider
            .limits
            .iter()
            .find(|limit| limit.label == "On-demand")
            .expect("on-demand");
        assert_eq!(on_demand.detail.as_deref(), Some("$25.00 / $100.00"));
    }

    #[test]
    fn api_is_its_own_seat_or_a_second_pocket() {
        let only = bundle_from_cursor(
            "api",
            &json!({}),
            &json!({}),
            &Value::Null,
            &Value::Null,
            None,
        );
        assert_eq!(only.provider.account_type, "API");
        assert_eq!(only.provider.plan, "API");
        assert!(!only.provider.has_api);

        let alongside = bundle_from_cursor(
            "ultra",
            &json!({"planInfo": {"planName": "Ultra"}}),
            &json!({}),
            &Value::Null,
            &json!({"membershipType": "usage_api"}),
            None,
        );
        assert_eq!(alongside.provider.account_type, "Personal");
        assert_eq!(alongside.provider.plan, "Ultra");
        assert!(alongside.provider.has_api);
    }

    fn plan_named(name: &str) -> Value {
        json!({"planInfo": {"planName": name}})
    }

    #[test]
    fn pro_plus_free_trial_and_hobby_resolve_to_their_own_options() {
        for (membership, plan_name, expected) in [
            ("pro_plus", "Pro+", "Pro+"),
            ("pro_plus", "", "Pro+"),
            ("pro", "Pro", "Pro"),
            ("free_trial", "", "Free"),
            ("hobby", "Hobby", "Free"),
        ] {
            let bundle = bundle_from_cursor(
                membership,
                &plan_named(plan_name),
                &json!({}),
                &Value::Null,
                &Value::Null,
                None,
            );
            assert_eq!(bundle.provider.account_type, "Personal", "{membership}");
            assert_eq!(bundle.provider.plan, expected, "{membership}");
            assert!(!bundle.provider.has_api, "{membership}");
        }
    }

    #[test]
    fn signed_in_free_seat_with_no_figures_is_not_a_sign_in_error() {
        let bundle = bundle_from_cursor(
            "free",
            &plan_named("Free"),
            &json!({}),
            &Value::Null,
            &Value::Null,
            None,
        );
        assert!(bundle.provider.limits.is_empty());
        assert_eq!(bundle.confidence, Confidence::Unavailable);
        assert!(bundle.note.contains("signed in"));
    }

    #[test]
    fn team_without_the_auto_api_split_shows_included_usage() {
        let period = json!({
            "billingCycleEnd": 4_102_444_800i64,
            "planUsage": {"totalPercentUsed": 10.4, "limit": 2000, "includedSpend": 208},
            "spendLimitUsage": {"pooledLimit": 50000, "pooledUsed": 12500, "limitType": "team"}
        });
        let bundle = bundle_from_cursor(
            "team",
            &plan_named("Team"),
            &period,
            &Value::Null,
            &Value::Null,
            None,
        );
        let labels: Vec<_> = bundle
            .provider
            .limits
            .iter()
            .map(|l| l.label.as_str())
            .collect();
        assert_eq!(labels, vec!["Included", "Team spend"]);
        let included = &bundle.provider.limits[0];
        assert_eq!(included.used_percent, 10);
        assert_eq!(included.detail.as_deref(), Some("$2.08 / $20.00"));
        // Seconds were normalized to milliseconds: the year-2100 reset is days away, not "now".
        assert!(
            included.resets_in.ends_with('h') && included.resets_in.contains('d'),
            "{}",
            included.resets_in
        );
    }

    #[test]
    fn split_pools_never_add_a_blended_included_row() {
        let period = json!({"planUsage": {"autoPercentUsed": 5, "apiPercentUsed": 60, "totalPercentUsed": 33}});
        let bundle = bundle_from_cursor(
            "pro",
            &plan_named("Pro"),
            &period,
            &Value::Null,
            &Value::Null,
            None,
        );
        let labels: Vec<_> = bundle
            .provider
            .limits
            .iter()
            .map(|l| l.label.as_str())
            .collect();
        assert_eq!(labels, vec!["Cursor models", "Other models"]);
    }

    #[test]
    fn enterprise_summary_with_a_percent_reads_as_included() {
        let summary = json!({
            "membershipType": "enterprise",
            "teamUsage": {"plan": {"totalPercentUsed": 72}}
        });
        let bundle = bundle_from_cursor(
            "enterprise",
            &json!({}),
            &json!({}),
            &Value::Null,
            &summary,
            None,
        );
        assert_eq!(bundle.provider.account_type, "Enterprise");
        assert_eq!(bundle.provider.limits.len(), 1);
        assert_eq!(bundle.provider.limits[0].label, "Included");
        assert_eq!(bundle.provider.limits[0].used_percent, 72);
    }

    #[test]
    fn team_api_pocket_shows_beside_the_team_badge() {
        let bundle = bundle_from_cursor(
            "team",
            &plan_named("Ultra"),
            &json!({}),
            &Value::Null,
            &json!({"membershipType": "team_api"}),
            None,
        );
        assert_eq!(bundle.provider.account_type, "Team");
        assert_eq!(bundle.provider.plan, "Ultra");
        assert!(bundle.provider.has_api);
    }

    #[test]
    fn grok_bot_hidden_when_unified_or_without_an_included_limit() {
        for sand in [
            json!({"usagePercent": 10, "isUnified": true}),
            json!({"usagePercent": 10, "includedLimitZero": true}),
            json!({"usagePercent": 10, "hasNonZeroIncludedLimit": false}),
        ] {
            let bundle = bundle_from_cursor(
                "ultra",
                &plan_named("Ultra"),
                &json!({}),
                &sand,
                &Value::Null,
                None,
            );
            assert!(bundle
                .provider
                .limits
                .iter()
                .all(|l| l.label != "Grok Bot weekly"));
        }
    }

    #[test]
    fn a_pooled_enterprise_seat_shows_its_spend_as_values() {
        // A token-based Enterprise contract: no seat cap, an empty period.
        let period = json!({
            "billingCycleStart": "1796756183414",
            "billingCycleEnd": "1796756183414",
            "displayThreshold": 100
        });
        let summary = json!({
            "membershipType": "enterprise",
            "limitType": "team",
            "individualUsage": {"overall": {"enabled": false, "limit": null, "remaining": null, "used": 45}},
            "teamUsage": {"onDemand": {"enabled": true, "limit": null, "remaining": null, "used": 373652}}
        });
        let bundle = bundle_from_cursor(
            "enterprise team ORG_TOKEN_BASED_CONTRACT",
            &plan_named("Enterprise"),
            &period,
            &Value::Null,
            &summary,
            None,
        );
        assert_eq!(bundle.provider.account_type, "Enterprise");
        assert!(bundle.provider.limits.is_empty(), "no cap, so no bar");
        assert_eq!(
            bundle.provider.info[..2],
            [
                InfoRow {
                    label: "Your spend".into(),
                    detail: "$0.45 this cycle".into()
                },
                InfoRow {
                    label: "Team spend".into(),
                    detail: "$3736.52 this cycle".into()
                },
            ]
        );
        assert_eq!(bundle.confidence, Confidence::High);
        assert!(!bundle.note.contains("no usage figures"), "{}", bundle.note);
    }

    #[test]
    fn a_pooled_seat_says_when_its_cycle_ends_how_it_is_billed_and_its_team() {
        let summary = json!({
            "membershipType": "enterprise",
            "billingCycleEnd": "2099-01-01T00:00:00.000Z",
            "individualUsage": {"overall": {"limit": null, "used": 45}},
            "teamUsage": {"onDemand": {"enabled": true, "limit": null, "used": 373652}}
        });
        let grok = json!({"usesPooledEnterpriseAllowance": true});
        let mut bundle = bundle_from_cursor(
            "enterprise",
            &plan_named("Enterprise"),
            &json!({"billingCycleStart": "1796756183414", "billingCycleEnd": "1796756183414"}),
            &grok,
            &summary,
            None,
        );
        let team = resolve(None, Some(r#"{"teamId":7,"name":" Acme Mining "}"#), None);
        apply_team(&mut bundle, team.name.as_deref());
        let row = |label: &str| {
            bundle
                .provider
                .info
                .iter()
                .find(|r| r.label == label)
                .map(|r| r.detail.clone())
        };
        let cycle = row("Billing cycle").expect("cycle row");
        assert!(
            cycle.starts_with("resets in ") && cycle.contains('d'),
            "{cycle}"
        );
        assert_eq!(row("Billing").as_deref(), Some("Pooled, on-demand on"));
        assert_eq!(row("Team").as_deref(), Some("Acme Mining"));
        assert!(bundle.provider.limits.is_empty());
    }

    #[test]
    fn seats_with_meters_or_no_figures_get_no_cycle_or_billing_rows() {
        let grok = json!({"usesPooledEnterpriseAllowance": true});
        let cycle = json!({"billingCycleEnd": "2099-01-01T00:00:00.000Z"});
        // No figures at all: still "signed in, no figures", not a row of facts.
        let empty =
            bundle_from_cursor("free", &plan_named("Free"), &json!({}), &grok, &cycle, None);
        assert!(empty.provider.info.is_empty(), "{:?}", empty.provider.info);
        assert_eq!(empty.confidence, Confidence::Unavailable);
        // A meter already shows its reset.
        let period = json!({"planUsage": {"autoPercentUsed": 1, "apiPercentUsed": 2}});
        let metered = bundle_from_cursor("pro", &plan_named("Pro"), &period, &grok, &cycle, None);
        assert!(
            metered.provider.info.is_empty(),
            "{:?}",
            metered.provider.info
        );
        // A missing or damaged team cache adds nothing.
        let mut bundle = empty;
        for cached in [None, Some("not json"), Some(r#"{"name":"  "}"#)] {
            apply_team(&mut bundle, resolve(None, cached, None).name.as_deref());
        }
        assert!(bundle.provider.info.is_empty());
    }

    #[test]
    fn a_capped_summary_wallet_is_not_repeated_as_a_value() {
        let summary = json!({
            "membershipType": "enterprise",
            "individualUsage": {
                "plan": {"used": 120, "limit": 500},
                "onDemand": {"used": 2500, "limit": 10000}
            }
        });
        let bundle = bundle_from_cursor(
            "enterprise",
            &plan_named("Enterprise"),
            &json!({}),
            &Value::Null,
            &summary,
            None,
        );
        assert!(
            bundle.provider.info.is_empty(),
            "{:?}",
            bundle.provider.info
        );
    }

    #[test]
    fn uncapped_on_demand_spend_is_a_value() {
        let period = json!({
            "planUsage": {"autoPercentUsed": 1, "apiPercentUsed": 2},
            "spendLimitUsage": {"individualUsed": 4120, "limitType": "user"}
        });
        let bundle = bundle_from_cursor(
            "pro",
            &plan_named("Pro"),
            &period,
            &Value::Null,
            &Value::Null,
            None,
        );
        assert!(bundle
            .provider
            .limits
            .iter()
            .all(|l| l.label != "On-demand"));
        assert_eq!(
            bundle.provider.info,
            vec![InfoRow {
                label: "On-demand spent".into(),
                detail: "$41.20 this cycle".into()
            }]
        );
    }

    #[test]
    fn billing_adds_credits_cancellation_and_payment_trouble() {
        let mut bundle = bundle_from_cursor(
            "ultra",
            &plan_named("Ultra"),
            &json!({}),
            &Value::Null,
            &Value::Null,
            None,
        );
        let now = 1_796_666_262;
        apply_billing(
            &mut bundle,
            &json!({"customerBalance": -1500, "pendingCancellationDate": "2026-12-20T00:00:00Z", "lastPaymentFailed": true}),
            &json!({"hasCreditGrants": true, "totalCents": 5000, "usedCents": 1000}),
            now,
        );
        let labels: Vec<_> = bundle
            .provider
            .info
            .iter()
            .map(|r| (r.label.as_str(), r.detail.as_str()))
            .collect();
        assert_eq!(labels[0], ("Credits", "$55.00"));
        assert_eq!(labels[1].0, "Plan ends");
        assert!(labels[1].1.ends_with("(cancelled)"));
        assert_eq!(labels[2], ("Payment", "Last payment failed"));

        let mut quiet = bundle_from_cursor(
            "ultra",
            &plan_named("Ultra"),
            &json!({}),
            &Value::Null,
            &Value::Null,
            None,
        );
        apply_billing(
            &mut quiet,
            &json!({"customerBalance": 0, "lastPaymentFailed": false}),
            &json!({}),
            now,
        );
        assert!(quiet.provider.info.is_empty());
    }

    #[test]
    fn stripe_team_flag_makes_a_team_seat() {
        let words =
            stripe_seat_words(&json!({"isTeamMember": true, "teamMembershipType": "enterprise"}));
        let bundle = bundle_from_cursor(
            &format!("pro {words}"),
            &plan_named("Pro"),
            &json!({}),
            &Value::Null,
            &Value::Null,
            None,
        );
        assert_eq!(bundle.provider.account_type, "Enterprise");
        assert_eq!(stripe_seat_words(&json!({"isTeamMember": false})), "");
    }
}
