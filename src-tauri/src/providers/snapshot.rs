//! Shared usage contract mirrored by `src/lib/types.ts`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Confidence {
    High,
    Medium,
    Low,
    #[default]
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AccountMode {
    Individual,
    Team,
    Enterprise,
    Api,
    Unknown,
}

/// Every Claude shape visible on this machine. More than one is normal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AccountPocket {
    Individual,
    Team,
    Enterprise,
    Api,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum IndividualTier {
    Free,
    Pro,
    Max,
    Ultra,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlanMode {
    OnPlan,
    LimitHit,
    OnCredits,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageLimit {
    pub label: String,
    pub used_percent: u32,
    pub resets_in: String,
    /// Dollar or other caption. Absent when the row is only a percent.
    #[serde(default)]
    pub detail: Option<String>,
    /// When the window resets, unix seconds. With `window_secs` it gives the
    /// pace: how much of the window has passed against how much is used.
    #[serde(default)]
    pub resets_at: Option<i64>,
    /// Length of the window in seconds (5 hours, a week, a billing cycle).
    #[serde(default)]
    pub window_secs: Option<i64>,
}

/// A one-off full limit reset the user can spend (Claude grants, Codex reset credits).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResetGrant {
    pub title: String,
    /// When it was granted (or became usable), unix seconds.
    #[serde(default)]
    pub granted_at: Option<i64>,
    /// When it expires unused, unix seconds.
    pub expires_at: i64,
    /// Resets left on this grant.
    pub count: u32,
}

/// Whether a provider is set up on this machine, as opposed to failing.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProviderStatus {
    #[default]
    Connected,
    /// Not installed or not signed in. Nothing is wrong; there is nothing to read.
    NotSetUp,
    /// Set up, but this read failed (expired sign-in, network, rate limit).
    Error,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderUsage {
    pub id: String,
    pub name: String,
    pub symbol: String,
    pub plan: String,
    /// Personal, Team, Enterprise, or API. Empty for providers that use `AccountInfo`.
    #[serde(default)]
    pub account_type: String,
    /// A second API pocket on the same seat. Not mixed into the plan percent.
    #[serde(default)]
    pub has_api: bool,
    pub source: String,
    pub limits: Vec<UsageLimit>,
    pub confidence: Confidence,
    /// What was collected, or why nothing was. Shown when there are no limits.
    #[serde(default)]
    pub note: String,
    /// Which limit the ring shows: the one closest to blocking the user.
    #[serde(default)]
    pub hero_label: Option<String>,
    /// Counts and balances with no cap (credits, limit resets). They have no
    /// percent, so they are never drawn as a bar.
    #[serde(default)]
    pub info: Vec<InfoRow>,
    /// When these figures were read (unix seconds). Old figures get an age label.
    #[serde(default)]
    pub fetched_at: Option<i64>,
    #[serde(default)]
    pub status: ProviderStatus,
    /// The read failed only because the service could not be reached or did
    /// not answer in time (a computer just woken, no network): the panel says so, offers no problem
    /// report and reads again soon.
    #[serde(default)]
    pub offline: bool,
    /// Limit resets that can be spent, each with its expiry.
    #[serde(default)]
    pub resets: Vec<ResetGrant>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InfoRow {
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelUsage {
    pub id: String,
    pub name: String,
    pub source: String,
    pub used_percent: u32,
    pub tokens_label: String,
    pub remaining_percent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountInfo {
    pub mode: AccountMode,
    pub tier: IndividualTier,
    pub plan_label: String,
    pub plan_mode: PlanMode,
    pub plan_mode_note: String,
    #[serde(default)]
    pub pockets: Vec<AccountPocket>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PanelKpis {
    pub primary_label: String,
    pub primary_used_percent: u32,
    pub primary_resets_in: String,
    pub session_used_percent: Option<u32>,
    pub session_resets_in: Option<String>,
    pub weekly_used_percent: u32,
    pub weekly_resets_in: String,
    pub extra_used_percent: Option<u32>,
    pub extra_detail: Option<String>,
    #[serde(default)]
    pub api_used_percent: Option<u32>,
    #[serde(default)]
    pub api_detail: Option<String>,
    pub resets_in: String,
    pub reset_detail: String,
    pub burn_rate_label: String,
    pub burn_rate_detail: String,
    /// Legacy alias of primary when primary is session; else 0.
    pub daily_used_percent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceSlice {
    pub id: String,
    pub name: String,
    pub percent: u32,
    pub color_var: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrendDay {
    pub label: String,
    pub value: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HeatDay {
    pub label: String,
    pub intensity: f64,
}

/// One Claude account (one Claude Code config folder): what its tab shows.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClaudeAccountView {
    /// The `ProviderUsage.id` of its entry.
    pub provider: String,
    /// "" for the default folder, else its key (the same on history buckets and sessions).
    pub key: String,
    /// The folder's name, or the user's name for it.
    pub label: String,
    /// The config folder, with the home folder shown as `~`.
    pub folder: String,
    pub account: AccountInfo,
    pub kpis: PanelKpis,
    pub models: Vec<ModelUsage>,
}

/// One place a tool's sign-in was looked for, and what it held. Places are
/// named for people ("Cursor IDE", "Claude app"), never by path.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SignInCheck {
    pub place: String,
    pub state: CheckState,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CheckState {
    /// The sign-in this read used.
    Used,
    /// A working sign-in kept as the fallback.
    Ready,
    Expired,
    SignedOut,
    /// There, but it could not be read (a locked keyring, a refused prompt).
    Unreadable,
    /// Not looked at: an earlier place already gave a working sign-in.
    Skipped,
    /// The app is installed, but Tokai reads its figures elsewhere.
    Present,
    NotFound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageSnapshot {
    /// Providers still being collected (a partial snapshot); empty once complete.
    #[serde(default)]
    pub pending: Vec<String>,
    /// Per tool, where its sign-in was looked for on this read.
    #[serde(default)]
    pub checks: std::collections::BTreeMap<String, Vec<SignInCheck>>,
    pub updated_at: String,
    /// The first Claude account's; every account's own is in `claude_accounts`.
    pub account: AccountInfo,
    pub kpis: PanelKpis,
    /// Every Claude account, in panel order.
    #[serde(default)]
    pub claude_accounts: Vec<ClaudeAccountView>,
    pub models: Vec<ModelUsage>,
    pub providers: Vec<ProviderUsage>,
    pub sources: Vec<SourceSlice>,
    pub trend: Vec<TrendDay>,
    pub heatmap: Vec<HeatDay>,
    pub confidence: Confidence,
    pub confidence_note: String,
    pub trend_delta_label: String,
}

pub(crate) fn worse_confidence(a: Confidence, b: Confidence) -> Confidence {
    use Confidence::*;
    let rank = |c: &Confidence| match c {
        High => 0,
        Medium => 1,
        Low => 2,
        Unavailable => 3,
    };
    if rank(&b) > rank(&a) {
        b
    } else {
        a
    }
}
