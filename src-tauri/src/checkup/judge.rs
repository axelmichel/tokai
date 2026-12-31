//! Each setting judged against its target, from `Inputs` only (no disk).

use std::collections::HashMap;

use serde_json::Value;
use toml_edit::DocumentMut;

use super::{
    Check, ClaudeFolder, Inputs, ReadError, CLAUDE_CONTEXT, CODEX_CONTEXT, LOW_EFFORTS,
    MEMORY_INDEX_LINES, SUBAGENT_CAP, SUBAGENT_DEPTH, TOOL_CONCURRENCY,
};

struct Rule {
    id: &'static str,
    tool: &'static str,
    name: &'static str,
    key: &'static str,
}

/// A number that should be at most `limit`: unset or over it fails.
fn at_most(rule: &Rule, found: Option<(String, &str)>, limit: i64) -> Check {
    let n = found
        .as_ref()
        .and_then(|(v, _)| v.trim().parse::<i64>().ok());
    let ok = n.is_some_and(|n| (0..=limit).contains(&n));
    let detail = match &found {
        None => format!("{} is unset: set it to at most {limit}.", rule.key),
        Some((v, from)) if ok => format!("{} is {v} (from {from}): ok.", rule.key),
        Some((v, from)) => format!("{} is {v} (from {from}): use {limit}.", rule.key),
    };
    check(
        rule,
        found.map_or("unset".into(), |(v, _)| v),
        format!("at most {limit}"),
        ok,
        detail,
    )
}

fn check(rule: &Rule, value: String, target: String, ok: bool, detail: String) -> Check {
    Check {
        id: rule.id.into(),
        tool: rule.tool,
        name: rule.name.into(),
        value,
        target,
        ok,
        detail,
        repair: Some(rule.id.into()),
        ..Check::default()
    }
}

/// A context limit passes at or below its target: compacting earlier only saves more.
pub(super) fn within_context(n: Option<i64>, target: i64) -> bool {
    n.is_some_and(|n| n > 0 && n <= target)
}

/// Every check of one tool names the settings file it read.
fn with_file(mut checks: Vec<Check>, path: &std::path::Path) -> Vec<Check> {
    let shown = super::shown_path(path);
    for c in &mut checks {
        c.file.clone_from(&shown);
    }
    checks
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A Claude Code variable: `settings.json` `env` wins over the process environment.
fn claude_env(
    settings: &Value,
    env: &HashMap<String, String>,
    key: &str,
) -> Option<(String, &'static str)> {
    settings
        .pointer(&format!("/env/{key}"))
        .and_then(text)
        .map(|v| (v, "settings.json"))
        .or_else(|| env.get(key).map(|v| (v.clone(), "environment")))
}

/// "400k", "1m" or "400000" as tokens; a bare number under 1000 means thousands.
pub(super) fn tokens(text: &str) -> Option<i64> {
    let t = text.trim().to_ascii_lowercase();
    let (num, scale) = match t.chars().last()? {
        'k' => (&t[..t.len() - 1], 1_000.0),
        'm' => (&t[..t.len() - 1], 1_000_000.0),
        _ => (t.as_str(), 1.0),
    };
    let value = num.trim().parse::<f64>().ok()? * scale;
    Some(
        (if value >= 1000.0 {
            value
        } else {
            value * 1000.0
        }) as i64,
    )
}

fn k(n: i64) -> String {
    format!("{}k", n / 1000)
}

/// One Claude Code folder's checks.
pub(super) fn folder_checks(
    folder: &ClaudeFolder,
    process_env: &HashMap<String, String>,
    errors: &mut Vec<ReadError>,
) -> Vec<Check> {
    let file = &folder.file;
    let settings = match file.text.as_deref().map(serde_json::from_str::<Value>) {
        None => Value::Object(serde_json::Map::new()),
        Some(Ok(v)) if v.is_object() => v,
        _ => {
            errors.push(ReadError {
                tool: "claude",
                text: format!(
                    "{}: not a JSON object; Claude Code checks skipped.",
                    file.path.display()
                ),
            });
            return Vec::new();
        }
    };
    let env = |key| claude_env(&settings, process_env, key);
    let rule = |id, name, key| Rule {
        id,
        tool: "claude",
        name,
        key,
    };

    let window = compact_window(&settings, process_env);
    let ok = window.is_some_and(|(n, _, _)| within_context(n, CLAUDE_CONTEXT));
    let detail = match window {
        None => format!("autoCompactWindow is unset: compaction waits for the model window (about 1M on 1M models). Set \"autoCompactWindow\": {CLAUDE_CONTEXT}."),
        Some((n, key, from)) => format!(
            "{key} is {} (from {from}): {}",
            n.map_or("unreadable".into(), k),
            if ok { "ok.".into() } else { format!("use at most {}.", k(CLAUDE_CONTEXT)) }
        ),
    };
    let value = window.map_or("unset (model max)".into(), |(n, _, _)| {
        n.map_or("unreadable".into(), k)
    });
    let mut checks = vec![check(
        &rule("claude-context", "Auto-compact window", "autoCompactWindow"),
        value,
        format!("at most {}", k(CLAUDE_CONTEXT)),
        ok,
        detail,
    )];
    for (id, name, key, limit) in [
        (
            "claude-workers",
            "Concurrent subagents",
            "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS",
            SUBAGENT_CAP,
        ),
        (
            "claude-depth",
            "Subagent nesting depth",
            "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH",
            SUBAGENT_DEPTH,
        ),
        (
            "claude-tools",
            "Parallel tool calls",
            "CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY",
            TOOL_CONCURRENCY,
        ),
    ] {
        checks.push(at_most(&rule(id, name, key), env(key), limit));
    }
    let model = env("CLAUDE_CODE_SUBAGENT_MODEL").filter(|(v, _)| !v.trim().is_empty());
    checks.push(check(
        &rule("claude-model", "Worker model", "CLAUDE_CODE_SUBAGENT_MODEL"),
        model.as_ref().map_or("unset".into(), |(v, _)| v.clone()),
        "pinned".into(),
        model.is_some(),
        match &model {
            Some((v, from)) => format!("CLAUDE_CODE_SUBAGENT_MODEL is {v} (from {from}): ok."),
            None => "CLAUDE_CODE_SUBAGENT_MODEL is unset: subagents inherit the main model. Pin a cheap worker (sonnet).".into(),
        },
    ));
    let mut checks = with_file(checks, &file.path);
    checks.extend(memory_checks(&folder.memory));
    checks
}

/// The compaction window Claude Code uses, in the same order as every other
/// Claude check: `settings.json` `env`, then `autoCompactWindow`, then this
/// process's environment (which may differ from the shell's).
/// Returns (tokens, the key it came from, where).
fn compact_window(
    settings: &Value,
    env: &HashMap<String, String>,
) -> Option<(Option<i64>, &'static str, &'static str)> {
    const KEY: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";
    let saved = claude_env(settings, &HashMap::new(), KEY).map(|(v, from)| (tokens(&v), KEY, from));
    let setting = || {
        settings.get("autoCompactWindow").map(|v| {
            let n = v.as_i64().or_else(|| text(v).and_then(|t| tokens(&t)));
            (n, "autoCompactWindow", "settings.json")
        })
    };
    saved
        .or_else(setting)
        .or_else(|| env.get(KEY).map(|v| (tokens(v), KEY, "environment")))
}

pub(super) fn memory_checks(memory: &[(String, usize)]) -> Vec<Check> {
    let long: Vec<_> = memory
        .iter()
        .filter(|(_, n)| *n > MEMORY_INDEX_LINES)
        .collect();
    let target = format!("at most {MEMORY_INDEX_LINES} lines");
    let mut rows: Vec<Check> = long
        .iter()
        .map(|(path, n)| Check {
            id: format!("claude-memory:{path}"),
            tool: "claude",
            name: "Memory index".into(),
            value: format!("{n} lines"),
            target: target.clone(),
            ok: false,
            detail: format!("{path} has {n} lines: lines after {MEMORY_INDEX_LINES} are not loaded, so those memories are invisible. Shorten it and move detail into topic files."),
            repair: None,
            file: super::shown_path(std::path::Path::new(path)),
            ..Check::default()
        })
        .collect();
    if rows.is_empty() && !memory.is_empty() {
        let longest = memory.iter().map(|(_, n)| *n).max().unwrap_or(0);
        rows.push(Check {
            id: "claude-memory".into(),
            tool: "claude",
            name: "Memory indexes".into(),
            value: format!("{} files, longest {longest} lines", memory.len()),
            target,
            ok: true,
            detail: format!("Every MEMORY.md is within {MEMORY_INDEX_LINES} lines: ok."),
            repair: None,
            ..Check::default()
        });
    }
    rows
}

pub(super) fn codex_checks(inputs: &Inputs, errors: &mut Vec<ReadError>) -> Vec<Check> {
    let Some(file) = &inputs.codex else {
        return Vec::new();
    };
    let doc = match file
        .text
        .as_deref()
        .unwrap_or_default()
        .parse::<DocumentMut>()
    {
        Ok(doc) => doc,
        Err(err) => {
            errors.push(ReadError {
                tool: "codex",
                text: format!(
                    "{}: {}; Codex checks skipped.",
                    file.path.display(),
                    err.to_string().lines().next().unwrap_or("invalid TOML")
                ),
            });
            return Vec::new();
        }
    };
    let agents = |key: &str| {
        let item = doc.get("agents")?.get(key)?;
        item.as_integer()
            .map(|n| n.to_string())
            .or_else(|| item.as_str().map(str::to_string))
    };
    let rule = |id, name, key| Rule {
        id,
        tool: "codex",
        name,
        key,
    };
    let mut checks = Vec::new();
    for (id, name, key, limit) in [
        (
            "codex-workers",
            "Concurrent subagents",
            "agents.max_concurrent_threads_per_session",
            SUBAGENT_CAP,
        ),
        (
            "codex-depth",
            "Agent nesting depth",
            "agents.max_depth",
            SUBAGENT_DEPTH,
        ),
    ] {
        let found = agents(&key["agents.".len()..]).map(|v| (v, "config.toml"));
        checks.push(at_most(&rule(id, name, key), found, limit));
    }
    let effort = agents("default_subagent_reasoning_effort");
    let ok = effort.as_deref().is_some_and(|e| LOW_EFFORTS.contains(&e));
    let shown = effort.unwrap_or_else(|| "unset".into());
    checks.push(check(
        &rule("codex-effort", "Worker reasoning", "agents.default_subagent_reasoning_effort"),
        shown.clone(),
        "low or medium".into(),
        ok,
        if ok {
            format!("agents.default_subagent_reasoning_effort is {shown}: ok.")
        } else {
            format!("agents.default_subagent_reasoning_effort is {shown}: set low or medium so workers do not inherit a costly effort.")
        },
    ));
    let compact = doc
        .get("model_auto_compact_token_limit")
        .and_then(toml_edit::Item::as_integer);
    let ok = within_context(compact, CODEX_CONTEXT);
    let shown = compact.map_or("unset".into(), k);
    checks.push(check(
        &rule(
            "codex-context",
            "Auto-compact limit",
            "model_auto_compact_token_limit",
        ),
        shown.clone(),
        format!("at most {}", k(CODEX_CONTEXT)),
        ok,
        format!(
            "model_auto_compact_token_limit is {shown}: {}",
            if ok {
                "ok.".into()
            } else {
                format!("set at most {CODEX_CONTEXT}.")
            }
        ),
    ));
    with_file(checks, &file.path)
}
