//! Which sessions are subagents of which, for the Active agents rows. Ported
//! from Token Furnace (`services/session-agents.ts`, PRD-033).
//!
//! Claude Code keeps a session's workers in `<session>/subagents/agent-*.jsonl`,
//! each with a `.meta.json` that names it; they never get a row of their own.
//! Codex writes each worker as its own session whose `session_meta` names the
//! parent thread, so a child keeps its row and its parent row lists it.
//! Only names, models and times leave here.

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use super::claude;
use super::sessions::{short_title, ActiveSession};
use super::tail::{has, lines, modified, read_tail, PROBE_BYTES};

/// Claude workers probed per session, newest first; the rest are only counted.
const PROBED: usize = 12;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Agents {
    /// Codex: the thread that spawned this session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// Newest workers first.
    pub subagents: Vec<Subagent>,
    /// Every worker found, including the ones not probed.
    pub subagent_count: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Subagent {
    pub id: String,
    pub name: String,
    /// Empty when the worker has not answered yet.
    pub model: String,
    /// Last event, unix seconds.
    pub last_at: i64,
}

/// The workers of the Claude session whose transcript is `transcript`.
pub(super) fn claude(transcript: &Path) -> Agents {
    let Ok(entries) = fs::read_dir(transcript.with_extension("").join("subagents")) else {
        return Agents::default();
    };
    let mut files: Vec<(i64, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .map(|e| (modified(&e).unwrap_or(0), e.path()))
        .collect();
    files.sort_by_key(|f| Reverse(f.0));
    Agents {
        parent_id: None,
        subagent_count: files.len() as u32,
        subagents: files
            .into_iter()
            .take(PROBED)
            .map(|(at, path)| claude_worker(&path, at))
            .collect(),
    }
}

fn claude_worker(path: &Path, file_time: i64) -> Subagent {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let id = stem.strip_prefix("agent-").unwrap_or(&stem).to_string();
    let meta: Value = fs::read(path.with_extension("meta.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or(Value::Null);
    let text = |key: &str| {
        meta.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
    };
    // The newest reply names the model the worker really ran.
    let newest = read_tail(path, PROBE_BYTES).ok().and_then(|(tail, start)| {
        lines(&tail, start > 0)
            .rev()
            .filter(|raw| has(raw, b"\"usage\""))
            .find_map(|raw| claude::parse(raw, 0))
    });
    let (last_at, model) = match newest {
        Some((_, at, model, _)) => (at, model),
        None => (
            file_time,
            text("model")
                .filter(|m| *m != "inherit")
                .unwrap_or_default()
                .to_string(),
        ),
    };
    Subagent {
        name: short_title(
            text("name")
                .or(text("description"))
                .or(text("agentType"))
                .unwrap_or(&id),
        ),
        id,
        model,
        last_at,
    }
}

/// The parent thread a Codex session log names in its first line, if it is a worker.
pub(super) fn codex_parent(head: &[u8]) -> Option<String> {
    let first: Value = serde_json::from_slice(lines(head, false).next()?).ok()?;
    first
        .pointer("/payload/source/subagent/thread_spawn/parent_thread_id")?
        .as_str()
        .map(str::to_string)
}

/// List each Codex worker on its parent's row, when the parent is active too.
pub(super) fn link(sessions: &mut [ActiveSession]) {
    let children: Vec<(String, Subagent)> = sessions
        .iter()
        .filter(|s| s.source == "codex")
        .filter_map(|s| {
            let worker = Subagent {
                id: s.id.clone(),
                name: s.title.clone(),
                model: s.model.clone(),
                last_at: s.last_at,
            };
            Some((s.agents.parent_id.clone()?, worker))
        })
        .collect();
    for (parent, worker) in children {
        if let Some(row) = sessions
            .iter_mut()
            .find(|s| s.source == "codex" && s.id == parent)
        {
            row.agents.subagent_count += 1;
            row.agents.subagents.push(worker);
        }
    }
    for row in sessions.iter_mut() {
        row.agents.subagents.sort_by_key(|w| Reverse(w.last_at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_workers_come_from_the_subagents_folder() {
        let dir = std::env::temp_dir().join(format!("tokai-agents-{}", std::process::id()));
        let workers = dir.join("abc").join("subagents");
        fs::create_dir_all(&workers).unwrap();
        let transcript = dir.join("abc.jsonl");
        fs::write(&transcript, "").unwrap();
        fs::write(
            workers.join("agent-a1.jsonl"),
            r#"{"timestamp":"2026-12-08T10:00:00Z","message":{"id":"m1","model":"claude-sonnet-5-5","usage":{"input_tokens":5}}}
"#,
        )
        .unwrap();
        fs::write(
            workers.join("agent-a1.meta.json"),
            r#"{"agentType":"fork","name":"post-normal","model":"inherit"}"#,
        )
        .unwrap();
        fs::write(workers.join("agent-b2.jsonl"), "").unwrap();
        fs::write(
            workers.join("agent-b2.meta.json"),
            r#"{"description":"Scan the logs","model":"haiku"}"#,
        )
        .unwrap();

        let agents = claude(&transcript);
        assert_eq!(agents.subagent_count, 2);
        let a1 = agents.subagents.iter().find(|w| w.id == "a1").unwrap();
        assert_eq!(a1.name, "post-normal");
        assert_eq!(a1.model, "claude-sonnet-5-5");
        assert_eq!(a1.last_at, 1_796_724_000);
        // No reply yet: the meta model stands in, and "inherit" is not a model.
        let b2 = agents.subagents.iter().find(|w| w.id == "b2").unwrap();
        assert_eq!(
            (b2.name.as_str(), b2.model.as_str()),
            ("Scan the logs", "haiku")
        );
        assert_eq!(claude(&dir.join("none.jsonl")), Agents::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn codex_workers_are_listed_on_their_parent() {
        let head = br#"{"type":"session_meta","payload":{"id":"child","source":{"subagent":{"thread_spawn":{"parent_thread_id":"root","depth":1}}}}}
"#;
        assert_eq!(codex_parent(head).as_deref(), Some("root"));
        assert_eq!(
            codex_parent(br#"{"type":"session_meta","payload":{"id":"root","source":"cli"}}"#),
            None
        );

        let row = |id: &str, parent: Option<&str>, last_at: i64| ActiveSession {
            source: "codex".into(),
            account: String::new(),
            id: id.into(),
            title: format!("{id} title"),
            project: String::new(),
            model: "gpt-6.2".into(),
            started_at: 0,
            last_at,
            hour_tokens: 0,
            context_tokens: 0,
            speed: Default::default(),
            leaks: Default::default(),
            agents: Agents {
                parent_id: parent.map(str::to_string),
                ..Default::default()
            },
        };
        let mut rows = vec![
            row("root", None, 10),
            row("c1", Some("root"), 20),
            row("c2", Some("root"), 30),
            row("orphan", Some("gone"), 5),
        ];
        link(&mut rows);
        let root = &rows[0].agents;
        assert_eq!(root.subagent_count, 2);
        assert_eq!(root.subagents[0].id, "c2");
        assert_eq!(root.subagents[0].name, "c2 title");
        assert_eq!(rows[3].agents.subagent_count, 0);
    }
}
