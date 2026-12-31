//! Map Codex rate limits into provider limits.
//!
//! Two sources share one shape here:
//! - live `GET chatgpt.com/backend-api/wham/usage` (`primary_window`,
//!   `limit_window_seconds`, `reset_at`)
//! - the `rate_limits` snapshot Codex writes into its session logs
//!   (`primary`, `window_minutes`, `resets_at`)
//!
//! The 5-hour and weekly windows are separate limits. Credits are a third
//! wallet with no cap, so they never become a percent.

use serde_json::Value;

use crate::providers::timefmt::{format_resets_in_unix, parse_iso_to_unix};

/// What one ChatGPT credit costs.
const CREDIT_USD: f64 = 0.04;
use crate::providers::{
    AccountInfo, AccountMode, Confidence, IndividualTier, InfoRow, PlanMode, ProviderBundle,
    ProviderUsage, ResetGrant, UsageLimit,
};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct CodexWindow {
    pub used_percent: f64,
    pub window_secs: Option<i64>,
    /// Unix seconds.
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct CodexCredits {
    pub has_credits: bool,
    pub unlimited: bool,
    pub balance: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct CodexUsage {
    pub plan_type: Option<String>,
    pub primary: Option<CodexWindow>,
    pub secondary: Option<CodexWindow>,
    pub code_review: Option<CodexWindow>,
    /// Extra per-feature or per-model limits, already labelled.
    pub additional: Vec<(String, CodexWindow)>,
    pub credits: Option<CodexCredits>,
    pub spend_control_reached: bool,
    /// Full limit resets the user can spend (dashboard "Usage limit resets").
    pub resets_available: Option<u32>,
    /// Soonest expiry among those resets, unix seconds. Filled from the
    /// separate reset-credits list when it agrees with the count.
    pub resets_soonest_expiry: Option<i64>,
    /// A credit cap the workspace sets on this member: (used, limit, resets_at).
    pub credit_limit: Option<(f64, f64, Option<i64>)>,
}

/// Live `wham/usage` body.
pub(super) fn usage_from_live(body: &Value, now: i64) -> CodexUsage {
    let rate = body.get("rate_limit");
    let window = |key: &str| {
        rate.and_then(|r| r.get(key))
            .and_then(|w| live_window(w, now))
    };
    let code_review = body
        .get("code_review_rate_limit")
        .and_then(|r| r.get("primary_window"))
        .and_then(|w| live_window(w, now));
    let mut additional = Vec::new();
    if let Some(items) = body
        .get("additional_rate_limits")
        .and_then(|v| v.as_array())
    {
        for item in items {
            let name = item
                .get("limit_name")
                .or_else(|| item.get("metered_feature"))
                .and_then(|v| v.as_str())
                .map(pretty_name)
                .unwrap_or_else(|| "Additional".into());
            let limits = item.get("rate_limit").unwrap_or(item);
            for key in ["primary_window", "secondary_window"] {
                if let Some(w) = limits.get(key).and_then(|w| live_window(w, now)) {
                    additional.push((name.clone(), w));
                }
            }
        }
    }
    CodexUsage {
        plan_type: str_at(body, "plan_type"),
        primary: window("primary_window"),
        secondary: window("secondary_window"),
        code_review,
        additional,
        credits: body.get("credits").and_then(credits_of),
        spend_control_reached: body
            .pointer("/spend_control/reached")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        resets_available: body
            .pointer("/rate_limit_reset_credits/available_count")
            .and_then(number)
            .map(|n| n.max(0.0) as u32),
        resets_soonest_expiry: None,
        credit_limit: body
            .pointer("/spend_control/individual_limit")
            .and_then(|l| {
                let used = number(l.get("used")?)?;
                let limit = number(l.get("limit")?)?;
                (used >= 0.0 && limit > 0.0).then(|| {
                    (
                        used,
                        limit,
                        l.get("reset_at").and_then(number).map(|n| n as i64),
                    )
                })
            }),
    }
}

/// Soonest expiry in the `wham/rate-limit-reset-credits` list, counting only
/// available credits. None when the list disagrees with `expected` (it may be
/// stale against a reset spent or granted since).
#[cfg(test)]
pub(super) fn soonest_reset_expiry(list: &Value, expected: u32) -> Option<i64> {
    reset_grants(list, expected)?
        .iter()
        .map(|g| g.expires_at)
        .min()
}

/// The available reset credits in the `wham/rate-limit-reset-credits` list,
/// each with its expiry. None when the list disagrees with `expected`.
pub(super) fn reset_grants(list: &Value, expected: u32) -> Option<Vec<ResetGrant>> {
    let count = list.get("available_count").and_then(number)? as u32;
    if count != expected {
        return None;
    }
    let time = |c: &Value, key: &str| {
        c.get(key)
            .and_then(|v| v.as_str())
            .and_then(parse_iso_to_unix)
    };
    Some(
        list.get("credits")?
            .as_array()?
            .iter()
            .filter(|c| {
                c.get("status")
                    .and_then(|s| s.as_str())
                    .is_none_or(|s| s == "available")
            })
            .filter_map(|c| {
                Some(ResetGrant {
                    title: c
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Full reset")
                        .to_string(),
                    granted_at: time(c, "granted_at"),
                    expires_at: time(c, "expires_at")?,
                    count: 1,
                })
            })
            .collect(),
    )
}

/// `payload.rate_limits` from a Codex session log line.
pub(super) fn usage_from_session(rate_limits: &Value) -> CodexUsage {
    CodexUsage {
        plan_type: str_at(rate_limits, "plan_type"),
        primary: rate_limits.get("primary").and_then(session_window),
        secondary: rate_limits.get("secondary").and_then(session_window),
        code_review: None,
        additional: Vec::new(),
        credits: rate_limits.get("credits").and_then(credits_of),
        spend_control_reached: rate_limits
            .get("spend_control_reached")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        resets_available: None,
        resets_soonest_expiry: None,
        credit_limit: None,
    }
}

fn live_window(w: &Value, now: i64) -> Option<CodexWindow> {
    let used_percent = number(w.get("used_percent")?)?;
    let resets_at = w
        .get("reset_at")
        .and_then(number)
        .map(|n| n as i64)
        .or_else(|| {
            w.get("reset_after_seconds")
                .and_then(number)
                .map(|after| now + after as i64)
        });
    Some(CodexWindow {
        used_percent,
        window_secs: w
            .get("limit_window_seconds")
            .and_then(number)
            .map(|n| n as i64),
        resets_at,
    })
}

fn session_window(w: &Value) -> Option<CodexWindow> {
    let used_percent = number(w.get("used_percent")?)?;
    Some(CodexWindow {
        used_percent,
        window_secs: w
            .get("window_minutes")
            .and_then(number)
            .map(|m| (m * 60.0) as i64),
        resets_at: w.get("resets_at").and_then(number).map(|n| n as i64),
    })
}

fn credits_of(c: &Value) -> Option<CodexCredits> {
    if !c.is_object() {
        return None;
    }
    Some(CodexCredits {
        has_credits: c
            .get("has_credits")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        unlimited: c
            .get("unlimited")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        balance: c.get("balance").and_then(number),
    })
}

/// Drop windows whose reset already passed. A snapshot cannot say how much of
/// the new window is used, so it shows nothing rather than last period's figure.
pub(super) fn drop_expired(usage: &mut CodexUsage, now: i64) -> usize {
    let expired = |w: &CodexWindow| w.resets_at.is_some_and(|at| at <= now);
    let mut dropped = 0;
    for slot in [
        &mut usage.primary,
        &mut usage.secondary,
        &mut usage.code_review,
    ] {
        if slot.as_ref().is_some_and(expired) {
            *slot = None;
            dropped += 1;
        }
    }
    let before = usage.additional.len();
    usage.additional.retain(|(_, w)| !expired(w));
    dropped + (before - usage.additional.len())
}

pub(super) struct CodexIdentity {
    pub account_type: String,
    pub option: Option<String>,
}

/// ChatGPT plan type -> account type, then the option inside it.
pub(super) fn resolve_identity(plan_type: Option<&str>) -> CodexIdentity {
    let plan = plan_type.unwrap_or("").trim().to_ascii_lowercase();
    let (account_type, option) = match plan.as_str() {
        "free" => ("Personal", Some("Free")),
        "go" => ("Personal", Some("Go")),
        "plus" => ("Personal", Some("Plus")),
        // ChatGPT sells Pro at three sizes; the name says which.
        "prolite" => ("Personal", Some("Pro 100")),
        "pro" => ("Personal", Some("Pro 200")),
        "promax" => ("Personal", Some("Pro 500")),
        // ChatGPT renamed Team to Business; both are a shared workspace seat.
        "team" | "business" | "sci" => ("Team", None),
        "self_serve_business_prolite" | "sci_plus" => ("Team", Some("Premium")),
        "self_serve_business_usage_based" => ("Team", Some("Usage-based")),
        "enterprise" | "ent26" => ("Enterprise", None),
        p if p.starts_with("enterprise_cbp") => ("Enterprise", Some("Usage-based")),
        "edu" | "education" | "k12" => ("Enterprise", Some("Edu")),
        "edu_plus" => ("Enterprise", Some("Edu Plus")),
        "edu_pro" => ("Enterprise", Some("Edu Pro")),
        "" => ("Personal", None),
        _ => {
            return CodexIdentity {
                account_type: "Personal".into(),
                option: Some(pretty_name(&plan)),
            }
        }
    };
    CodexIdentity {
        account_type: account_type.into(),
        option: option.map(Into::into),
    }
}

pub(super) struct CodexContext<'a> {
    /// Plan type from the sign-in token, used when the usage payload omits it.
    pub plan_hint: Option<&'a str>,
    /// An OpenAI API key sits beside the ChatGPT sign-in.
    pub has_api: bool,
    pub note: String,
    pub confidence: Confidence,
    pub updated_at: Option<String>,
}

/// The plan windows, code review, credit limit and per-model windows, with the
/// labels of the plan windows (the ones that can block the user).
fn codex_limits(usage: &CodexUsage) -> (Vec<UsageLimit>, Vec<String>) {
    let mut limits = Vec::new();
    let mut plan_labels = Vec::new();
    for (fallback, window) in [
        ("Short limit", &usage.primary),
        ("Long limit", &usage.secondary),
    ] {
        if let Some(w) = window {
            let label = window_label(w.window_secs).unwrap_or_else(|| fallback.into());
            plan_labels.push(label.clone());
            limits.push(limit_row(label, w));
        }
    }
    if let Some(w) = &usage.code_review {
        limits.push(limit_row("Code review".into(), w));
    }
    if let Some((used, limit, resets_at)) = usage.credit_limit {
        limits.push(UsageLimit {
            label: "Credit limit".into(),
            used_percent: crate::providers::meter::percent(used / limit * 100.0),
            resets_in: resets_at
                .map(format_resets_in_unix)
                .unwrap_or_else(|| "unknown".into()),
            detail: Some(format!(
                "{} / {} credits",
                trim_number(used),
                trim_number(limit)
            )),
            resets_at,
            window_secs: None,
        });
    }
    for (name, w) in &usage.additional {
        let label = match window_label(w.window_secs) {
            Some(window) => format!("{name} · {}", window.trim_end_matches(" limit")),
            None => name.clone(),
        };
        limits.push(limit_row(label, w));
    }
    (limits, plan_labels)
}

/// The credit balance, when there is one to show.
fn credits_label(usage: &CodexUsage) -> Option<String> {
    usage.credits.as_ref().and_then(|c| {
        if c.unlimited {
            Some("Unlimited".to_string())
        } else if c.has_credits {
            c.balance.filter(|b| *b > 0.0).map(|b| {
                // ChatGPT sells credits at 4¢; the API reports only the count.
                let whole = b.floor();
                format!(
                    "{} credits · ${:.2}",
                    trim_number(whole),
                    whole * CREDIT_USD
                )
            })
        } else {
            None
        }
    })
}

/// Uncapped values: the credit balance and banked limit resets.
fn codex_info(usage: &CodexUsage, credits: Option<&str>) -> Vec<InfoRow> {
    let mut info = Vec::new();
    if let Some(balance) = credits {
        info.push(InfoRow {
            label: "Credits".into(),
            detail: balance.into(),
        });
    }
    if let Some(count) = usage.resets_available.filter(|n| *n > 0) {
        info.push(InfoRow {
            label: "Limit resets".into(),
            detail: match usage.resets_soonest_expiry {
                Some(at) => format!("{count} · expires in {}", format_resets_in_unix(at)),
                None => format!("{count} available"),
            },
        });
    }
    info
}

pub(super) fn bundle_from_codex(usage: &CodexUsage, ctx: CodexContext<'_>) -> ProviderBundle {
    let identity = resolve_identity(usage.plan_type.as_deref().or(ctx.plan_hint));
    let plan = identity
        .option
        .clone()
        .unwrap_or_else(|| identity.account_type.clone());

    let (limits, plan_labels) = codex_limits(usage);

    let hero_label = limits
        .iter()
        .filter(|l| plan_labels.contains(&l.label))
        .fold(None::<&UsageLimit>, |best, l| match best {
            // Ties keep the shorter window, which resets first.
            Some(best) if best.used_percent >= l.used_percent => Some(best),
            _ => Some(l),
        })
        .or_else(|| limits.first())
        .map(|l| l.label.clone());

    let credits = credits_label(usage);
    let info = codex_info(usage, credits.as_deref());

    let seat = match &identity.option {
        Some(option) => format!("{} {option}", identity.account_type),
        None => identity.account_type.clone(),
    };
    let blocked = limits
        .iter()
        .filter(|l| plan_labels.contains(&l.label))
        .any(|l| l.used_percent >= 100);
    let mut note = if limits.is_empty() {
        format!("Codex {seat} is signed in, but no rate limits were reported yet. They appear after the next Codex turn.")
    } else {
        ctx.note.clone()
    };
    if blocked && credits.is_none() {
        note.push_str(". Limit reached until the window resets.");
    } else if blocked {
        note.push_str(". Limit reached; Codex is drawing on credits.");
    }
    if usage.spend_control_reached {
        note.push_str(" Spend control limit reached.");
    }
    let confidence = if limits.is_empty() {
        Confidence::Unavailable
    } else {
        ctx.confidence
    };

    ProviderBundle {
        provider: ProviderUsage {
            id: "codex".into(),
            name: "Codex".into(),
            symbol: "Cx".into(),
            plan: plan.clone(),
            account_type: identity.account_type,
            has_api: ctx.has_api,
            source: "codex".into(),
            limits,
            confidence: confidence.clone(),
            note: note.clone(),
            hero_label,
            info,
            fetched_at: None,
            status: crate::providers::ProviderStatus::Connected,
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
        updated_at: ctx.updated_at,
    }
}

/// Codex signed in with an OpenAI API key only: no ChatGPT plan windows.
pub(super) fn api_only_bundle() -> ProviderBundle {
    let note =
        "Codex uses an OpenAI API key. Plan limits do not apply; API spend is billed separately.";
    let mut bundle = bundle_from_codex(
        &CodexUsage::default(),
        CodexContext {
            plan_hint: None,
            has_api: false,
            note: note.into(),
            confidence: Confidence::Medium,
            updated_at: None,
        },
    );
    bundle.provider.account_type = "API".into();
    bundle.provider.plan = "API".into();
    bundle.provider.note = note.into();
    bundle.provider.confidence = Confidence::Medium;
    bundle.note = note.into();
    bundle.confidence = Confidence::Medium;
    bundle
}

fn limit_row(label: String, w: &CodexWindow) -> UsageLimit {
    UsageLimit {
        label,
        used_percent: crate::providers::meter::percent(w.used_percent),
        resets_in: w
            .resets_at
            .map(format_resets_in_unix)
            .unwrap_or_else(|| "unknown".into()),
        detail: None,
        resets_at: w.resets_at,
        window_secs: w.window_secs,
    }
}

/// 18000 -> "5-hour limit", 604800 -> "Weekly limit".
fn window_label(secs: Option<i64>) -> Option<String> {
    let secs = secs.filter(|s| *s > 0)?;
    let hours = (secs as f64 / 3600.0).round() as i64;
    Some(match hours {
        h if h < 24 => format!("{}-hour limit", h.max(1)),
        24 => "Daily limit".into(),
        168 => "Weekly limit".into(),
        672..=744 => "Monthly limit".into(),
        h => format!("{}-day limit", (h as f64 / 24.0).round() as i64),
    })
}

/// `gpt_5_codex_spark` -> `GPT 5 Codex Spark`.
fn pretty_name(raw: &str) -> String {
    raw.split(|c: char| c == '_' || c == '-' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .map(|w| {
            if w.eq_ignore_ascii_case("gpt") {
                "GPT".to_string()
            } else {
                let mut chars = w.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().chain(chars).collect(),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn trim_number(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{n:.0}")
    } else {
        format!("{n:.2}")
    }
}

fn str_at(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(Into::into)
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|n: &f64| n.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_796_666_262;

    fn ctx(confidence: Confidence) -> CodexContext<'static> {
        CodexContext {
            plan_hint: None,
            has_api: false,
            note: "Codex usage via ChatGPT".into(),
            confidence,
            updated_at: None,
        }
    }

    fn live_plus() -> Value {
        json!({
            "plan_type": "plus",
            "rate_limit": {
                "allowed": true,
                "limit_reached": false,
                "primary_window": {"used_percent": 0, "limit_window_seconds": 18000, "reset_after_seconds": 18000, "reset_at": NOW + 18000},
                "secondary_window": {"used_percent": 80, "limit_window_seconds": 604800, "reset_after_seconds": 279098, "reset_at": NOW + 279098}
            },
            "code_review_rate_limit": null,
            "additional_rate_limits": null,
            "credits": {"has_credits": false, "unlimited": false, "balance": "0"},
            "spend_control": {"reached": false, "individual_limit": null},
            "rate_limit_reset_credits": {"available_count": 2, "applicable_available_count": 0}
        })
    }

    #[test]
    fn live_plus_keeps_five_hour_and_weekly_apart() {
        let usage = usage_from_live(&live_plus(), NOW);
        let bundle = bundle_from_codex(&usage, ctx(Confidence::High));
        assert_eq!(bundle.provider.account_type, "Personal");
        assert_eq!(bundle.provider.plan, "Plus");
        let labels: Vec<_> = bundle
            .provider
            .limits
            .iter()
            .map(|l| (l.label.as_str(), l.used_percent))
            .collect();
        assert_eq!(labels, vec![("5-hour limit", 0), ("Weekly limit", 80)]);
        assert_eq!(bundle.provider.hero_label.as_deref(), Some("Weekly limit"));
        assert_eq!(
            bundle.provider.limits[1].resets_in,
            format_resets_in_unix(NOW + 279098)
        );
        assert_eq!(
            bundle.provider.info,
            vec![InfoRow {
                label: "Limit resets".into(),
                detail: "2 available".into()
            }]
        );
        assert_eq!(bundle.confidence, Confidence::High);
    }

    #[test]
    fn session_snapshot_reads_window_minutes() {
        let rl = json!({
            "limit_id": "codex",
            "primary": {"used_percent": 65.0, "window_minutes": 300, "resets_at": NOW + 600},
            "secondary": {"used_percent": 20.0, "window_minutes": 10080, "resets_at": NOW + 86_400},
            "credits": {"has_credits": false, "unlimited": false, "balance": "0"},
            "plan_type": "pro"
        });
        let bundle = bundle_from_codex(&usage_from_session(&rl), ctx(Confidence::Medium));
        assert_eq!(bundle.provider.plan, "Pro 200");
        assert_eq!(bundle.provider.hero_label.as_deref(), Some("5-hour limit"));
        assert_eq!(bundle.provider.limits[0].used_percent, 65);
        assert_eq!(bundle.confidence, Confidence::Medium);
    }

    #[test]
    fn expired_snapshot_windows_are_hidden() {
        let rl = json!({
            "primary": {"used_percent": 100.0, "window_minutes": 300, "resets_at": NOW - 10},
            "secondary": {"used_percent": 40.0, "window_minutes": 10080, "resets_at": NOW + 10}
        });
        let mut usage = usage_from_session(&rl);
        assert_eq!(drop_expired(&mut usage, NOW), 1);
        assert!(usage.primary.is_none());
        assert!(usage.secondary.is_some());
    }

    #[test]
    fn every_plan_type_has_an_account_type() {
        for (plan, ty, option) in [
            ("free", "Personal", Some("Free")),
            ("go", "Personal", Some("Go")),
            ("plus", "Personal", Some("Plus")),
            ("prolite", "Personal", Some("Pro 100")),
            ("pro", "Personal", Some("Pro 200")),
            ("promax", "Personal", Some("Pro 500")),
            ("self_serve_business_prolite", "Team", Some("Premium")),
            (
                "enterprise_cbp_usage_based",
                "Enterprise",
                Some("Usage-based"),
            ),
            ("team", "Team", None),
            ("business", "Team", None),
            ("enterprise", "Enterprise", None),
            ("edu", "Enterprise", Some("Edu")),
        ] {
            let id = resolve_identity(Some(plan));
            assert_eq!(id.account_type, ty, "{plan}");
            assert_eq!(id.option.as_deref(), option, "{plan}");
        }
        let unknown = resolve_identity(Some("pro_lite"));
        assert_eq!(unknown.option.as_deref(), Some("Pro Lite"));
    }

    #[test]
    fn workspace_credit_limit_is_a_bar() {
        let mut body = live_plus();
        body["spend_control"]["individual_limit"] =
            json!({"used": "300", "limit": "1000", "reset_at": NOW + 3600});
        let bundle = bundle_from_codex(&usage_from_live(&body, NOW), ctx(Confidence::High));
        let row = bundle
            .provider
            .limits
            .iter()
            .find(|l| l.label == "Credit limit")
            .expect("credit limit");
        assert_eq!(row.used_percent, 30);
        assert_eq!(row.detail.as_deref(), Some("300 / 1000 credits"));
    }

    #[test]
    fn reset_expiry_comes_from_a_list_that_agrees_with_the_count() {
        let list = json!({
            "available_count": 2,
            "credits": [
                {"status": "available", "expires_at": "2026-12-26T06:01:03.054713Z"},
                {"status": "available", "expires_at": "2026-12-12T21:30:41.534105Z"},
                {"status": "redeemed", "expires_at": "2026-12-08T00:00:00Z"}
            ]
        });
        assert_eq!(
            soonest_reset_expiry(&list, 2),
            parse_iso_to_unix("2026-12-12T21:30:41Z")
        );
        assert_eq!(
            soonest_reset_expiry(&list, 3),
            None,
            "stale list is ignored"
        );

        let mut usage = usage_from_live(&live_plus(), NOW);
        usage.resets_soonest_expiry = Some(NOW + 5 * 86_400 + 3600);
        let bundle = bundle_from_codex(&usage, ctx(Confidence::High));
        let row = bundle
            .provider
            .info
            .iter()
            .find(|r| r.label == "Limit resets")
            .unwrap();
        // The caption counts from the real clock, so build the expectation the same way.
        assert_eq!(
            row.detail,
            format!(
                "2 · expires in {}",
                format_resets_in_unix(NOW + 5 * 86_400 + 3600)
            )
        );
    }

    #[test]
    fn team_and_enterprise_show_the_type_as_the_plan() {
        let mut body = live_plus();
        body["plan_type"] = json!("business");
        let bundle = bundle_from_codex(&usage_from_live(&body, NOW), ctx(Confidence::High));
        assert_eq!(bundle.provider.account_type, "Team");
        assert_eq!(bundle.provider.plan, "Team");
    }

    #[test]
    fn plan_hint_fills_in_when_the_payload_has_no_plan() {
        let mut body = live_plus();
        body.as_object_mut().unwrap().remove("plan_type");
        let usage = usage_from_live(&body, NOW);
        let bundle = bundle_from_codex(
            &usage,
            CodexContext {
                plan_hint: Some("enterprise"),
                ..ctx(Confidence::High)
            },
        );
        assert_eq!(bundle.provider.account_type, "Enterprise");
    }

    #[test]
    fn credits_are_a_balance_never_a_percent() {
        let mut body = live_plus();
        body["credits"] = json!({"has_credits": true, "unlimited": false, "balance": "125.5"});
        let bundle = bundle_from_codex(&usage_from_live(&body, NOW), ctx(Confidence::High));
        assert_eq!(
            bundle.provider.info[0],
            InfoRow {
                label: "Credits".into(),
                detail: "125 credits · $5.00".into()
            }
        );
        assert!(bundle
            .provider
            .limits
            .iter()
            .all(|l| !l.label.contains("redit")));

        body["credits"] = json!({"has_credits": true, "unlimited": true, "balance": null});
        let bundle = bundle_from_codex(&usage_from_live(&body, NOW), ctx(Confidence::High));
        assert_eq!(bundle.provider.info[0].detail, "Unlimited");
        body["rate_limit_reset_credits"] = json!({"available_count": 0});
        let bundle = bundle_from_codex(&usage_from_live(&body, NOW), ctx(Confidence::High));
        assert!(
            bundle
                .provider
                .info
                .iter()
                .all(|row| row.label != "Limit resets"),
            "zero resets are not shown"
        );
    }

    #[test]
    fn a_spent_window_takes_the_ring_and_says_so() {
        let mut body = live_plus();
        body["rate_limit"]["primary_window"]["used_percent"] = json!(100);
        let bundle = bundle_from_codex(&usage_from_live(&body, NOW), ctx(Confidence::High));
        assert_eq!(bundle.provider.hero_label.as_deref(), Some("5-hour limit"));
        assert!(bundle
            .note
            .contains("Limit reached until the window resets"));
    }

    #[test]
    fn code_review_and_additional_limits_are_their_own_rows() {
        let mut body = live_plus();
        body["code_review_rate_limit"] = json!({"primary_window": {"used_percent": 12, "limit_window_seconds": 604800, "reset_at": NOW + 100}});
        body["additional_rate_limits"] = json!([{
            "limit_name": "gpt_5_codex_spark",
            "rate_limit": {"primary_window": {"used_percent": 30, "limit_window_seconds": 18000, "reset_at": NOW + 100}}
        }]);
        let bundle = bundle_from_codex(&usage_from_live(&body, NOW), ctx(Confidence::High));
        let labels: Vec<_> = bundle
            .provider
            .limits
            .iter()
            .map(|l| l.label.as_str())
            .collect();
        assert_eq!(
            labels,
            vec![
                "5-hour limit",
                "Weekly limit",
                "Code review",
                "GPT 5 Codex Spark · 5-hour"
            ]
        );
        assert_eq!(bundle.provider.hero_label.as_deref(), Some("Weekly limit"));
    }

    #[test]
    fn no_windows_yet_is_explained_not_zeroed() {
        let bundle = bundle_from_codex(
            &CodexUsage {
                plan_type: Some("free".into()),
                ..Default::default()
            },
            ctx(Confidence::High),
        );
        assert!(bundle.provider.limits.is_empty());
        assert!(bundle.provider.hero_label.is_none());
        assert_eq!(bundle.confidence, Confidence::Unavailable);
        assert!(bundle.note.contains("Personal Free is signed in"));
    }

    #[test]
    fn api_key_login_is_an_api_account() {
        let bundle = api_only_bundle();
        assert_eq!(bundle.provider.account_type, "API");
        assert_eq!(bundle.provider.plan, "API");
        assert!(!bundle.provider.has_api);
        assert!(bundle.provider.limits.is_empty());
    }
}
