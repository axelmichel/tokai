//! Live sessions from Codex session logs; `sessions.rs` lists and runs them.
//! Like the Claude reader there, a head read gives the session's id, folder
//! and first prompt, and a bounded tail read gives the rest.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::sessions::{file_stem, project_name, ActiveSession, HEAD_BYTES, HOUR_SECS, MAX_LINE};
use super::speed::{self, Speed, Turn, BURN_SECS};
use super::tail::{has, lines, read_back_to, read_window, recent_part};
use super::{agents, codex, leaks, recent_jsonl};

/// Codex `token_count` and `turn_context` lines are small; a larger match is something else.
const MAX_CODEX_EVENT_LINE: usize = 64 << 10;

pub(super) fn codex_files(since: i64) -> Vec<PathBuf> {
    codex::sessions_dir()
        .map(|dir| recent_jsonl(&dir, since))
        .unwrap_or_default()
}

/// What a Codex tail read says about the session.
#[derive(Default)]
struct Tail {
    state: codex::FileState,
    /// Tokens the tail grew by in the last hour.
    hour_tokens: u64,
    /// ... and in the last [`BURN_SECS`].
    burn_tokens: u64,
    /// Input of the last turn: how full the context is.
    context_tokens: u64,
    turns: Vec<Turn>,
}

fn codex_tail(tail: &[u8], tail_start: u64, now: i64) -> Tail {
    let mut out = Tail::default();
    // Mid-file, the first running total only sets the baseline.
    let mut primed = tail_start == 0;
    for raw in lines(tail, tail_start > 0) {
        if raw.len() <= MAX_LINE {
            if let Some(event) = speed::codex_event(raw) {
                out.state.clock.event(event);
            }
        }
        if raw.len() > MAX_CODEX_EVENT_LINE
            || !(has(raw, b"token_count") || has(raw, b"\"turn_context\""))
        {
            continue;
        }
        let Ok(line) = serde_json::from_slice::<Value>(raw) else {
            continue;
        };
        let counts = line.pointer("/payload/type").and_then(Value::as_str) == Some("token_count")
            && line.pointer("/payload/info/total_token_usage").is_some();
        let baseline_only = counts && !primed && out.state.last.is_none();
        let step = codex::step(&line, &mut out.state);
        if counts {
            primed = true;
            if let Some(n) = line
                .pointer("/payload/info/last_token_usage/input_tokens")
                .and_then(Value::as_u64)
            {
                out.context_tokens = n;
            }
        }
        if let Some((at, _, t)) = step.filter(|_| !baseline_only) {
            out.turns.extend(out.state.clock.count(t.output));
            let fresh = t.input + t.output + t.cache_write;
            out.hour_tokens += if at >= now - HOUR_SECS { fresh } else { 0 };
            out.burn_tokens += if at >= now - BURN_SECS { fresh } else { 0 };
        }
    }
    out
}

pub(super) fn codex_session(path: &Path, now: i64, last_at: i64) -> Option<ActiveSession> {
    let (head, _) = read_window(path, 0, HEAD_BYTES).ok()?;
    let (tail, tail_start) = read_back_to(path, now - HOUR_SECS).ok()?;
    let meta = codex::head(&head);
    let read = codex_tail(&tail, tail_start, now);
    let (recent, cut) = recent_part(&tail, tail_start);
    let id = meta.id.unwrap_or_else(|| file_stem(path));
    Some(ActiveSession {
        source: "codex".into(),
        account: String::new(),
        title: codex::thread_name(&id)
            .or(meta.prompt)
            .unwrap_or_else(|| "Untitled session".into()),
        id,
        project: project_name(meta.cwd.as_deref()),
        model: read.state.model.or(meta.model).unwrap_or_default(),
        started_at: meta.started.unwrap_or(last_at),
        last_at,
        hour_tokens: read.hour_tokens,
        context_tokens: read.context_tokens,
        speed: Speed::of(&read.turns, read.burn_tokens),
        leaks: leaks::codex(recent, cut),
        agents: agents::Agents {
            parent_id: agents::codex_parent(&head),
            ..Default::default()
        },
    })
}
