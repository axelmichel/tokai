//! When agents were working (#167), from the tools' own logs.
//!
//! An agent works from the moment a prompt is sent until its last step before
//! the next one, its tools' run time included. Everything else is idle: the
//! time a prompt is being written, and the time a question the agent asked
//! waits for its answer. Two things the logs cannot tell apart: a tool that
//! runs and one that waits for permission. So one step longer than
//! [`MAX_STEP`] is not counted: that is a prompt left unanswered or a computer
//! asleep far more often than work.

use serde::{Deserialize, Serialize};

/// The longest single step that counts as work.
const MAX_STEP: i64 = 30 * 60;
/// Days the card draws, plus the part of a day at either end.
const DAYS: i64 = 8;

/// Start and end of a stretch of work, unix seconds.
pub(crate) type Span = (i64, i64);

/// What one log line says about the agent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Step {
    /// A prompt: the agent starts here, and what came before was idle.
    Prompt,
    /// A reply, a tool call or a tool's result.
    Agent,
    /// The agent asked the user something: idle until the answer.
    Asks,
}

/// Claude Code's tools that wait for the user.
const CLAUDE_ASKS: [&[u8]; 2] = [
    b"\"name\":\"AskUserQuestion\"",
    b"\"name\":\"ExitPlanMode\"",
];
/// Codex's.
const CODEX_ASKS: &[u8] = b"\"name\":\"request_user_input\"";

/// One log's stretches of work, carried between reads.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Work {
    spans: Vec<Span>,
    /// The last line's time; 0 before the first.
    last: i64,
    asked: bool,
}

impl Work {
    pub(super) fn step(&mut self, at: i64, step: Step) {
        let from = self.last;
        let worked = step != Step::Prompt && !self.asked && from > 0;
        if worked && at > from && at - from <= MAX_STEP {
            match self.spans.last_mut() {
                Some(span) if span.1 == from => span.1 = at,
                _ => self.spans.push((from, at)),
            }
        }
        self.last = self.last.max(at);
        self.asked = step == Step::Asks;
    }

    /// A Claude Code reply line, `raw`.
    pub(super) fn claude_reply(&mut self, at: i64, raw: &[u8]) {
        let asks = CLAUDE_ASKS.iter().any(|n| super::tail::has(raw, n));
        self.step(at, if asks { Step::Asks } else { Step::Agent });
    }

    /// A Codex line, `raw`; `prompt` when the user wrote it.
    pub(super) fn codex(&mut self, at: i64, prompt: bool, raw: &[u8]) {
        let step = match prompt {
            true => Step::Prompt,
            false if super::tail::has(raw, CODEX_ASKS) => Step::Asks,
            false => Step::Agent,
        };
        self.step(at, step);
    }

    pub(super) fn forget_before(&mut self, since: i64) {
        self.spans.retain(|s| s.1 >= since);
    }
}

/// One tool's stretches with at least one agent at work.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub(crate) struct ToolWork {
    pub source: String,
    pub spans: Vec<Span>,
}

/// Agents at work at the same time count once.
fn union(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_unstable();
    let mut out: Vec<Span> = Vec::new();
    for (start, end) in spans {
        match out.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => out.push((start, end)),
        }
    }
    out
}

/// Each tool's work of the last [`DAYS`] days: from the logs' stats (subagents
/// are agents too), and OpenCode's from its database.
pub(super) fn by_tool(
    files: &[super::stats::FileStats],
    opencode: Vec<Span>,
    now: i64,
) -> Vec<ToolWork> {
    let logs = |source: &str| {
        files
            .iter()
            .filter(|f| f.source == source)
            .flat_map(|f| f.stats.work.spans.iter().copied())
            .collect()
    };
    [
        ("claude", logs("claude")),
        ("codex", logs("codex")),
        ("opencode", opencode),
    ]
    .into_iter()
    .map(|(source, mut spans): (&str, Vec<Span>)| {
        spans.retain(|s| s.1 >= now - DAYS * 86_400);
        ToolWork {
            source: source.into(),
            spans: union(spans),
        }
    })
    .filter(|t| !t.spans.is_empty())
    .collect()
}

/// A stretch the tool timed itself (OpenCode), if it is one that counts.
pub(super) fn timed(start: i64, end: i64) -> Option<Span> {
    (end > start && end - start <= MAX_STEP).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Step::{Agent, Asks, Prompt};

    fn work(steps: &[(i64, Step)]) -> Work {
        let mut work = Work::default();
        for (at, step) in steps {
            work.step(*at, *step);
        }
        work
    }

    #[test]
    fn work_runs_from_the_prompt_to_the_last_step() {
        // Ten minutes writing the next prompt are idle.
        let w = work(&[
            (100, Prompt),
            (130, Agent),
            (400, Agent),
            (1000, Prompt),
            (1060, Agent),
        ]);
        assert_eq!(w.spans, vec![(100, 400), (1000, 1060)]);
    }

    #[test]
    fn a_question_is_idle_until_its_answer() {
        let w = work(&[(100, Prompt), (120, Asks), (900, Agent), (950, Agent)]);
        assert_eq!(w.spans, vec![(100, 120), (900, 950)]);
        let mut claude = Work::default();
        claude.step(10, Prompt);
        claude.claude_reply(
            20,
            br#"{"content":[{"type":"tool_use","name":"AskUserQuestion"}]}"#,
        );
        claude.step(500, Agent);
        assert_eq!(claude.spans, vec![(10, 20)]);
    }

    #[test]
    fn a_step_over_half_an_hour_is_not_work() {
        let w = work(&[(100, Prompt), (160, Agent), (160 + MAX_STEP + 1, Agent)]);
        assert_eq!(w.spans, vec![(100, 160)]);
        assert_eq!(work(&[(1, Prompt), (1 + MAX_STEP, Agent)]).spans.len(), 1);
        assert_eq!(timed(5, 5 + MAX_STEP), Some((5, 5 + MAX_STEP)));
        assert_eq!(timed(5, 6 + MAX_STEP), None);
    }

    #[test]
    fn a_read_picks_up_where_the_last_one_stopped() {
        let whole = work(&[(100, Prompt), (130, Agent), (190, Agent)]);
        let saved = serde_json::to_string(&work(&[(100, Prompt), (130, Agent)])).unwrap();
        let mut resumed: Work = serde_json::from_str(&saved).unwrap();
        resumed.step(190, Agent);
        assert_eq!(resumed, whole);
    }

    #[test]
    fn agents_at_the_same_time_count_once() {
        assert_eq!(
            union(vec![(50, 60), (0, 10), (5, 20), (20, 30)]),
            vec![(0, 30), (50, 60)]
        );
    }
}
