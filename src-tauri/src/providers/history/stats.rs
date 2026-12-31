//! Per-session stats kept with each history file cursor, so a refresh adds
//! only what the appended lines say. Two features read them, both ported
//! from Token Furnace:
//!
//! - Active-agent peaks (PRD-028): a session counts as active for 30 minutes
//!   after each turn; the peak is the most sessions active in one slot.
//! - The Checkup leak ranking (`core/analyze/issues.ts`): each session's leak
//!   counts over its whole life, flagged with the same thresholds as the
//!   Active agents card, ranked by share of cost-weighted tokens.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::leaks::Leaks;
use super::sessions::ACTIVE_SECS;
use super::work::Work;
use super::{Tokens, BUCKET_SECS};

/// Token Furnace's compaction targets; `sessionFlags.ts` holds the same numbers.
const CONTEXT_TARGET: [(&str, u64); 2] = [("claude", 400_000), ("codex", 300_000)];
/// How far over its target a peak may go and still count as compacting on
/// time: auto-compact runs after the turn that crosses the limit, so a
/// session set to the target peaks a little over it (Codex at 300k: 300,241,
/// under 0.1%). Kept small: a wide margin hides sessions that never
/// compacted (10% would pass a Claude session that peaked at 440k).
const COMPACT_SLACK_PCT: u64 = 2;
const CALLER_READS: u32 = 100;
const WAKEUPS: u32 = 50;
const TURNS_PER_PROMPT: u32 = 200;
/// Flagged sessions sent to the UI, largest share first.
const MAX_LEAKS: usize = 200;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct SessionStats {
    /// Last folder of the working directory.
    pub project: String,
    pub first_at: i64,
    pub last_at: i64,
    /// Starts of the slots that hold a turn, ascending.
    pub slots: Vec<i64>,
    /// Tokens weighted by list price: input 1, cache write 1.25, cache read 0.1, output 5.
    pub weight: f64,
    /// Largest context one turn read.
    pub peak_context: u64,
    pub leaks: Leaks,
    /// Codex prompts counted from response items, used when it logged no prompt events.
    pub items: Leaks,
    /// When the agent was working (`work.rs`).
    pub work: Work,
}

impl SessionStats {
    /// One counted turn at `at` that read `context` tokens.
    pub(super) fn turn(&mut self, at: i64, tokens: &Tokens, context: u64) {
        let slot = at - at.rem_euclid(BUCKET_SECS);
        if let Err(i) = self.slots.binary_search(&slot) {
            self.slots.insert(i, slot);
        }
        if self.first_at == 0 || at < self.first_at {
            self.first_at = at;
        }
        self.last_at = self.last_at.max(at);
        // ponytail: Anthropic's price ratios for every model; per-model prices if shares look off.
        self.weight += tokens.input as f64
            + tokens.cache_write as f64 * 1.25
            + tokens.cache_read as f64 * 0.1
            + tokens.output as f64 * 5.0;
        self.peak_context = self.peak_context.max(context);
        self.leaks.turns += 1;
    }

    /// Reads, prompts and wakeups a scan of appended lines found. Turns come from `turn`.
    pub(super) fn add_leaks(&mut self, found: Leaks, items: Leaks) {
        self.leaks.reads += found.reads;
        self.leaks.prompts += found.prompts;
        self.leaks.wakeups += found.wakeups;
        self.items.prompts += items.prompts;
        self.items.wakeups += items.wakeups;
    }

    pub(super) fn forget_before(&mut self, since: i64) {
        self.slots.retain(|s| *s >= since);
        self.work.forget_before(since);
    }
}

/// One transcript's stats, as a reader hands them over.
pub(crate) struct FileStats {
    pub source: &'static str,
    pub path: String,
    pub stats: SessionStats,
}

/// Sessions active in one slot.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Activity {
    pub slot: i64,
    pub sessions: u32,
}

/// A session over at least one leak threshold.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeakSession {
    pub source: String,
    pub path: String,
    pub project: String,
    pub first_at: i64,
    pub last_at: i64,
    pub weight: f64,
    pub peak_context: u64,
    pub reads: u32,
    pub wakeups: u32,
    pub turns: u32,
    pub prompts: u32,
    /// The `sessionFlags.ts` kinds it trips: context, reads, wakeups, loop.
    pub kinds: Vec<&'static str>,
}

/// Claude workers run inside their parent session: they are not sessions of their own.
fn is_worker(path: &str) -> bool {
    Path::new(path)
        .components()
        .any(|c| c.as_os_str() == "subagents")
}

/// Active sessions per slot from `since` to `now`, the flagged sessions, and
/// the weight of every session in range (the base of each share).
pub(crate) fn summarize(
    files: &[FileStats],
    since: i64,
    now: i64,
) -> (Vec<Activity>, Vec<LeakSession>, f64) {
    let sessions: Vec<&FileStats> = files
        .iter()
        .filter(|f| f.stats.last_at >= since && !is_worker(&f.path))
        .collect();
    let mut counts: BTreeMap<i64, u32> = BTreeMap::new();
    for f in &sessions {
        let active: BTreeSet<i64> = f
            .stats
            .slots
            .iter()
            .flat_map(|s| (0..=ACTIVE_SECS / BUCKET_SECS).map(move |k| s + k * BUCKET_SECS))
            .filter(|s| (since..=now).contains(s))
            .collect();
        for slot in active {
            *counts.entry(slot).or_default() += 1;
        }
    }
    let activity = counts
        .into_iter()
        .map(|(slot, sessions)| Activity { slot, sessions })
        .collect();
    let total = sessions.iter().map(|f| f.stats.weight).sum();
    let mut leaks: Vec<LeakSession> = sessions.iter().filter_map(|f| flag(f)).collect();
    leaks.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    leaks.truncate(MAX_LEAKS);
    (activity, leaks, total)
}

fn flag(f: &FileStats) -> Option<LeakSession> {
    let s = &f.stats;
    let leaks = s.leaks.or_items(s.items);
    let target = CONTEXT_TARGET
        .iter()
        .find(|(source, _)| *source == f.source)
        .map(|(_, t)| *t);
    let kinds: Vec<&'static str> = [
        (
            "context",
            target.is_some_and(|t| s.peak_context > t + t * COMPACT_SLACK_PCT / 100),
        ),
        ("reads", leaks.reads >= CALLER_READS),
        ("wakeups", leaks.wakeups >= WAKEUPS),
        (
            "loop",
            leaks.turns / leaks.prompts.max(1) >= TURNS_PER_PROMPT,
        ),
    ]
    .into_iter()
    .filter_map(|(kind, hit)| hit.then_some(kind))
    .collect();
    (!kinds.is_empty()).then(|| LeakSession {
        source: f.source.into(),
        path: f.path.clone(),
        project: s.project.clone(),
        first_at: s.first_at,
        last_at: s.last_at,
        weight: s.weight,
        peak_context: s.peak_context,
        reads: leaks.reads,
        wakeups: leaks.wakeups,
        turns: leaks.turns,
        prompts: leaks.prompts,
        kinds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_796_724_000; // 2026-12-08 10:00 UTC, a slot edge

    fn tokens(input: u64) -> Tokens {
        Tokens {
            input,
            requests: 1,
            ..Default::default()
        }
    }

    fn file(source: &'static str, path: &str, turns: &[i64]) -> FileStats {
        let mut stats = SessionStats::default();
        for at in turns {
            stats.turn(*at, &tokens(100), 1000);
        }
        FileStats {
            source,
            path: path.into(),
            stats,
        }
    }

    #[test]
    fn a_session_stays_active_for_thirty_minutes_after_a_turn() {
        let files = [
            // 10:05 -> active in the 10:00, 10:15 and 10:30 slots.
            file("claude", "/p/a.jsonl", &[T0 + 300]),
            // Two turns in one slot count once.
            file("codex", "/c/b.jsonl", &[T0 + 1800, T0 + 1900]),
            // A Claude worker is part of its parent session.
            file("claude", "/p/a/subagents/agent-x.jsonl", &[T0 + 300]),
        ];
        let (activity, _, total) = summarize(&files, T0 - 3600, T0 + 7200);
        let at = |slot: i64| {
            activity
                .iter()
                .find(|a| a.slot == T0 + slot)
                .map_or(0, |a| a.sessions)
        };
        assert_eq!(
            [at(0), at(900), at(1800), at(2700), at(3600), at(4500)],
            [1, 1, 2, 1, 1, 0]
        );
        assert_eq!(total, 300.0);
        // Out of range: an old session is ignored.
        let (activity, _, _) = summarize(&files, T0 + 86_400, T0 + 90_000);
        assert!(activity.is_empty());
    }

    #[test]
    fn a_session_that_compacts_at_its_limit_is_not_late() {
        // Codex compacts after the turn that crosses its 300k limit, so a
        // session that compacts on time still peaks a little over it (seen: 300,241).
        let mut on_time = file("codex", "/c/on-time.jsonl", &[T0]);
        on_time.stats.peak_context = 300_241;
        on_time.stats.leaks.prompts = 1;
        let mut claude = file("claude", "/p/on-time.jsonl", &[T0]);
        claude.stats.peak_context = 404_000;
        claude.stats.leaks.prompts = 1;
        let (_, leaks, _) = summarize(&[on_time, claude], T0 - 3600, T0 + 3600);
        assert!(
            leaks.is_empty(),
            "flagged: {:?}",
            leaks.iter().map(|l| &l.path).collect::<Vec<_>>()
        );
        // Past the margin it is late: a Claude session that peaked at 426k never compacted at 400k.
        let mut late = file("claude", "/p/late.jsonl", &[T0]);
        late.stats.peak_context = 426_000;
        late.stats.leaks.prompts = 1;
        let (_, leaks, _) = summarize(&[late], T0 - 3600, T0 + 3600);
        assert_eq!(leaks.len(), 1);
        assert_eq!(leaks[0].kinds, ["context"]);
    }

    #[test]
    fn sessions_are_flagged_with_the_token_furnace_thresholds() {
        let mut busy = file("codex", "/c/busy.jsonl", &[T0]);
        busy.stats.peak_context = 306_001;
        busy.stats.leaks.turns = 400;
        // No prompt events: the response-item count stands in.
        busy.stats.add_leaks(
            Leaks {
                reads: 100,
                ..Default::default()
            },
            Leaks {
                prompts: 2,
                wakeups: 50,
                ..Default::default()
            },
        );
        let mut calm = file("claude", "/p/calm.jsonl", &[T0]);
        calm.stats.peak_context = 400_000;
        calm.stats.leaks.prompts = 1;
        let (_, leaks, _) = summarize(&[busy, calm], T0 - 3600, T0 + 3600);
        assert_eq!(leaks.len(), 1);
        assert_eq!(leaks[0].kinds, ["context", "reads", "wakeups", "loop"]);
        assert_eq!((leaks[0].prompts, leaks[0].wakeups), (2, 50));
    }

    #[test]
    fn appended_turns_extend_the_slots_and_old_slots_age_out() {
        let mut s = SessionStats::default();
        s.turn(T0 + 900, &tokens(1), 10);
        s.turn(T0, &tokens(1), 30);
        s.turn(T0 + 950, &tokens(1), 20);
        assert_eq!(s.slots, [T0, T0 + 900]);
        assert_eq!((s.first_at, s.last_at, s.peak_context), (T0, T0 + 950, 30));
        assert_eq!(s.leaks.turns, 3);
        s.forget_before(T0 + 1);
        assert_eq!(s.slots, [T0 + 900]);
    }
}
