//! One Claude account's hero: which limit the ring shows, and the panel figures.

use super::{ModelUsage, PanelKpis, PlanMode, ProviderBundle};

/// What the Claude bundle drives on the shared hero. Codex and Cursor stay on
/// their own provider limits so a second plan cannot overwrite those percents.
pub(super) struct HeroFields {
    session: Option<u32>,
    session_resets: Option<String>,
    weekly: Option<u32>,
    weekly_resets: String,
    extra: Option<u32>,
    extra_detail: Option<String>,
    api_used: Option<u32>,
    api_detail: Option<String>,
    resets_in: String,
    reset_detail: String,
}

impl HeroFields {
    pub(super) fn new() -> Self {
        Self {
            session: None,
            session_resets: None,
            weekly: None,
            weekly_resets: "n/a".into(),
            extra: None,
            extra_detail: None,
            api_used: None,
            api_detail: None,
            resets_in: "n/a".into(),
            reset_detail: "No provider windows yet".into(),
        }
    }

    pub(super) fn absorb(&mut self, bundle: &ProviderBundle) {
        if bundle.session_used_percent.is_some() {
            self.session = bundle.session_used_percent;
            self.session_resets = bundle.session_resets_in.clone();
        }
        if bundle.weekly_used_percent.is_some() {
            self.weekly = bundle.weekly_used_percent;
        }
        if let Some(r) = &bundle.weekly_resets_in {
            self.weekly_resets = r.clone();
        }
        if bundle.extra_used_percent.is_some() {
            self.extra = bundle.extra_used_percent;
            self.extra_detail = bundle.extra_detail.clone();
        }
        if bundle.api_detail.is_some() {
            self.api_used = bundle.api_used_percent;
            self.api_detail = bundle.api_detail.clone();
        }
        if let Some(r) = &bundle.resets_in {
            self.resets_in = r.clone();
        }
        if let Some(d) = &bundle.reset_detail {
            self.reset_detail = d.clone();
        }
    }

    /// Hero shows the live constraint, never a blended total of separate wallets.
    /// 1. On credits: Extra Credits.
    /// 2. Weekly spent while the session is not: weekly is what blocks the user.
    /// 3. A session window: Current Session.
    /// 4. Else the fuller of weekly vs the hottest per-model weekly cap.
    ///
    /// Returns (label, used percent, resets in, daily alias).
    fn primary(&self, plan_mode: &PlanMode, models: &[ModelUsage]) -> (String, u32, String, u32) {
        let weekly = self.weekly.unwrap_or(0);
        let have_weekly = self.weekly.is_some();
        let hottest_model = models
            .iter()
            .filter(|m| m.source == "claude")
            .max_by_key(|m| m.used_percent);
        let session_full = self.session.is_some_and(|s| s >= 100);
        if let (PlanMode::OnCredits, Some(p)) = (plan_mode, self.extra) {
            ("Extra Credits".into(), p.min(100), "monthly".into(), 0)
        } else if have_weekly && weekly >= 100 && !session_full {
            self.weekly_hero()
        } else if let Some(s) = self.session {
            let resets = self.session_resets.clone();
            (
                "Current Session".into(),
                s,
                resets.unwrap_or_else(|| self.resets_in.clone()),
                s,
            )
        } else if let Some(model) =
            hottest_model.filter(|m| !have_weekly || m.used_percent > weekly)
        {
            let label = format!("{} weekly", model.name);
            (label, model.used_percent, self.weekly_resets.clone(), 0)
        } else {
            self.weekly_hero()
        }
    }

    /// The panel figures for one account.
    pub(super) fn into_kpis(self, plan_mode: &PlanMode, models: &[ModelUsage]) -> PanelKpis {
        let (primary_label, primary_used_percent, primary_resets_in, daily_used_percent) =
            self.primary(plan_mode, models);
        PanelKpis {
            primary_label,
            primary_used_percent,
            primary_resets_in,
            session_used_percent: self.session,
            session_resets_in: self.session_resets,
            weekly_used_percent: self.weekly.unwrap_or(0),
            weekly_resets_in: self.weekly_resets,
            extra_used_percent: self.extra,
            extra_detail: self.extra_detail,
            api_used_percent: self.api_used,
            api_detail: self.api_detail,
            resets_in: self.resets_in,
            reset_detail: self.reset_detail,
            burn_rate_label: "n/a".into(),
            burn_rate_detail: "Burn rate needs history".into(),
            daily_used_percent,
        }
    }

    fn weekly_hero(&self) -> (String, u32, String, u32) {
        let weekly = self.weekly.unwrap_or(0);
        (
            "Weekly · all models".into(),
            weekly,
            self.weekly_resets.clone(),
            0,
        )
    }
}
