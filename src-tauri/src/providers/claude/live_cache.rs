//! Claude's last live usage reading on disk, one file per config folder, so a
//! restart or a 429 shows it instead of Claude Code's older cache.

use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::Value;

use super::homes::ClaudeHome;

/// The last live usage body, kept on disk so a restart or a 429 shows that
/// instead of Claude Code's older cache. Percentages only; no tokens.
#[derive(serde::Serialize, Deserialize, Default)]
pub(super) struct LiveCache {
    /// The cache file's name; one file per config folder.
    #[serde(skip)]
    pub file: String,
    pub account: String,
    pub fetched_ms: u64,
    pub backoff_until_ms: u64,
    pub usage: Option<Value>,
    /// Last good `cedar_ember` (reset grants) object, and when it was last asked for.
    #[serde(default)]
    pub grants: Option<Value>,
    #[serde(default)]
    pub grants_attempt_ms: u64,
}

/// `claude-usage.json` for the default folder, `claude-usage-<key>.json` for the others.
pub(super) fn cache_file(home: &ClaudeHome) -> String {
    match home.is_default() {
        true => "claude-usage.json".into(),
        false => format!("claude-usage-{}.json", home.key),
    }
}

fn live_cache_path(file: &str) -> Option<PathBuf> {
    Some(crate::providers::paths::tokai_cache()?.join(file))
}

pub(super) fn load_live_cache(file: &str, account: &str) -> LiveCache {
    let mut cache = live_cache_path(file)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<LiveCache>(&raw).ok())
        .filter(|c| c.account == account)
        .unwrap_or_else(|| LiveCache {
            account: account.to_string(),
            ..Default::default()
        });
    cache.file = file.to_string();
    cache
}

pub(super) fn save_live_cache(cache: &LiveCache) {
    let Some(path) = live_cache_path(&cache.file) else {
        return;
    };
    let Some(dir) = path.parent() else { return };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let tmp = dir.join(format!(".{}.tmp", cache.file));
    let Ok(body) = serde_json::to_vec(cache) else {
        return;
    };
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}
