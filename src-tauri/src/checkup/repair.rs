//! Auto Fix: Token Furnace's `runFixConfig`, for the repairs the user ticks.
//!
//! `plan` (in `plan.rs`) works on text only and writes nothing. `apply` copies every file it
//! will change to `<file>.tokai-backup` (`.1`, `.2`, … when taken) before it
//! writes any of them. Existing lower caps and a pinned model stay as they are.
//! JSON keeps its key order; TOML keeps its comments and layout.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value};
use toml_edit::{DocumentMut, Item};

use super::{
    CLAUDE_CONTEXT, CODEX_CONTEXT, LOW_EFFORTS, SUBAGENT_CAP, SUBAGENT_DEPTH, TOOL_CONCURRENCY,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Repair {
    pub id: String,
    pub tool: &'static str,
    pub label: String,
    pub detail: &'static str,
    /// Claude Code with several folders: which one this repair writes.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account_label: String,
}

const KEEP_LOWER: &str = "An existing lower limit stays.";
const DEPTH_NOTE: &str =
    "Some versions reject this setting or stop spawning subagents; check after an upgrade.";

pub(super) fn repairs() -> [Repair; 9] {
    let r = |id: &str, tool, label: String, detail| Repair {
        id: id.into(),
        tool,
        label,
        detail,
        account_label: String::new(),
    };
    [
        r("claude-context", "claude", format!("Context limit: {}k tokens", CLAUDE_CONTEXT / 1000), "Sets autoCompactWindow, and the saved CLAUDE_CODE_AUTO_COMPACT_WINDOW if there is one."),
        r("claude-workers", "claude", format!("Concurrent subagents: at most {SUBAGENT_CAP}"), KEEP_LOWER),
        r("claude-tools", "claude", format!("Parallel tool calls: at most {TOOL_CONCURRENCY}"), KEEP_LOWER),
        r("claude-model", "claude", "Worker model: sonnet if unset".into(), "A pinned model stays."),
        r("claude-depth", "claude", format!("Subagent nesting depth: at most {SUBAGENT_DEPTH}"), DEPTH_NOTE),
        r("codex-context", "codex", format!("Context limit: {}k tokens", CODEX_CONTEXT / 1000), "Sets model_auto_compact_token_limit."),
        r("codex-workers", "codex", format!("Concurrent subagents: at most {SUBAGENT_CAP}"), KEEP_LOWER),
        r("codex-effort", "codex", "Worker reasoning: medium or lower".into(), "An existing lower effort stays."),
        r("codex-depth", "codex", format!("Agent nesting depth: at most {SUBAGENT_DEPTH}"), DEPTH_NOTE),
    ]
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub path: PathBuf,
    pub before: Option<String>,
    pub after: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Applied {
    pub backups: Vec<String>,
    pub updated: Vec<String>,
}

/// A whole number from 0 to `cap`, as a number or a numeric string.
fn within_cap(v: Option<&Value>, cap: i64) -> bool {
    let n = match v {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    };
    n.is_some_and(|n| (0..=cap).contains(&n))
}

/// The new `settings.json`, or `None` when nothing changes.
pub(super) fn claude(
    text: Option<&str>,
    on: &dyn Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    let mut root: Map<String, Value> = match text {
        None => Map::new(),
        Some(t) => match serde_json::from_str(t) {
            Ok(Value::Object(map)) => map,
            _ => return Err("expected a JSON object".into()),
        },
    };
    let original = root.clone();
    let had_env = root.contains_key("env");
    // The window Claude Code uses: the saved variable, else the setting. A lower one stays.
    let window = root
        .get("env")
        .and_then(|e| e.get("CLAUDE_CODE_AUTO_COMPACT_WINDOW"))
        .or_else(|| root.get("autoCompactWindow"))
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(super::judge::tokens))
        });
    let fix_context = on("claude-context") && !super::judge::within_context(window, CLAUDE_CONTEXT);
    let Value::Object(env) = root
        .entry("env")
        .or_insert_with(|| Value::Object(Map::new()))
    else {
        return Err("env is not an object".into());
    };
    if fix_context && env.contains_key("CLAUDE_CODE_AUTO_COMPACT_WINDOW") {
        env.insert(
            "CLAUDE_CODE_AUTO_COMPACT_WINDOW".into(),
            CLAUDE_CONTEXT.to_string().into(),
        );
    }
    for (id, key, cap) in [
        (
            "claude-workers",
            "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS",
            SUBAGENT_CAP,
        ),
        (
            "claude-tools",
            "CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY",
            TOOL_CONCURRENCY,
        ),
        (
            "claude-depth",
            "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH",
            SUBAGENT_DEPTH,
        ),
    ] {
        if on(id) && !within_cap(env.get(key), cap) {
            env.insert(key.into(), cap.to_string().into());
        }
    }
    let model = env
        .get("CLAUDE_CODE_SUBAGENT_MODEL")
        .and_then(Value::as_str);
    if on("claude-model") && model.is_none_or(|m| m.trim().is_empty()) {
        env.insert("CLAUDE_CODE_SUBAGENT_MODEL".into(), "sonnet".into());
    }
    if !had_env && env.is_empty() {
        root.remove("env");
    }
    if fix_context {
        root.insert("autoCompactWindow".into(), CLAUDE_CONTEXT.into());
    }
    if root == original {
        return Ok(None);
    }
    serde_json::to_string_pretty(&Value::Object(root))
        .map(|s| Some(s + "\n"))
        .map_err(|e| e.to_string())
}

/// Sets `table[key]`, keeping the comment that sat on the old value.
fn set(table: &mut Item, key: &str, value: toml_edit::Value) {
    let mut value = value;
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        *value.decor_mut() = old.decor().clone();
    }
    table[key] = Item::Value(value);
}

/// The new `config.toml`, or `None` when nothing changes.
pub(super) fn codex(
    text: Option<&str>,
    on: &dyn Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    let before = text.unwrap_or_default();
    let mut doc: DocumentMut = before
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    if doc.get("agents").is_some_and(|a| !a.is_table_like()) {
        return Err("agents is not a table".into());
    }
    let limit = doc
        .get("model_auto_compact_token_limit")
        .and_then(Item::as_integer);
    if on("codex-context") && !super::judge::within_context(limit, CODEX_CONTEXT) {
        set(
            doc.as_item_mut(),
            "model_auto_compact_token_limit",
            CODEX_CONTEXT.into(),
        );
    }
    let agent = |doc: &DocumentMut, key: &str| -> Option<Value> {
        let item = doc.get("agents")?.get(key)?;
        item.as_integer()
            .map(Value::from)
            .or_else(|| item.as_str().map(Value::from))
    };
    for (id, key, cap) in [
        (
            "codex-workers",
            "max_concurrent_threads_per_session",
            SUBAGENT_CAP,
        ),
        ("codex-depth", "max_depth", SUBAGENT_DEPTH),
    ] {
        if on(id) && !within_cap(agent(&doc, key).as_ref(), cap) {
            set(
                doc.entry("agents").or_insert(toml_edit::table()),
                key,
                cap.into(),
            );
        }
    }
    let effort = agent(&doc, "default_subagent_reasoning_effort");
    if on("codex-effort")
        && !effort
            .as_ref()
            .and_then(Value::as_str)
            .is_some_and(|e| LOW_EFFORTS.contains(&e))
    {
        set(
            doc.entry("agents").or_insert(toml_edit::table()),
            "default_subagent_reasoning_effort",
            "medium".into(),
        );
    }
    let after = doc.to_string();
    Ok((after != before).then_some(after))
}

/// The first free `<file>.tokai-backup[.n]`.
fn backup_path(path: &Path) -> PathBuf {
    let base = format!("{}.tokai-backup", path.display());
    (0..)
        .map(|i| {
            PathBuf::from(if i == 0 {
                base.clone()
            } else {
                format!("{base}.{i}")
            })
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| PathBuf::from(base))
}

/// Backs up every existing file first, then writes them all. Either every
/// file changes or none does: a write that fails puts back the files already
/// written, and the error says whether that worked.
pub(super) fn apply(changes: &[Change]) -> Result<Applied, String> {
    let mut applied = Applied {
        backups: Vec::new(),
        updated: Vec::new(),
    };
    for change in changes {
        let Some(before) = &change.before else {
            continue;
        };
        let backup = backup_path(&change.path);
        write_new(&backup, before)
            .map_err(|e| format!("backup {}: {e}. Nothing was changed.", backup.display()))?;
        applied.backups.push(backup.display().to_string());
    }
    for (n, change) in changes.iter().enumerate() {
        if let Err(e) = write(change) {
            let failed = format!("{}: {e}", change.path.display());
            let stuck: Vec<String> = changes[..n].iter().filter_map(|c| undo(c).err()).collect();
            return Err(if stuck.is_empty() {
                format!("{failed}. Nothing was changed.")
            } else {
                format!(
                    "{failed}. Could not put back {}: copy its .tokai-backup over it.",
                    stuck.join(", ")
                )
            });
        }
        applied.updated.push(change.path.display().to_string());
    }
    Ok(applied)
}

fn write(change: &Change) -> std::io::Result<()> {
    if let Some(dir) = change.path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // fs::write follows a symlinked dotfile instead of replacing the link.
    std::fs::write(&change.path, &change.after)
}

/// Put a written file back as it was (a file Auto Fix created is removed).
fn undo(change: &Change) -> Result<(), String> {
    match &change.before {
        Some(before) => std::fs::write(&change.path, before),
        None => std::fs::remove_file(&change.path),
    }
    .map_err(|_| change.path.display().to_string())
}

/// A new file only the user can read (settings can hold tokens in `env`).
fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}
