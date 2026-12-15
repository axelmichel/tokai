//! Merging what each provider answered into one snapshot. Every Claude
//! account keeps its own account, hero and models (`claude_accounts`); the
//! top-level `account` and `kpis` are the first account's.

use std::collections::HashMap;

use super::claude::homes::ClaudeHome;
use super::hero::HeroFields;
use super::registry::ProviderDef;
use super::*;

/// One snapshot from the providers that have answered; the others are `pending`.
pub(super) fn merge_results(defs: &[ProviderDef], results: &[Option<Collected>]) -> UsageSnapshot {
    let mut bundles = Vec::new();
    let mut notes = Vec::new();
    let mut pending = Vec::new();
    let mut worst = Confidence::High;
    let mut updated_at: Option<String> = None;
    let mut claude_errors: HashMap<String, String> = HashMap::new();

    for (def, result) in defs.iter().zip(results) {
        match result {
            None => pending.push(def.id.clone()),
            Some(Ok(bundle)) => {
                worst = worse_confidence(worst, bundle.confidence.clone());
                // Claude's time wins; otherwise the first provider that has one.
                if updated_at.is_none() && bundle.updated_at.is_some() {
                    updated_at = bundle.updated_at.clone();
                }
                notes.push(bundle.note.clone());
                bundles.push(bundle.clone());
            }
            Some(Err(err)) => {
                let who = match def.claude_home().filter(|h| !h.is_default()) {
                    Some(home) => format!("{} ({})", def.source, home.label),
                    None => def.source.to_string(),
                };
                notes.push(format!("{who} unavailable ({err})"));
                if def.source == "claude" {
                    claude_errors.insert(def.id.clone(), err.to_string());
                }
                worst = worse_for(worst, err);
                bundles.push(unavailable_bundle(def, err));
            }
        }
    }

    let homes: Vec<ClaudeHome> = defs
        .iter()
        .filter_map(|d| d.claude_home().cloned())
        .collect();
    let mut snapshot = merge_accounts(bundles, &notes, worst, updated_at, &homes);
    snapshot.pending = pending;
    for (index, view) in snapshot.claude_accounts.iter_mut().enumerate() {
        let Some(err) = claude_errors.get(&view.provider) else {
            continue;
        };
        view.account.plan_mode_note = format!("Claude usage is not available. {err}");
        if index == 0 {
            snapshot.account.plan_mode_note = view.account.plan_mode_note.clone();
        }
    }
    snapshot
}

/// A provider that is not set up says nothing about data quality; only a real
/// failure lowers the snapshot's confidence.
pub(super) fn worse_for(worst: Confidence, err: &ProviderError) -> Confidence {
    match err {
        ProviderError::Missing(_) => worst,
        _ => worse_confidence(worst, Confidence::Unavailable),
    }
}

/// Keeps a failed or missing provider visible with its reason instead of
/// dropping it. `Missing` means not set up; anything else is an error.
pub(super) fn unavailable_bundle(def: &ProviderDef, err: &ProviderError) -> ProviderBundle {
    let reason = err.to_string();
    let status = match err {
        ProviderError::Missing(_) => ProviderStatus::NotSetUp,
        _ => ProviderStatus::Error,
    };
    ProviderBundle {
        provider: ProviderUsage {
            id: def.id.clone(),
            name: def.name.into(),
            symbol: def.symbol.into(),
            plan: "Unavailable".into(),
            account_type: String::new(),
            has_api: false,
            source: def.source.into(),
            limits: Vec::new(),
            confidence: Confidence::Unavailable,
            note: reason.clone(),
            hero_label: None,
            info: Vec::new(),
            fetched_at: None,
            status,
            resets: Vec::new(),
        },
        models: Vec::new(),
        account: unknown_account("", ""),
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

/// Each source's share of the summed model percents.
fn source_shares(models: &[ModelUsage], sources: &mut [SourceSlice]) {
    let model_total: u32 = models.iter().map(|m| m.used_percent).sum::<u32>().max(1);
    for source in sources {
        let share: u32 = models
            .iter()
            .filter(|m| m.source == source.id)
            .map(|m| m.used_percent)
            .sum();
        source.percent = ((share as u64 * 100) / model_total as u64) as u32;
    }
}

/// [`merge_accounts`] with no folder names: every Claude account is the default's.
#[cfg(test)]
pub(crate) fn merge_bundles(
    bundles: Vec<ProviderBundle>,
    notes: &[String],
    confidence: Confidence,
    updated_at: Option<String>,
) -> UsageSnapshot {
    merge_accounts(bundles, notes, confidence, updated_at, &[])
}

fn unknown_account(plan_label: &str, note: &str) -> AccountInfo {
    AccountInfo {
        mode: AccountMode::Unknown,
        tier: IndividualTier::Unknown,
        plan_label: plan_label.into(),
        plan_mode: PlanMode::Unknown,
        plan_mode_note: note.into(),
        pockets: Vec::new(),
    }
}

/// One Claude account's tab: its own account, hero and models.
fn claude_view(bundle: &ProviderBundle, homes: &[ClaudeHome]) -> ClaudeAccountView {
    let key = bundle
        .provider
        .id
        .strip_prefix("claude-code@")
        .unwrap_or("");
    let home = homes.iter().find(|h| h.account == key);
    let mut hero = HeroFields::new();
    hero.absorb(bundle);
    ClaudeAccountView {
        provider: bundle.provider.id.clone(),
        key: key.into(),
        label: match home {
            Some(home) => home.label.clone(),
            None if key.is_empty() => "default".into(),
            None => key.into(),
        },
        folder: home.map(|h| paths::shown(&h.dir)).unwrap_or_default(),
        account: bundle.account.clone(),
        kpis: hero.into_kpis(&bundle.account.plan_mode, &bundle.models),
        models: bundle.models.clone(),
    }
}

fn merge_accounts(
    bundles: Vec<ProviderBundle>,
    notes: &[String],
    confidence: Confidence,
    updated_at: Option<String>,
    homes: &[ClaudeHome],
) -> UsageSnapshot {
    let mut providers = Vec::new();
    let mut models = Vec::new();
    let mut sources: Vec<SourceSlice> = Vec::new();
    let mut claude_accounts = Vec::new();

    for mut bundle in bundles {
        if bundle.provider.note.is_empty() {
            bundle.provider.note = bundle.note.clone();
        }
        // updated_at is "<unix secs>Z" from every adapter.
        bundle.provider.fetched_at = bundle
            .updated_at
            .as_deref()
            .and_then(|at| at.trim_end_matches('Z').parse::<i64>().ok());
        if bundle.provider.source == "claude" {
            claude_accounts.push(claude_view(&bundle, homes));
        }
        // Two Claude accounts are one tool in the share.
        if !sources.iter().any(|s| s.id == bundle.provider.source) {
            sources.push(SourceSlice {
                id: bundle.provider.source.clone(),
                name: bundle.provider.name.clone(),
                percent: 0,
                color_var: "--tokai-warn".into(),
            });
        }
        providers.push(bundle.provider);
        models.extend(bundle.models);
    }
    source_shares(&models, &mut sources);
    // With two accounts, alerts, the tray and agents need to tell them apart.
    if claude_accounts.len() > 1 {
        for view in &claude_accounts {
            let entry = providers.iter_mut().find(|p| p.id == view.provider);
            if let Some(entry) = entry {
                entry.name = format!("{} · {}", entry.name, view.label);
            }
        }
    }

    // The first Claude account owns the shared hero.
    let (account, kpis) = match claude_accounts.first() {
        Some(view) => (view.account.clone(), view.kpis.clone()),
        None => (
            unknown_account("Unknown", "No account data yet"),
            HeroFields::new().into_kpis(&PlanMode::Unknown, &[]),
        ),
    };

    UsageSnapshot {
        pending: Vec::new(),
        updated_at: updated_at.unwrap_or_else(chrono_now_iso),
        account,
        kpis,
        claude_accounts,
        models,
        providers,
        sources,
        trend: Vec::new(),
        heatmap: Vec::new(),
        confidence,
        confidence_note: if notes.is_empty() {
            "No providers collected".into()
        } else {
            notes.join(" · ")
        },
        trend_delta_label: "n/a".into(),
    }
}

fn chrono_now_iso() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

#[cfg(test)]
mod status_tests {
    use super::*;

    fn quiet() -> Collected {
        Err(ProviderError::Missing("not here".into()))
    }

    /// The five entries of a machine with one Claude account.
    pub(super) fn defs(reads: [fn() -> Collected; 5]) -> Vec<ProviderDef> {
        let names = [
            ("claude", "Claude Code", "*"),
            ("codex", "Codex", "Cx"),
            ("cursor", "Cursor", "Cu"),
            ("opencode", "OpenCode", "Oc"),
            ("agy", "Antigravity", "Ag"),
        ];
        let mut defs: Vec<ProviderDef> = names
            .iter()
            .zip(reads)
            .map(|((source, name, symbol), read)| ProviderDef::plain(source, name, symbol, read))
            .collect();
        defs[0].id = "claude-code".into();
        defs
    }

    pub(super) fn def(id: &str) -> ProviderDef {
        defs([quiet; 5])
            .into_iter()
            .find(|d| d.id == id)
            .expect("a known provider")
    }

    #[test]
    fn missing_means_not_set_up_and_never_lowers_confidence() {
        let missing = ProviderError::Missing("Install Cursor and sign in.".into());
        let bundle = unavailable_bundle(&def("cursor"), &missing);
        assert_eq!(bundle.provider.status, ProviderStatus::NotSetUp);
        assert_eq!(bundle.provider.note, "Install Cursor and sign in.");
        assert_eq!(worse_for(Confidence::High, &missing), Confidence::High);

        let expired = ProviderError::Auth("Codex sign-in expired.".into());
        let bundle = unavailable_bundle(&def("codex"), &expired);
        assert_eq!(bundle.provider.status, ProviderStatus::Error);
        assert_eq!(
            worse_for(Confidence::High, &expired),
            Confidence::Unavailable
        );
    }

    #[test]
    fn a_failed_claude_keeps_its_place_and_reason() {
        let err = ProviderError::Missing("Install Claude Code, then run claude /login.".into());
        let snap = merge_bundles(
            vec![unavailable_bundle(&def("claude-code"), &err)],
            &[],
            Confidence::High,
            None,
        );
        let claude = snap
            .providers
            .iter()
            .find(|p| p.source == "claude")
            .expect("claude stub");
        assert_eq!(claude.status, ProviderStatus::NotSetUp);
        assert!(claude.limits.is_empty());
    }
}

#[cfg(test)]
mod partial_tests {
    use super::super::collect::collect_all;
    use super::status_tests::defs;
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    fn quick() -> Collected {
        Err(ProviderError::Missing("not here".into()))
    }

    #[test]
    fn a_partial_snapshot_lists_the_providers_still_working() {
        let missing = ProviderError::Missing("Install Codex, then run codex login.".into());
        let results = vec![None, Some(Err(missing)), None, None, None];
        let snap = merge_results(&defs([quick; 5]), &results);
        assert_eq!(snap.pending, ["claude-code", "cursor", "opencode", "agy"]);
        assert_eq!(snap.providers.len(), 1);
        assert_eq!(snap.providers[0].status, ProviderStatus::NotSetUp);
    }

    #[test]
    fn one_slow_tool_cannot_hold_the_refresh_past_the_deadline() {
        fn slow() -> Collected {
            std::thread::sleep(std::time::Duration::from_secs(5));
            Err(ProviderError::Missing("not here".into()))
        }
        static RUNNING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
        let start = std::time::Instant::now();
        let collects = defs([quick, quick, quick, quick, slow]);
        let deadline = std::time::Duration::from_millis(300);
        let snap = collect_all(&collects, deadline, &RUNNING, |_| {});
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "waited {:?}",
            start.elapsed()
        );
        assert!(snap.pending.is_empty());
        let agy = snap.providers.iter().find(|p| p.source == "agy").unwrap();
        assert_eq!(agy.status, ProviderStatus::Error);
        // The slow read is still going: the next refresh skips it instead of
        // starting a second thread, and the quick tools are read again.
        let again = collect_all(&collects, deadline, &RUNNING, |_| {});
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
        let agy = again.providers.iter().find(|p| p.source == "agy").unwrap();
        assert!(agy.note.contains("still answering"), "{}", agy.note);
        assert!(!RUNNING.lock().unwrap().contains("claude-code"));
    }

    #[test]
    fn a_complete_snapshot_has_nothing_pending() {
        let err = ProviderError::Missing("not here".into());
        let results = vec![Some(Err(err)); 5];
        let snap = merge_results(&defs([quick; 5]), &results);
        assert!(snap.pending.is_empty());
        assert_eq!(snap.providers.len(), 5);
        assert!(snap
            .account
            .plan_mode_note
            .starts_with("Claude usage is not available."));
    }

    /// Two accounts: two entries with their own ids, one share slice, and the
    /// first account's figures at the top level.
    #[test]
    fn each_claude_account_keeps_its_own_entry_and_view() {
        let mut list = defs([quick; 5]);
        let mut work = list[0].clone();
        work.id = "claude-code@0a1b2c3d".into();
        list.insert(1, work);
        let first = Some(Err(ProviderError::Auth("expired".into())));
        let second = Some(Err(ProviderError::Missing("Run claude /login.".into())));
        let results = vec![first, second, None, None, None, None];
        let snap = merge_results(&list, &results);
        let ids: Vec<&str> = snap.providers.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["claude-code", "claude-code@0a1b2c3d"]);
        assert_eq!(snap.sources.len(), 1, "one Claude slice");
        let keys: Vec<&str> = snap
            .claude_accounts
            .iter()
            .map(|v| v.key.as_str())
            .collect();
        assert_eq!(keys, ["", "0a1b2c3d"]);
        assert!(snap.claude_accounts[1]
            .account
            .plan_mode_note
            .ends_with("Run claude /login."));
        assert!(
            snap.account.plan_mode_note.ends_with("expired"),
            "{}",
            snap.account.plan_mode_note
        );
        assert_eq!(snap.providers[1].name, "Claude Code · 0a1b2c3d");
    }
}
