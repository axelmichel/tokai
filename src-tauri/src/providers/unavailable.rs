//! The bundle a tool gets when it could not be read: kept visible with its
//! reason instead of dropped.

use super::*;

/// Keeps a failed or missing provider visible with its reason instead of
/// dropping it. `Missing` means not set up; anything else is an error.
pub(super) fn unavailable_bundle(
    id: &str,
    name: &str,
    symbol: &str,
    err: &ProviderError,
) -> ProviderBundle {
    let reason = err.to_string();
    let status = match err {
        ProviderError::Missing(_) => ProviderStatus::NotSetUp,
        _ => ProviderStatus::Error,
    };
    ProviderBundle {
        provider: ProviderUsage {
            id: id.into(),
            name: name.into(),
            symbol: symbol.into(),
            plan: "Unavailable".into(),
            account_type: String::new(),
            has_api: false,
            source: id.into(),
            limits: Vec::new(),
            confidence: Confidence::Unavailable,
            note: reason.clone(),
            hero_label: None,
            info: Vec::new(),
            fetched_at: None,
            status,
            offline: matches!(err, ProviderError::Offline(_)),
            resets: Vec::new(),
        },
        models: Vec::new(),
        account: AccountInfo {
            mode: AccountMode::Unknown,
            tier: IndividualTier::Unknown,
            plan_label: String::new(),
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
        confidence: Confidence::Unavailable,
        note: reason,
        updated_at: None,
    }
}
