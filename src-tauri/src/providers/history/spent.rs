//! The tokens a Claude Code session spent lately, its subagents' included
//! (#136): what Live's burn share, the burn-spike alert and `usage_report`
//! rank sessions by. Codex and OpenCode subagents are sessions with a row of
//! their own, so their tokens already show there and are not added twice.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::sessions::{HOUR_SECS, MAX_LINE};
use super::speed::BURN_SECS;
use super::tail::{has, last_event, lines, read_back_to, recent_jsonl};
use super::{claude, Tokens};

pub(super) struct Spent {
    now: i64,
    /// Replies counted: a forked subagent's log starts with its parent's.
    seen: HashSet<u64>,
    /// Input, output and cache writes of the last hour.
    pub(super) hour: u64,
    /// The same over the last [`BURN_SECS`].
    pub(super) burn: u64,
}

impl Spent {
    pub(super) fn new(now: i64) -> Self {
        Self {
            now,
            seen: HashSet::new(),
            hour: 0,
            burn: 0,
        }
    }

    /// Counts one reply. False when it was counted before: a reply is written
    /// several times while it streams.
    pub(super) fn add(&mut self, hash: Option<u64>, at: i64, tokens: &Tokens) -> bool {
        if hash.is_some_and(|h| !self.seen.insert(h)) {
            return false;
        }
        let fresh = tokens.input + tokens.output + tokens.cache_write;
        if at >= self.now - HOUR_SECS {
            self.hour += fresh;
        }
        if at >= self.now - BURN_SECS {
            self.burn += fresh;
        }
        true
    }

    /// Adds the subagents of the session whose transcript is `transcript`.
    /// Only logs written to in the last hour are read, each back to the hour's start.
    pub(super) fn add_subagents(&mut self, transcript: &Path) {
        for log in subagent_logs(transcript, self.now - HOUR_SECS) {
            let Ok((tail, start)) = read_back_to(&log, self.now - HOUR_SECS) else {
                continue;
            };
            for raw in lines(&tail, start > 0) {
                if raw.len() > MAX_LINE || !has(raw, b"\"usage\"") {
                    continue;
                }
                if let Some((hash, at, _, tokens)) = claude::parse(raw, self.now - HOUR_SECS) {
                    self.add(hash, at, &tokens);
                }
            }
        }
    }
}

/// The logs of a Claude session's subagents written to since `since`.
pub(super) fn subagent_logs(transcript: &Path, since: i64) -> Vec<PathBuf> {
    recent_jsonl(&transcript.with_extension("").join("subagents"), since)
}

/// When one of them last did something: a session that hands out work and
/// waits writes nothing itself, for half an hour and more.
pub(super) fn last_subagent_event(transcript: &Path, since: i64) -> Option<i64> {
    subagent_logs(transcript, since)
        .iter()
        .filter_map(|log| last_event(log))
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::timefmt::parse_iso_to_unix;

    fn reply(id: &str, time: &str, input: u64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-12-08T{time}Z","requestId":"r-{id}","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":{input},"cache_read_input_tokens":9000}}}}}}"#
        )
    }

    #[test]
    fn subagents_count_for_their_session_and_a_copied_reply_once() {
        let dir = std::env::temp_dir().join(format!("tokai-spent-{}", std::process::id()));
        let workers = dir.join("abc").join("subagents");
        std::fs::create_dir_all(&workers).unwrap();
        let transcript = dir.join("abc.jsonl");
        let now = parse_iso_to_unix("2026-12-08T12:00:00Z").unwrap();
        let own = reply("own", "11:50:00", 100);
        let log = [
            // Copied from the parent when the subagent was forked.
            own.clone(),
            reply("old", "10:30:00", 1_000),
            // Streamed: the same reply twice.
            reply("w1", "11:30:00", 20),
            reply("w1", "11:30:00", 20),
            reply("w2", "11:58:00", 3),
        ];
        std::fs::write(workers.join("agent-a.jsonl"), log.join("\n") + "\n").unwrap();

        let mut spent = Spent::new(now);
        let (hash, at, _, tokens) = claude::parse(own.as_bytes(), 0).unwrap();
        assert!(spent.add(hash, at, &tokens));
        assert!(!spent.add(hash, at, &tokens));
        assert_eq!(spent.hour, 100, "cache reads are not burn");
        spent.add_subagents(&transcript);
        assert_eq!(spent.hour, 123, "own 100, subagent 20 + 3");
        assert_eq!(spent.burn, 3, "only the last five minutes");

        // A session with no subagents keeps its own count.
        let mut alone = Spent::new(now);
        alone.add_subagents(&dir.join("other.jsonl"));
        assert_eq!(alone.hour, 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_logs_written_in_the_last_hour_are_read() {
        let dir = std::env::temp_dir().join(format!("tokai-spent-old-{}", std::process::id()));
        let workers = dir.join("abc").join("subagents");
        std::fs::create_dir_all(&workers).unwrap();
        std::fs::write(workers.join("agent-a.jsonl"), "{}\n").unwrap();
        let wrote = crate::providers::timefmt::now_unix_ms() as i64 / 1000;
        let transcript = dir.join("abc.jsonl");
        assert_eq!(subagent_logs(&transcript, wrote - 60).len(), 1);
        assert!(subagent_logs(&transcript, wrote + 60).is_empty());

        // The session itself is quiet; its subagent is what dates it.
        let log = reply("w", "11:58:00", 5) + "\n";
        std::fs::write(workers.join("agent-a.jsonl"), log).unwrap();
        let at = parse_iso_to_unix("2026-12-08T11:58:00Z");
        assert_eq!(last_subagent_event(&transcript, wrote - 60), at);
        assert_eq!(last_subagent_event(&dir.join("none.jsonl"), 0), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
