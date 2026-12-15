//! Which Claude pockets are signed in on this machine.
//!
//! A person can have a personal plan (Free/Pro/Max/Ultra), a Team or Enterprise
//! org, and a Console API key at the same time. The plan pill is the
//! subscription name. The pocket pills are every shape we can see.

use std::fs;

use serde_json::Value;

use super::homes::ClaudeHome;
use crate::providers::{AccountMode, AccountPocket, IndividualTier};

#[derive(Debug, Clone, Default)]
pub(super) struct AccountSignals {
    pub organization_type: Option<String>,
    pub plan_display_name: Option<String>,
    /// Team / Enterprise seat level (for example `premium`). Empty on Individual.
    pub seat_tier: Option<String>,
    pub has_api: bool,
}

#[derive(Debug, Clone)]
pub(super) struct ResolvedAccount {
    pub mode: AccountMode,
    pub tier: IndividualTier,
    pub plan_label: String,
    pub pockets: Vec<AccountPocket>,
    /// Ultra has no 5-hour window. Other plans keep it.
    pub no_session_plan: bool,
}

/// What the folder's `.claude.json` says about its account. The Anthropic
/// CLI's Console profiles are machine-wide, so they count for the default folder only.
pub(super) fn load_account_signals(folder: &ClaudeHome) -> AccountSignals {
    let mut signals = AccountSignals::default();
    let raw = folder
        .claude_json()
        .and_then(|path| fs::read_to_string(path).ok());
    if let Some(raw) = raw {
        if let Ok(root) = serde_json::from_str::<Value>(&raw) {
            signals.organization_type = json_str(&root, "/oauthAccount/organizationType");
            signals.plan_display_name = json_str(&root, "/oauthAccount/planDisplayName");
            signals.seat_tier = json_str(&root, "/oauthAccount/seatTier");
            // Claude Code's Console login stores the key it minted here.
            if json_str(&root, "/primaryApiKey").is_some() {
                signals.has_api = true;
            }
            let approved = root
                .pointer("/customApiKeyResponses/approved")
                .and_then(|v| v.as_array())
                .map(|items| !items.is_empty())
                .unwrap_or(false);
            if approved {
                signals.has_api = true;
            }
        }
    }

    let Some(home) = crate::providers::paths::home()
        .ok()
        .filter(|_| folder.is_default())
    else {
        return signals;
    };
    // The Anthropic CLI keeps profiles under ~/.config on every OS; also look in
    // the platform config folder (Library/Application Support, AppData).
    let mut config_dirs = vec![home.join(".config").join("anthropic").join("configs")];
    if let Some(dir) = crate::providers::paths::config() {
        config_dirs.push(dir.join("anthropic").join("configs"));
    }
    if config_dirs
        .iter()
        .filter_map(|dir| dir.read_dir().ok())
        .flatten()
        .filter_map(|entry| entry.ok())
        .any(|entry| {
            entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
    {
        signals.has_api = true;
    }

    signals
}

pub(super) fn resolve_account(
    subscription: &str,
    rate_tier: Option<&str>,
    signals: &AccountSignals,
) -> ResolvedAccount {
    let blob = format!(
        "{} {} {} {}",
        subscription.to_ascii_lowercase(),
        rate_tier.unwrap_or("").to_ascii_lowercase(),
        signals
            .organization_type
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase(),
        signals
            .plan_display_name
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase(),
    );

    let org_pocket = if blob.contains("enterprise") {
        AccountPocket::Enterprise
    } else if blob.contains("team") {
        AccountPocket::Team
    } else {
        AccountPocket::Individual
    };

    // Team and Enterprise win over Individual words: a premium seat can carry
    // a 20x rate tier, and that does not make it an Individual Ultra plan.
    let seat_label = signals.seat_tier.as_deref().and_then(title_case);
    let plan_label: String = match org_pocket {
        AccountPocket::Enterprise => seat_label.unwrap_or_else(|| "Enterprise".into()),
        AccountPocket::Team => seat_label.unwrap_or_else(|| "Team".into()),
        _ => if blob.contains("ultra") || blob.contains("20x") {
            "Ultra"
        } else if blob.contains("max") {
            "Max"
        } else if blob.contains("pro") {
            "Pro"
        } else if blob.contains("free")
            || blob.contains("default_claude_ai")
            || blob.contains("default_claude")
        {
            "Free"
        } else if signals.has_api && subscription.is_empty() && rate_tier.is_none() {
            "API"
        } else {
            "Individual"
        }
        .into(),
    };

    let tier = match plan_label.as_str() {
        "Free" => IndividualTier::Free,
        "Pro" => IndividualTier::Pro,
        "Max" => IndividualTier::Max,
        "Ultra" => IndividualTier::Ultra,
        _ => IndividualTier::Unknown,
    };

    let mut pockets = Vec::new();
    let has_org = !subscription.is_empty()
        || rate_tier.is_some()
        || signals.organization_type.is_some()
        || signals.plan_display_name.is_some();
    if has_org {
        pockets.push(org_pocket);
    }
    if signals.has_api {
        pockets.push(AccountPocket::Api);
    }
    if pockets.is_empty() {
        pockets.push(AccountPocket::Individual);
    }

    let mode = pockets
        .iter()
        .find(|pocket| !matches!(pocket, AccountPocket::Api))
        .cloned()
        .map(|pocket| match pocket {
            AccountPocket::Individual => AccountMode::Individual,
            AccountPocket::Team => AccountMode::Team,
            AccountPocket::Enterprise => AccountMode::Enterprise,
            AccountPocket::Api => AccountMode::Api,
        })
        .unwrap_or(AccountMode::Api);

    ResolvedAccount {
        mode,
        tier,
        no_session_plan: plan_label == "Ultra",
        plan_label,
        pockets,
    }
}

/// `premium` -> `Premium`, `standard_seat` -> `Standard Seat`.
fn title_case(raw: &str) -> Option<String> {
    let words: Vec<String> = raw
        .split(|c: char| c == '_' || c == '-' || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first
                    .to_uppercase()
                    .chain(chars.flat_map(|c| c.to_lowercase()))
                    .collect(),
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        None
    } else {
        Some(words.join(" "))
    }
}

fn json_str(root: &Value, pointer: &str) -> Option<String> {
    root.pointer(pointer)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ultra_plus_api_is_two_pockets() {
        let signals = AccountSignals {
            organization_type: Some("claude_max".into()),
            plan_display_name: Some("Ultra".into()),
            has_api: true,
            ..Default::default()
        };
        let account = resolve_account("max", Some("default_claude_max_20x"), &signals);
        assert_eq!(account.plan_label, "Ultra");
        assert_eq!(account.mode, AccountMode::Individual);
        assert!(account.no_session_plan);
        assert_eq!(
            account.pockets,
            vec![AccountPocket::Individual, AccountPocket::Api]
        );
    }

    #[test]
    fn max_5x_keeps_a_session_plan() {
        let account = resolve_account(
            "max",
            Some("default_claude_max_5x"),
            &AccountSignals::default(),
        );
        assert_eq!(account.plan_label, "Max");
        assert!(!account.no_session_plan);
        assert_eq!(account.pockets, vec![AccountPocket::Individual]);
    }

    #[test]
    fn team_and_enterprise_are_their_own_pockets() {
        let team = resolve_account(
            "team",
            Some("default_claude_team"),
            &AccountSignals::default(),
        );
        assert_eq!(team.plan_label, "Team");
        assert_eq!(team.mode, AccountMode::Team);
        let enterprise = resolve_account(
            "",
            None,
            &AccountSignals {
                organization_type: Some("claude_enterprise".into()),
                ..Default::default()
            },
        );
        assert_eq!(enterprise.plan_label, "Enterprise");
        assert_eq!(enterprise.pockets, vec![AccountPocket::Enterprise]);
    }

    #[test]
    fn free_and_pro_are_individual_options() {
        let free = resolve_account("", Some("default_claude_ai"), &AccountSignals::default());
        assert_eq!(free.plan_label, "Free");
        assert_eq!(free.tier, IndividualTier::Free);
        assert_eq!(free.mode, AccountMode::Individual);
        let pro = resolve_account("pro", Some("default_claude_ai"), &AccountSignals::default());
        assert_eq!(pro.plan_label, "Pro");
        assert_eq!(pro.tier, IndividualTier::Pro);
        assert!(!pro.no_session_plan);
    }

    #[test]
    fn team_seat_with_a_20x_tier_is_not_individual_ultra() {
        let team = resolve_account(
            "team",
            Some("default_claude_max_20x"),
            &AccountSignals {
                organization_type: Some("claude_team".into()),
                seat_tier: Some("premium".into()),
                ..Default::default()
            },
        );
        assert_eq!(team.mode, AccountMode::Team);
        assert_eq!(team.plan_label, "Premium");
        assert_eq!(team.tier, IndividualTier::Unknown);
        assert!(!team.no_session_plan);
        assert_eq!(team.pockets, vec![AccountPocket::Team]);
    }

    #[test]
    fn console_only_login_is_an_api_account() {
        let api = resolve_account(
            "",
            None,
            &AccountSignals {
                has_api: true,
                ..Default::default()
            },
        );
        assert_eq!(api.mode, AccountMode::Api);
        assert_eq!(api.plan_label, "API");
        assert_eq!(api.pockets, vec![AccountPocket::Api]);
    }

    #[test]
    fn enterprise_with_api_keeps_both_pockets() {
        let account = resolve_account(
            "enterprise",
            None,
            &AccountSignals {
                organization_type: Some("claude_enterprise".into()),
                has_api: true,
                ..Default::default()
            },
        );
        assert_eq!(account.mode, AccountMode::Enterprise);
        assert_eq!(account.plan_label, "Enterprise");
        assert_eq!(
            account.pockets,
            vec![AccountPocket::Enterprise, AccountPocket::Api]
        );
    }
}
