//! Settings for Claude Code folders: extra folders to read, folders to hide,
//! and a name for each. Kept in `<config>/tokai/claude-accounts.json`.
//! Folders are written as shown (`~/.claude-work`), so the file reads plainly.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::homes;
use crate::providers::paths;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ClaudeFolders {
    /// Folders the scan does not find (outside the home folder, another name).
    pub extra: Vec<String>,
    pub hidden: Vec<String>,
    /// Folder -> the name the panel shows for its account.
    pub names: BTreeMap<String, String>,
}

/// One folder as Settings lists it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FolderRow {
    /// The folder with the home folder shown as `~`: the key in `ClaudeFolders`.
    pub path: String,
    pub label: String,
    /// The user's own name for it, if any.
    pub name: String,
    pub hidden: bool,
    pub added: bool,
    pub is_default: bool,
    /// Signed in to the same account as this other folder (its label).
    pub same_as: Option<String>,
}

fn file() -> Option<PathBuf> {
    paths::config().map(|d| d.join("tokai").join("claude-accounts.json"))
}

pub(crate) fn load() -> ClaudeFolders {
    file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<ClaudeFolders>(&raw).ok())
        .map(|prefs| sanitized(&prefs))
        .unwrap_or_default()
}

/// Saves the settings and returns the folders as Settings lists them.
pub(crate) fn save(prefs: &ClaudeFolders) -> Result<Vec<FolderRow>, String> {
    let prefs = sanitized(prefs);
    let path = file().ok_or("no config folder for Tokai's settings")?;
    let body = serde_json::to_vec_pretty(&prefs).map_err(|e| e.to_string())?;
    paths::write_private(&path, &body)?;
    homes::forget_scan();
    Ok(rows())
}

pub(crate) fn rows() -> Vec<FolderRow> {
    let prefs = load();
    let all = homes::all();
    all.iter()
        .map(|home| {
            let path = paths::shown(&home.dir);
            FolderRow {
                name: prefs.names.get(&path).cloned().unwrap_or_default(),
                label: home.label.clone(),
                hidden: home.hidden,
                added: home.added,
                is_default: home.is_default(),
                same_as: (home.account != home.key)
                    .then(|| all.iter().find(|h| h.key == home.account))
                    .flatten()
                    .map(|h| h.label.clone()),
                path,
            }
        })
        .collect()
}

/// Trimmed, shown as `~`, without duplicates or empty names.
fn sanitized(prefs: &ClaudeFolders) -> ClaudeFolders {
    let tidy = |typed: &String| paths::expand(typed).map(|p| paths::shown(&p));
    let mut extra: Vec<String> = prefs.extra.iter().filter_map(tidy).collect();
    extra.sort();
    extra.dedup();
    let mut hidden: Vec<String> = prefs.hidden.iter().filter_map(tidy).collect();
    hidden.sort();
    hidden.dedup();
    let names = prefs
        .names
        .iter()
        .filter_map(|(path, name)| {
            let name = name.trim();
            Some((tidy(path)?, name.chars().take(24).collect::<String>()))
                .filter(|(_, n)| !n.is_empty())
        })
        .collect();
    ClaudeFolders {
        extra,
        hidden,
        names,
    }
}
