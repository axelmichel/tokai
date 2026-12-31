//! Codex session logs: `turn_context` lines name the model, and `token_count`
//! events carry the session's running totals. Each event adds what the totals
//! grew by since the previous one, so repeated events never double count.
//!
//! Codex counts cached input inside `input_tokens`; here input is the uncached
//! part and cached input is its own column.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::leaks::{CodexScan, CODEX_NEEDLES};
use super::sessions::{project_name, short_title, MAX_LINE};
use super::speed::{self, CodexClock, CodexEvent};
use super::stats::FileStats;
use super::tail::{has, lines};
use super::{
    add_to, read_new_lines, recent_jsonl, FileCursor, HourBucket, Scan, SourceRead, Tokens, Totals,
};
use crate::providers::timefmt::parse_iso_to_unix;

const INDEX: &str = "history-codex";
/// 6: when agents worked is kept too (#167), so every log is read again once.
const VERSION: u32 = 6;

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    files: HashMap<String, FileEntry>,
}

/// One log's read position and what it added, kept together so a file that
/// returns resumes, and a rewritten one replaces its own share only.
#[derive(Default, Serialize, Deserialize)]
struct FileEntry {
    cursor: FileCursor,
    buckets: Vec<HourBucket>,
}

/// Carried per file between reads.
#[derive(Default, Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub(super) struct Running {
    input: u64,
    cached: u64,
    output: u64,
    cache_write: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct FileState {
    pub(super) model: Option<String>,
    pub(super) last: Option<Running>,
    /// The turn being timed (`speed.rs`).
    #[serde(default)]
    pub(super) clock: CodexClock,
}

/// The folder the Codex collector reads: `CODEX_HOME`, Omarchy's active
/// account, `~/.codex`, or Codex inside WSL.
fn codex_home() -> Option<PathBuf> {
    crate::providers::codex::codex_home().ok()
}

pub(super) fn sessions_dir() -> Option<PathBuf> {
    Some(codex_home()?.join("sessions")).filter(|dir| dir.is_dir())
}

/// The name Codex gave a thread (or the user set), from `session_index.jsonl`.
/// The file is append-only, so the last line for `id` wins; only its last MB is read.
pub(super) fn thread_name(id: &str) -> Option<String> {
    let path = codex_home()?.join("session_index.jsonl");
    let (tail, start) = super::tail::read_tail(&path, 1 << 20).ok()?;
    thread_name_in(&tail, start > 0, id)
}

fn thread_name_in(tail: &[u8], skip_first: bool, id: &str) -> Option<String> {
    let needle = format!("\"{id}\"");
    lines(tail, skip_first)
        .rev()
        .filter(|raw| has(raw, needle.as_bytes()))
        .filter_map(|raw| serde_json::from_slice::<Value>(raw).ok())
        .filter(|line| line.get("id").and_then(Value::as_str) == Some(id))
        .find_map(|line| {
            let name = line.get("thread_name")?.as_str()?.trim();
            (!name.is_empty()).then(|| short_title(name))
        })
}

/// What a Codex session log's head says: id, folder, start, first prompt, model.
#[derive(Default)]
pub(super) struct CodexHead {
    pub(super) id: Option<String>,
    pub(super) cwd: Option<String>,
    pub(super) started: Option<i64>,
    pub(super) prompt: Option<String>,
    pub(super) model: Option<String>,
}

pub(super) fn head(head: &[u8]) -> CodexHead {
    let mut meta = CodexHead::default();
    for raw in lines(head, false) {
        if raw.len() > MAX_LINE
            || !(has(raw, b"\"session_meta\"")
                || has(raw, b"\"role\":\"user\"")
                || has(raw, b"\"turn_context\""))
        {
            continue;
        }
        let Ok(line) = serde_json::from_slice::<Value>(raw) else {
            continue;
        };
        let payload = line.get("payload");
        match line.get("type").and_then(Value::as_str) {
            Some("session_meta") => {
                meta.id = payload
                    .and_then(|p| p.get("id"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                meta.cwd = payload
                    .and_then(|p| p.get("cwd"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                meta.started = payload
                    .and_then(|p| p.get("timestamp"))
                    .and_then(Value::as_str)
                    .and_then(parse_iso_to_unix);
            }
            Some("turn_context") if meta.model.is_none() => {
                meta.model = payload
                    .and_then(|p| p.get("model"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
            Some("response_item") if meta.prompt.is_none() => {
                let is_user = payload.is_some_and(|p| {
                    p.get("type").and_then(Value::as_str) == Some("message")
                        && p.get("role").and_then(Value::as_str) == Some("user")
                });
                if is_user {
                    meta.prompt = payload
                        .and_then(|p| p.get("content"))
                        .and_then(Value::as_array)
                        .and_then(|blocks| {
                            blocks
                                .iter()
                                .filter_map(|b| b.get("text").and_then(Value::as_str))
                                .find(|t| !t.trim().is_empty() && !t.trim_start().starts_with('<'))
                        })
                        .map(short_title);
                }
            }
            _ => {}
        }
    }
    meta
}

pub(super) fn read(since: i64, _now: i64, mode: Scan) -> SourceRead {
    let Some(dir) = sessions_dir() else {
        return SourceRead::not_set_up("codex", "No Codex session logs on this machine.");
    };
    let mut index: Index = mode.load(INDEX, VERSION);
    index.version = VERSION;
    let (buckets, files) = scan(&dir, &mut index, since);
    mode.save(INDEX, &index);
    SourceRead {
        stats: file_stats(&index),
        ..SourceRead::ok("codex", buckets, format!("{files} sessions read"))
    }
}

/// Reads what is new under `dir` into `index`; returns the buckets and the
/// number of session files read.
fn scan(dir: &std::path::Path, index: &mut Index, since: i64) -> (Vec<HourBucket>, usize) {
    let files = recent_jsonl(dir, since);
    for path in &files {
        let key = path.to_string_lossy().to_string();
        let mut entry = index.files.remove(&key).unwrap_or_default();
        // Shorter than what was read: rewritten. Drop its share and read it again.
        if std::fs::metadata(path).is_ok_and(|m| m.len() < entry.cursor.offset) {
            entry = FileEntry::default();
        }
        let mut state: FileState =
            serde_json::from_value(entry.cursor.state.clone()).unwrap_or_default();
        let mut added = Totals {
            buckets: std::mem::take(&mut entry.buckets),
        }
        .into_map();
        let mut stats = std::mem::take(&mut entry.cursor.stats);
        let mut leaks = CodexScan::default();
        let mut needles: Vec<&[u8]> = vec![b"turn_context", b"\"session_meta\""];
        needles.extend(CODEX_NEEDLES);
        let base = needles.clone();
        needles.extend(speed::CODEX_NEEDLES);
        let _ = read_new_lines(path, &mut entry.cursor, &needles, |raw| {
            if let Some(event) = speed::codex_event(raw) {
                state.clock.event(event);
                let prompt = matches!(event, CodexEvent::Prompt(_));
                stats.work.codex(event.ms() / 1000, prompt, raw);
            }
            // Tool output, reasoning and messages only time turns.
            if raw.len() > MAX_LINE || !base.iter().any(|n| has(raw, n)) {
                return;
            }
            let Ok(line) = serde_json::from_slice::<Value>(raw) else {
                return;
            };
            leaks.value(&line);
            if line.get("type").and_then(Value::as_str) == Some("session_meta") {
                let cwd = line.pointer("/payload/cwd").and_then(Value::as_str);
                stats.project = project_name(cwd);
            }
            if let Some((at, model, tokens)) = step(&line, &mut state) {
                let turn = state.clock.count(tokens.output);
                if at >= since {
                    add_to(&mut added, "codex", &model, at, &tokens);
                    if let Some(t) = turn {
                        speed::add_timed(&mut added, "codex", &model, at, (t.output, t.ms));
                    }
                    let context = line.pointer("/payload/info/last_token_usage/input_tokens");
                    stats.turn(at, &tokens, context.and_then(Value::as_u64).unwrap_or(0));
                }
            }
        });
        // A rewritten log starts over: its old stats went with the old cursor.
        if entry.cursor.offset > 0 {
            stats.add_leaks(leaks.leaks, leaks.items);
            stats.forget_before(since);
            entry.cursor.stats = stats;
        }
        entry.cursor.state = serde_json::to_value(&state).unwrap_or(Value::Null);
        entry.buckets = Totals::from_map(added, since).buckets;
        index.files.insert(key, entry);
    }

    // A log that is gone keeps its entry while it still holds recent usage.
    let live: std::collections::HashSet<String> = files
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    for entry in index.files.values_mut() {
        entry.buckets.retain(|b| b.hour >= since);
    }
    index
        .files
        .retain(|k, e| live.contains(k) || !e.buckets.is_empty());

    let mut totals: HashMap<(i64, String), HourBucket> = HashMap::new();
    for b in index.files.values().flat_map(|e| &e.buckets) {
        let tokens = Tokens {
            input: b.input,
            output: b.output,
            cache_read: b.cache_read,
            cache_write: b.cache_write,
            requests: b.requests,
            cents: b.cents,
        };
        add_to(&mut totals, "codex", &b.model, b.hour, &tokens);
        speed::add_timed(
            &mut totals,
            "codex",
            &b.model,
            b.hour,
            (b.timed_output, b.timed_ms),
        );
    }
    (totals.into_values().collect(), files.len())
}

/// Every log's session stats.
fn file_stats(index: &Index) -> Vec<FileStats> {
    index
        .files
        .iter()
        .map(|(path, entry)| FileStats {
            source: "codex",
            path: path.clone(),
            stats: entry.cursor.stats.clone(),
        })
        .collect()
}

/// Advance one line. Returns the tokens a `token_count` event added.
pub(super) fn step(line: &Value, state: &mut FileState) -> Option<(i64, String, Tokens)> {
    let payload = line.get("payload")?;
    if line.get("type").and_then(|v| v.as_str()) == Some("turn_context") {
        if let Some(model) = payload.get("model").and_then(|v| v.as_str()) {
            state.model = Some(model.to_string());
        }
        return None;
    }
    if payload.get("type").and_then(|v| v.as_str()) != Some("token_count") {
        return None;
    }
    let total = payload.pointer("/info/total_token_usage")?;
    let num = |key: &str| total.get(key).and_then(|v| v.as_u64()).unwrap_or(0);
    let now = Running {
        input: num("input_tokens"),
        cached: num("cached_input_tokens"),
        output: num("output_tokens"),
        cache_write: num("cache_write_input_tokens"),
    };
    let prev = state.last.unwrap_or_default();
    state.last = Some(now);
    // Totals only grow within a session; a drop means they started over.
    let grew = |a: u64, b: u64| if a >= b { a - b } else { a };
    let input = grew(now.input, prev.input);
    let cached = grew(now.cached, prev.cached).min(input);
    let delta = Tokens {
        input: input - cached,
        cache_read: cached,
        output: grew(now.output, prev.output),
        cache_write: grew(now.cache_write, prev.cache_write),
        requests: 1,
        cents: 0.0,
    };
    if delta.input + delta.cache_read + delta.output + delta.cache_write == 0 {
        return None;
    }
    let at = parse_iso_to_unix(line.get("timestamp")?.as_str()?)?;
    let model = state.model.clone().unwrap_or_else(|| "unknown".into());
    Some((at, model, delta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn count(input: u64, cached: u64, output: u64) -> Value {
        json!({"timestamp": "2026-12-07T07:15:21.972Z", "type": "event_msg",
               "payload": {"type": "token_count", "info": {"total_token_usage": {
                   "input_tokens": input, "cached_input_tokens": cached, "output_tokens": output}}}})
    }

    fn total(buckets: &[HourBucket]) -> u64 {
        buckets
            .iter()
            .map(|b| b.input + b.cache_read + b.output)
            .sum()
    }

    fn log(totals: &[u64]) -> String {
        totals
            .iter()
            .map(|t| {
                format!("{}\n", json!({"timestamp": "2026-12-07T07:15:21Z", "type": "event_msg",
                    "payload": {"type": "token_count", "info": {"total_token_usage": {"input_tokens": t}}}}))
            })
            .collect()
    }

    #[test]
    fn a_log_that_returns_or_is_rewritten_is_not_counted_twice() {
        let dir = std::env::temp_dir().join(format!("tokai-h01-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rollout.jsonl");
        let since = parse_iso_to_unix("2026-12-01T00:00:00Z").unwrap();
        let mut index = Index::default();

        std::fs::write(&file, log(&[100])).unwrap();
        assert_eq!(total(&scan(&dir, &mut index, since).0), 100);
        // Moved aside for a while, then back: still 100.
        let aside = std::env::temp_dir().join(format!("tokai-h01-{}.aside", std::process::id()));
        std::fs::rename(&file, &aside).unwrap();
        assert_eq!(total(&scan(&dir, &mut index, since).0), 100);
        std::fs::rename(&aside, &file).unwrap();
        assert_eq!(
            total(&scan(&dir, &mut index, since).0),
            100,
            "restored log counted twice"
        );

        // Grows to 150, then is rewritten shorter with a total of 120.
        std::fs::write(&file, log(&[100, 150])).unwrap();
        assert_eq!(total(&scan(&dir, &mut index, since).0), 150);
        std::fs::write(&file, log(&[120])).unwrap();
        assert_eq!(
            total(&scan(&dir, &mut index, since).0),
            120,
            "rewrite kept the old count"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_stats_add_up_over_appended_reads() {
        let dir = std::env::temp_dir().join(format!("tokai-h02-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rollout.jsonl");
        let since = parse_iso_to_unix("2026-12-01T00:00:00Z").unwrap();
        let mut index = Index::default();
        let meta = json!({"type": "session_meta", "payload": {"id": "s1", "cwd": "/home/u/tokai"}});
        let prompt =
            json!({"type": "event_msg", "payload": {"type": "user_message", "message": "fix it"}});
        let read = json!({"type": "response_item", "payload": {"type": "function_call",
            "arguments": "{\"cmd\":\"sed -n 1,9p a.rs\"}"}});
        let first = format!("{meta}\n{prompt}\n{read}\n{}", log(&[100]));
        std::fs::write(&file, &first).unwrap();
        scan(&dir, &mut index, since);
        std::fs::write(&file, format!("{first}{read}\n{}", log(&[150, 200]))).unwrap();
        scan(&dir, &mut index, since);

        let stats = &file_stats(&index)[0].stats;
        assert_eq!(stats.project, "tokai");
        assert_eq!(
            (stats.leaks.reads, stats.leaks.prompts, stats.leaks.turns),
            (2, 1, 3)
        );
        assert_eq!(stats.weight, 200.0);
        assert_eq!(stats.slots.len(), 1);

        // Rewritten shorter: the stats start over with the file.
        std::fs::write(&file, log(&[50])).unwrap();
        scan(&dir, &mut index, since);
        let stats = &file_stats(&index)[0].stats;
        assert_eq!(
            (stats.leaks.reads, stats.leaks.turns, stats.project.as_str()),
            (0, 1, "")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_turn_is_timed_to_the_last_model_item_across_two_reads() {
        let dir = std::env::temp_dir().join(format!("tokai-h03-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rollout.jsonl");
        let since = parse_iso_to_unix("2026-12-01T00:00:00Z").unwrap();
        let mut index = Index::default();
        let at = |t: &str| format!("2026-12-07T07:{t}Z");
        let item = |t: &str, kind: &str| json!({"timestamp": at(t), "type": "response_item", "payload": {"type": kind}});
        let total = |t: &str, input: u64, output: u64| {
            json!({"timestamp": at(t), "type": "event_msg",
            "payload": {"type": "token_count", "info": {"total_token_usage": {"input_tokens": input, "output_tokens": output}}}})
        };
        let first = [
            json!({"timestamp": at("00:00.000"), "type": "event_msg", "payload": {"type": "user_message", "message": "go"}}),
            item("00:02.000", "reasoning"),
            item("00:08.000", "function_call"),
            // The tool runs for 16 minutes; its token count comes after it.
            item("16:30.000", "function_call_output"),
            total("16:30.100", 1000, 400),
        ];
        let first: String = first.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&file, &first).unwrap();
        scan(&dir, &mut index, since);
        let answer = json!({"timestamp": at("16:40.000"), "type": "response_item",
            "payload": {"type": "message", "role": "assistant", "content": []}});
        std::fs::write(
            &file,
            format!("{first}{answer}\n{}\n", total("16:40.050", 1500, 650)),
        )
        .unwrap();
        let (buckets, _) = scan(&dir, &mut index, since);
        let timed = buckets
            .iter()
            .fold((0, 0), |(o, m), b| (o + b.timed_output, m + b.timed_ms));
        // 400 tokens in 8 s, then 250 in 10 s (from the tool output to the answer).
        assert_eq!(timed, (650, 18_000));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn counts_what_the_running_totals_grew_by() {
        let mut state = FileState::default();
        let ctx = json!({"timestamp": "2026-12-07T07:00:00Z", "type": "turn_context", "payload": {"model": "gpt-6.1-terra"}});
        assert!(step(&ctx, &mut state).is_none());

        let (_, model, first) = step(&count(1000, 800, 50), &mut state).unwrap();
        assert_eq!(model, "gpt-6.1-terra");
        assert_eq!(
            (first.input, first.cache_read, first.output),
            (200, 800, 50)
        );

        // The same event repeated adds nothing.
        assert!(step(&count(1000, 800, 50), &mut state).is_none());

        let (_, _, second) = step(&count(1500, 1200, 80), &mut state).unwrap();
        assert_eq!(
            (second.input, second.cache_read, second.output),
            (100, 400, 30)
        );
    }

    #[test]
    fn the_last_thread_name_for_the_id_wins() {
        let index = concat!(
            "{\"id\":\"a\",\"thread_name\":\"Old\"}\n",
            "{\"id\":\"b\",\"thread_name\":\"Other\"}\n",
            "{\"id\":\"a\",\"thread_name\":\"Fix login\"}\n",
            "{\"id\":\"c\",\"thread_name\":\" \"}\n",
        );
        assert_eq!(
            thread_name_in(index.as_bytes(), false, "a").as_deref(),
            Some("Fix login")
        );
        assert_eq!(thread_name_in(index.as_bytes(), false, "c"), None);
        assert_eq!(thread_name_in(index.as_bytes(), false, "zz"), None);
    }
}
