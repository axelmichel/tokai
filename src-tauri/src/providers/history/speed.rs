//! Token speed (#101): how fast a model wrote its replies, read from the
//! tools' own logs. Nothing here calls a model or stores a history of its own.
//!
//! A turn runs from the prompt or tool result the model answers to the
//! model's last output of that reply, so a tool's own run time is never in
//! it. Speed is the turn's output tokens over that time: end to end, the wait
//! for the first token included, not the model's raw decoding speed.
//!
//! - Claude Code: from a `user` line (prompt or tool result) to the reply's
//!   last line. A reply is written one line per content block, all with the
//!   same message id and usage.
//! - Codex: from `user_message` or a tool's output to the last model item
//!   (reasoning, message, tool call). Its `token_count` comes after the tool
//!   has run, so it closes the turn but never times it.
//! - OpenCode: one message row holds both `time.created` and `time.completed`
//!   (OpenCode 2 also `time.streamed`, before its tools finish: the turn ends there).
//!
//! Turns with fewer than [`MIN_OUTPUT`] tokens or at most [`MIN_MS`] are left
//! out of every speed: tool acknowledgements and clock ties say nothing about
//! the model and would only spike the figures.

use std::borrow::Cow;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{HourBucket, BUCKET_SECS};
use crate::providers::timefmt::parse_iso_to_unix_ms;

pub(super) const MIN_OUTPUT: u64 = 20;
pub(super) const MIN_MS: u64 = 100;
/// Live's burn rate covers the tokens of this many last seconds.
pub(super) const BURN_SECS: i64 = 300;

/// One timed model turn that passed the noise filter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Turn {
    /// When the reply ended, unix ms.
    pub end_ms: i64,
    pub output: u64,
    pub ms: u64,
}

impl Turn {
    /// A turn from `start` to `end` (unix ms), if it is long and large enough to time.
    pub(super) fn new(start: i64, end: i64, output: u64) -> Option<Turn> {
        let ms = u64::try_from(end - start).ok()?;
        (output >= MIN_OUTPUT && ms > MIN_MS).then_some(Turn {
            end_ms: end,
            output,
            ms,
        })
    }
}

/// Add timed output and time to the bucket of the reply at `at` (unix
/// seconds), the one its tokens went to, so a model's speed follows any range.
pub(super) fn add_timed(
    map: &mut HashMap<(i64, String), HourBucket>,
    source: &str,
    model: &str,
    at: i64,
    (output, ms): (u64, u64),
) {
    let hour = at - at.rem_euclid(BUCKET_SECS);
    let bucket = map
        .entry((hour, model.to_string()))
        .or_insert_with(|| HourBucket {
            source: source.into(),
            model: model.into(),
            hour,
            ..Default::default()
        });
    bucket.timed_output += output;
    bucket.timed_ms += ms;
}

/// Tokens per second, to one decimal.
fn per_sec(output: u64, ms: u64) -> Option<f64> {
    (ms > 0).then(|| (output as f64 * 10_000.0 / ms as f64).round() / 10.0)
}

// --- Claude Code ---------------------------------------------------------

/// A Claude reply still being written: its lines share one id and usage.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub(super) struct OpenReply {
    /// Message id + request id hash, as the history reader dedups replies.
    pub key: Option<u64>,
    /// Unix seconds of its first line: the bucket its tokens went to.
    pub at: i64,
    pub model: String,
    output: u64,
    start: Option<i64>,
    end: i64,
}

/// Where a Claude transcript stands between reads.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub(super) struct ClaudeClock {
    /// When the prompt or tool result the next reply answers was written, unix ms.
    start: Option<i64>,
    reply: Option<OpenReply>,
}

/// A closed reply and its timed turn.
pub(super) type Closed = (OpenReply, Turn);

impl ClaudeClock {
    /// A `user` line: what the next reply answers. A prompt ends the reply
    /// before it; a tool result does not, since tools can run while a reply
    /// still streams (its next line keeps the same id).
    pub(super) fn user(&mut self, ms: i64, tool_result: bool) -> Option<Closed> {
        let closed = if tool_result { None } else { self.close() };
        self.start = Some(ms);
        closed
    }

    /// The reply still open at the end of a read, for Live: the newest reply
    /// is shown as far as it is written.
    pub(super) fn finish(&mut self) -> Option<Closed> {
        self.close()
    }

    /// One line of a reply. A new message id ends the reply before it; the
    /// new one is timed only from a prompt or tool result, never from it.
    pub(super) fn reply(
        &mut self,
        key: Option<u64>,
        at: i64,
        model: &str,
        output: u64,
        ms: i64,
    ) -> Option<Closed> {
        if let Some(open) = self
            .reply
            .as_mut()
            .filter(|r| r.key.is_some() && r.key == key)
        {
            open.end = open.end.max(ms);
            return None;
        }
        let closed = self.close();
        self.reply = Some(OpenReply {
            key,
            at,
            model: model.to_string(),
            output,
            start: self.start.take(),
            end: ms,
        });
        closed
    }

    fn close(&mut self) -> Option<Closed> {
        let open = self.reply.take()?;
        let turn = Turn::new(open.start?, open.end, open.output)?;
        Some((open, turn))
    }
}

#[derive(Deserialize)]
struct Stamp<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(borrow)]
    timestamp: Option<Cow<'a, str>>,
}

/// The time of a Claude `user` line, unix ms. Only the top-level keys are
/// kept; a large tool result is skipped over, never built.
pub(super) fn claude_user_ms(raw: &[u8]) -> Option<i64> {
    let line: Stamp = serde_json::from_slice(raw).ok()?;
    (line.kind.as_deref() == Some("user"))
        .then_some(line.timestamp)
        .flatten()
        .and_then(|t| parse_iso_to_unix_ms(&t))
}

/// The time of any transcript line, unix ms.
pub(super) fn claude_line_ms(raw: &[u8]) -> Option<i64> {
    let line: Stamp = serde_json::from_slice(raw).ok()?;
    parse_iso_to_unix_ms(&line.timestamp?)
}

/// A line's own `timestamp`, unix ms.
pub(super) fn line_ms(timestamp: Option<&str>) -> Option<i64> {
    parse_iso_to_unix_ms(timestamp?)
}

// --- Codex ---------------------------------------------------------------

/// Codex lines that time a turn, beyond the ones the readers already take
/// (`_call"` for tool calls, `"user_message"`).
pub(super) const CODEX_NEEDLES: [&[u8]; 3] = [
    b"_call_output\"",
    b"\"reasoning\"",
    b"\"role\":\"assistant\"",
];

/// What a Codex line means for timing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CodexEvent {
    /// A prompt: what the model answers next.
    Prompt(i64),
    /// A tool's output: answered next too.
    Input(i64),
    /// Reasoning, a message or a tool call from the model.
    Output(i64),
}

impl CodexEvent {
    pub(super) fn ms(self) -> i64 {
        let (Self::Prompt(ms) | Self::Input(ms) | Self::Output(ms)) = self;
        ms
    }
}

#[derive(Deserialize)]
struct CodexLine<'a> {
    #[serde(borrow)]
    timestamp: Option<Cow<'a, str>>,
    #[serde(borrow)]
    payload: Option<CodexPayload<'a>>,
}

#[derive(Deserialize)]
struct CodexPayload<'a> {
    #[serde(rename = "type", borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(borrow)]
    role: Option<Cow<'a, str>>,
}

/// The timing event a Codex line records, if any. Only `timestamp` and the
/// payload's type and role are kept; a large tool output is skipped over.
pub(super) fn codex_event(raw: &[u8]) -> Option<CodexEvent> {
    let has = |n: &[u8]| super::tail::has(raw, n);
    if !(has(b"_call\"") || has(b"\"user_message\"") || CODEX_NEEDLES.iter().any(|n| has(n))) {
        return None;
    }
    let line: CodexLine = serde_json::from_slice(raw).ok()?;
    let payload = line.payload?;
    let ms = parse_iso_to_unix_ms(&line.timestamp?)?;
    match payload.kind.as_deref()? {
        "user_message" => Some(CodexEvent::Prompt(ms)),
        "function_call_output" | "custom_tool_call_output" => Some(CodexEvent::Input(ms)),
        "reasoning" | "function_call" | "custom_tool_call" | "web_search_call"
        | "local_shell_call" => Some(CodexEvent::Output(ms)),
        "message" if payload.role.as_deref() == Some("assistant") => Some(CodexEvent::Output(ms)),
        _ => None,
    }
}

/// Where a Codex log stands between reads.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub(super) struct CodexClock {
    start: Option<i64>,
    end: Option<i64>,
    /// A tool output that came after the model's turn, before its token count.
    next: Option<i64>,
}

impl CodexClock {
    pub(super) fn event(&mut self, event: CodexEvent) {
        match event {
            CodexEvent::Prompt(ms) | CodexEvent::Input(ms) if self.end.is_some() => {
                self.next = Some(ms);
            }
            CodexEvent::Prompt(ms) | CodexEvent::Input(ms) => self.start = Some(ms),
            CodexEvent::Output(ms) => {
                // Output after a tool's output with no count between: that turn is lost.
                if let Some(next) = self.next.take() {
                    self.start = Some(next);
                }
                if self.start.is_some() {
                    self.end = Some(ms);
                }
            }
        }
    }

    /// A token count with `output` new tokens closes the turn.
    pub(super) fn count(&mut self, output: u64) -> Option<Turn> {
        let turn = Turn::new(self.start?, self.end?, output);
        self.start = self.next.take();
        self.end = None;
        turn
    }
}

// --- Live ----------------------------------------------------------------

/// A live session's speed figures. All empty for tools with no turn times.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Speed {
    /// Output tokens per second of the newest timed turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_turn_tok_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_turn_output: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_turn_ms: Option<u64>,
    /// When it ended, unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_turn_at: Option<i64>,
    /// Sum of output over sum of time, for the timed turns in the part of the log read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_tok_s: Option<f64>,
    /// Input, output and cache writes per minute over the last [`BURN_SECS`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub burn_per_min: Option<u64>,
}

impl Speed {
    /// From a session's timed turns (any order) and its tokens of the last [`BURN_SECS`].
    pub(super) fn of(turns: &[Turn], burn_tokens: u64) -> Speed {
        let last = turns.iter().max_by_key(|t| t.end_ms);
        let (output, ms) = turns
            .iter()
            .fold((0, 0), |(o, m), t| (o + t.output, m + t.ms));
        Speed {
            last_turn_tok_s: last.and_then(|t| per_sec(t.output, t.ms)),
            last_turn_output: last.map(|t| t.output),
            last_turn_ms: last.map(|t| t.ms),
            last_turn_at: last.map(|t| t.end_ms.div_euclid(1000)),
            recent_tok_s: per_sec(output, ms),
            burn_per_min: Some(burn_tokens * 60 / BURN_SECS as u64),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_800_000_000_000;

    #[test]
    fn short_or_tiny_turns_are_never_timed() {
        assert_eq!(Turn::new(T, T + 30_000, 19), None, "under 20 tokens");
        assert_eq!(Turn::new(T, T + 100, 500), None, "0.1 s or less");
        assert_eq!(Turn::new(T, T - 5, 500), None, "a clock that went back");
        assert!(Turn::new(T, T + 101, 20).is_some());
    }

    #[test]
    fn a_claude_reply_on_three_lines_is_timed_to_its_last_line() {
        let mut clock = ClaudeClock::default();
        assert_eq!(clock.user(T, false), None);
        // thinking, text, tool_use: one id, the same usage on every line.
        for (n, at) in [8_000, 9_000, 12_000].into_iter().enumerate() {
            assert_eq!(
                clock.reply(Some(7), 1, "opus", 600, T + at),
                None,
                "line {n}"
            );
        }
        // A tool result does not end it; the next reply does, and the tool's
        // own run time is not in it.
        assert_eq!(clock.user(T + 70_000, true), None);
        let (reply, turn) = clock.reply(Some(8), 1, "opus", 90, T + 75_000).unwrap();
        assert_eq!((reply.key, reply.model.as_str()), (Some(7), "opus"));
        assert_eq!((turn.output, turn.ms), (600, 12_000));
        assert_eq!(per_sec(turn.output, turn.ms), Some(50.0));
    }

    #[test]
    fn a_reply_split_across_two_reads_closes_on_the_second() {
        let mut clock = ClaudeClock::default();
        clock.user(T, false);
        clock.reply(Some(1), 1, "opus", 300, T + 2_000);
        // The cursor keeps the clock between reads.
        let json = serde_json::to_string(&clock).unwrap();
        let mut clock: ClaudeClock = serde_json::from_str(&json).unwrap();
        clock.reply(Some(1), 1, "opus", 300, T + 6_000);
        let (_, turn) = clock.user(T + 9_000, false).unwrap();
        assert_eq!(turn.ms, 6_000);
    }

    #[test]
    fn a_tool_result_written_while_the_reply_streams_does_not_split_it() {
        let mut clock = ClaudeClock::default();
        clock.user(T, false);
        clock.reply(Some(1), 1, "opus", 900, T + 3_000);
        assert_eq!(clock.user(T + 4_000, true), None);
        clock.reply(Some(1), 1, "opus", 900, T + 9_000);
        let (_, turn) = clock.finish().unwrap();
        assert_eq!(turn.ms, 9_000, "one turn, from the prompt to its last line");
        assert_eq!(clock.finish(), None);
    }

    #[test]
    fn a_claude_reply_with_no_prompt_before_it_is_not_timed() {
        // A tail read that starts mid-reply, or a second reply with no prompt between.
        let mut clock = ClaudeClock::default();
        clock.reply(Some(1), 1, "opus", 300, T + 2_000);
        assert_eq!(clock.reply(Some(2), 1, "opus", 300, T + 9_000), None);
        assert_eq!(clock.user(T + 10_000, false), None);
    }

    #[test]
    fn claude_user_lines_give_their_time_without_building_the_tool_result() {
        let raw = br#"{"type":"user","message":{"content":[{"type":"tool_result","content":"{\"timestamp\":\"1999-01-01T00:00:00Z\"}"}]},"timestamp":"2026-12-07T17:00:00.250Z"}"#;
        let ms = claude_user_ms(raw).unwrap();
        assert_eq!(ms % 1000, 250);
        assert_eq!(
            claude_user_ms(br#"{"type":"assistant","timestamp":"2026-12-07T17:00:00Z"}"#),
            None
        );
    }

    fn codex(kind: &str, extra: &str, ms: i64) -> CodexEvent {
        let secs = ms / 1000;
        let stamp = format!(
            "2027-01-15T08:{:02}:{:02}.{:03}Z",
            secs / 60 % 60,
            secs % 60,
            ms % 1000
        );
        let raw = format!(
            r#"{{"timestamp":"{stamp}","type":"response_item","payload":{{"type":"{kind}"{extra}}}}}"#
        );
        codex_event(raw.as_bytes()).unwrap()
    }

    #[test]
    fn codex_lines_are_read_as_inputs_and_outputs() {
        assert!(matches!(
            codex("function_call_output", "", 1_000),
            CodexEvent::Input(_)
        ));
        assert!(matches!(
            codex("function_call", "", 1_000),
            CodexEvent::Output(_)
        ));
        assert!(matches!(
            codex("message", r#","role":"assistant""#, 1_000),
            CodexEvent::Output(_)
        ));
        let user = br#"{"timestamp":"2027-01-15T08:00:00Z","type":"event_msg","payload":{"type":"user_message","message":"hi"}}"#;
        assert!(matches!(codex_event(user), Some(CodexEvent::Prompt(_))));
        let echo = br#"{"timestamp":"2027-01-15T08:00:00Z","type":"response_item","payload":{"type":"message","role":"user"}}"#;
        assert_eq!(codex_event(echo), None);
    }

    #[test]
    fn a_codex_turn_ends_at_the_last_model_item_not_at_the_late_token_count() {
        let mut clock = CodexClock::default();
        clock.event(codex("function_call_output", "", 0));
        clock.event(codex("reasoning", "", 3_000));
        clock.event(codex("function_call", "", 8_000));
        // The tool runs for 990 s; only then is the turn's token count written.
        clock.event(codex("function_call_output", "", 998_000));
        let turn = clock.count(400).unwrap();
        assert_eq!((turn.output, turn.ms), (400, 8_000));
        // The tool output that came before the count starts the next turn.
        clock.event(codex("message", r#","role":"assistant""#, 1_008_000));
        assert_eq!(clock.count(250).unwrap().ms, 10_000);
    }

    #[test]
    fn a_codex_count_with_no_model_output_times_nothing() {
        let mut clock = CodexClock::default();
        assert_eq!(clock.count(400), None, "a tail read that starts mid-turn");
        clock.event(CodexEvent::Input(T));
        assert_eq!(clock.count(400), None);
        clock.event(CodexEvent::Output(T + 4_000));
        assert_eq!(clock.count(400).map(|t| t.ms), Some(4_000));
    }

    #[test]
    fn live_speed_weights_by_time_and_names_the_newest_turn() {
        let turns = [
            Turn::new(T, T + 30_000, 1_500).unwrap(),
            Turn::new(T + 40_000, T + 50_000, 1_000).unwrap(),
        ];
        let speed = Speed::of(&turns, 10_000);
        assert_eq!(speed.last_turn_tok_s, Some(100.0));
        assert_eq!(speed.last_turn_at, Some((T + 50_000) / 1000));
        // 2,500 tokens over 40 s, not the mean of 50 and 100.
        assert_eq!(speed.recent_tok_s, Some(62.5));
        assert_eq!(speed.burn_per_min, Some(2_000));
        let none = Speed::of(&[], 0);
        assert_eq!((none.last_turn_tok_s, none.recent_tok_s), (None, None));
        assert_eq!(none.burn_per_min, Some(0));
    }
}
