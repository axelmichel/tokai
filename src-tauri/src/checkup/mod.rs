//! Checkup: Claude Code and Codex settings judged against Token Furnace's
//! targets (`core/analyze/config-checks.ts`), and the opt-in repairs behind
//! Auto Fix (`repair.rs`).
//!
//! Reading never changes a file. Only `fix`, called by an explicit Auto Fix
//! click, writes, and it backs each changed file up first. Sign-ins are never
//! read or written here: only `settings.json`, `config.toml` and `MEMORY.md`.

mod judge;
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

#[derive(Debug, Serialize)]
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
    pub repair: Option<&'static str>,
    /// The file this check read, with the home folder shown as `~`, for fix prompts.
    pub file: String,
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

/// Everything the checks read, gathered once, so tests need no disk.
#[derive(Default)]
struct Inputs {
    claude: Option<ConfigFile>,
    codex: Option<ConfigFile>,
    /// The Claude Code variables of this process's environment.
    env: HashMap<String, String>,
    /// `MEMORY.md` indexes: shown path and line count.
    memory: Vec<(String, usize)>,
}

pub(crate) fn collect() -> Checkup {
    let inputs = read_inputs();
    let mut errors = Vec::new();
    let mut checks = judge::claude_checks(&inputs, &mut errors);
    checks.extend(judge::codex_checks(&inputs, &mut errors));
    Checkup {
        checks,
        repairs: repair::pending(&inputs),
        errors,
    }
}

/// Applies the selected repairs (backups first) and returns what changed.
/// Either every file changes or none does; the error says which it was.
pub(crate) fn fix(ids: &[String]) -> Result<Applied, String> {
    let inputs = read_inputs();
    let changes = repair::plan(&inputs, ids).map_err(|e| format!("{e}. Nothing was changed."))?;
    repair::apply(&changes)
}

/// A path with the home folder shown as `~`.
fn shown_path(path: &std::path::Path) -> String {
    let home = crate::providers::paths::home().ok();
    match home.as_deref().and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) => std::path::Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

// --- Reading ---------------------------------------------------------------

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn claude_dir() -> Option<PathBuf> {
    if let Some(dir) = env_dir("CLAUDE_CONFIG_DIR") {
        return Some(dir);
    }
    let home = crate::providers::paths::home().ok()?;
    [home.join(".claude"), home.join(".config").join("claude")]
        .into_iter()
        .find(|dir| dir.is_dir())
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

fn read_inputs() -> Inputs {
    let claude = claude_dir();
    let memory = claude
        .as_ref()
        .and_then(|dir| std::fs::read_dir(dir.join("projects")).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|project| {
            let path = project.path().join("memory").join("MEMORY.md");
            let text = std::fs::read_to_string(&path).ok()?;
            Some((path.to_string_lossy().into_owned(), text.lines().count()))
        })
        .collect();
    Inputs {
        claude: claude.map(|dir| config_file(dir.join("settings.json"))),
        codex: codex_dir().map(|dir| config_file(dir.join("config.toml"))),
        env: CLAUDE_ENV
            .iter()
            .filter_map(|key| Some((key.to_string(), std::env::var(key).ok()?)))
            .collect(),
        memory,
    }
}

#[cfg(test)]
mod tests;
