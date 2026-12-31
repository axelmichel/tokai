//! Checkup: Claude Code and Codex settings judged against Token Furnace's
//! targets (`core/analyze/config-checks.ts`), and the opt-in repairs behind
//! Auto Fix (`repair.rs`).
//!
//! Reading never changes a file. Only `fix`, called by an explicit Auto Fix
//! click, writes, and it backs each changed file up first. Sign-ins are never
//! read or written here: only `settings.json`, `config.toml` and `MEMORY.md`.

mod judge;
mod plan;
mod repair;

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Serialize;

pub(crate) use repair::Applied;

/// Context sizes worth compacting at (the same targets as Active agents).
const CLAUDE_CONTEXT: i64 = 400_000;
const CODEX_CONTEXT: i64 = 300_000;
/// Most concurrent subagents worth running: each one is a full model loop.
const SUBAGENT_CAP: i64 = 3;
/// 1 stops subagents from spawning subagents.
const SUBAGENT_DEPTH: i64 = 1;
const TOOL_CONCURRENCY: i64 = 4;
/// Claude Code loads only this many lines of a `MEMORY.md` index.
const MEMORY_INDEX_LINES: usize = 200;
const LOW_EFFORTS: &[&str] = &["low", "medium", "minimal", "none"];
const CLAUDE_ENV: &[&str] = &[
    "CLAUDE_CODE_AUTO_COMPACT_WINDOW",
    "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS",
    "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY",
];

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Check {
    pub id: String,
    pub tool: &'static str,
    pub name: String,
    pub value: String,
    pub target: String,
    pub ok: bool,
    /// What was found and where, and what to set.
    pub detail: String,
    /// The Auto Fix repair that sets this, if any.
    pub repair: Option<String>,
    /// The file this check read, with the home folder shown as `~`, for fix prompts.
    pub file: String,
    /// Claude Code: the config folder's key ("" for the default, left out).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// Claude Code with several folders: which one this is.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account_label: String,
}

/// A settings file that could not be read; its tool's checks are skipped.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadError {
    /// Whose file it is: the panel leaves it out with the tool (#185).
    pub tool: &'static str,
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Checkup {
    pub checks: Vec<Check>,
    /// Repairs that would change a file now: the Auto Fix checklist.
    pub repairs: Vec<repair::Repair>,
    pub errors: Vec<ReadError>,
}

/// A tool's config file and its text (`None` when the file does not exist yet).
struct ConfigFile {
    path: PathBuf,
    text: Option<String>,
}

/// One Claude Code config folder: its `settings.json` and memory indexes.
struct ClaudeFolder {
    /// "" for the default folder, else its key: the suffix of its check and repair ids.
    key: String,
    label: String,
    file: ConfigFile,
    /// `MEMORY.md` indexes: shown path and line count.
    memory: Vec<(String, usize)>,
}

/// Everything the checks read, gathered once, so tests need no disk.
#[derive(Default)]
struct Inputs {
    /// Every Claude Code folder that exists and is not hidden.
    claude: Vec<ClaudeFolder>,
    codex: Option<ConfigFile>,
    /// The Claude Code variables of this process's environment.
    env: HashMap<String, String>,
}

/// `claude-context` for the default folder, `claude-context@<key>` for the others.
fn folder_id(id: &str, key: &str) -> String {
    if key.is_empty() {
        id.into()
    } else {
        format!("{id}@{key}")
    }
}

/// Every Claude Code folder's checks, each named after its folder.
fn claude_checks(inputs: &Inputs, errors: &mut Vec<ReadError>) -> Vec<Check> {
    let many = inputs.claude.len() > 1;
    let mut checks = Vec::new();
    for folder in &inputs.claude {
        let found = judge::folder_checks(folder, &inputs.env, errors);
        checks.extend(tagged(found, folder, many));
    }
    checks
}

/// A folder's checks name it, so two folders' rows and repairs never collide.
fn tagged(mut checks: Vec<Check>, folder: &ClaudeFolder, many: bool) -> Vec<Check> {
    for check in &mut checks {
        check.id = folder_id(&check.id, &folder.key);
        check.repair = check.repair.take().map(|r| folder_id(&r, &folder.key));
        check.account.clone_from(&folder.key);
        if many {
            check.account_label.clone_from(&folder.label);
        }
    }
    checks
}

pub(crate) fn collect() -> Checkup {
    let inputs = read_inputs();
    let mut errors = Vec::new();
    let mut checks = claude_checks(&inputs, &mut errors);
    checks.extend(judge::codex_checks(&inputs, &mut errors));
    Checkup {
        checks,
        repairs: plan::pending(&inputs),
        errors,
    }
}

/// Applies the selected repairs (backups first) and returns what changed.
/// Either every file changes or none does; the error says which it was.
pub(crate) fn fix(ids: &[String]) -> Result<Applied, String> {
    let inputs = read_inputs();
    let changes = plan::plan(&inputs, ids).map_err(|e| format!("{e}. Nothing was changed."))?;
    repair::apply(&changes)
}

/// A path with the home folder shown as `~`.
fn shown_path(path: &std::path::Path) -> String {
    crate::providers::paths::shown(path)
}

// --- Reading ---------------------------------------------------------------

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn codex_dir() -> Option<PathBuf> {
    env_dir("CODEX_HOME")
        .or_else(|| Some(crate::providers::paths::home().ok()?.join(".codex")))
        .filter(|dir| dir.is_dir())
}

fn config_file(path: PathBuf) -> ConfigFile {
    ConfigFile {
        text: std::fs::read_to_string(&path).ok(),
        path,
    }
}

/// The `MEMORY.md` index of every project in a Claude Code folder.
fn memory_of(dir: &std::path::Path) -> Vec<(String, usize)> {
    std::fs::read_dir(dir.join("projects"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|project| {
            let path = project.path().join("memory").join("MEMORY.md");
            let text = std::fs::read_to_string(&path).ok()?;
            Some((path.to_string_lossy().into_owned(), text.lines().count()))
        })
        .collect()
}

fn read_inputs() -> Inputs {
    let claude = crate::providers::claude::homes::shown()
        .into_iter()
        .filter(|home| home.dir.is_dir())
        .map(|home| ClaudeFolder {
            file: config_file(home.settings_file()),
            memory: memory_of(&home.dir),
            key: home.key,
            label: home.label,
        })
        .collect();
    Inputs {
        claude,
        codex: codex_dir().map(|dir| config_file(dir.join("config.toml"))),
        env: CLAUDE_ENV
            .iter()
            .filter_map(|key| Some((key.to_string(), std::env::var(key).ok()?)))
            .collect(),
    }
}

#[cfg(test)]
mod tests;
