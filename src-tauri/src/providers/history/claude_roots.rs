//! Claude Code transcript folders, one or more per config folder (account),
//! and the per-folder token totals the history index keeps.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::Totals;
use crate::providers::claude::homes::{self, ClaudeHome};

/// A transcript folder and whose tokens it holds.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Root {
    pub dir: PathBuf,
    /// The config folder's key: what the index keeps totals under.
    pub folder: String,
    /// The account the tokens count for (see `homes::ClaudeHome::account`).
    pub account: String,
}

/// Where Claude Code keeps transcripts: every shown config folder's
/// `projects`, and the XDG-style `~/.config/claude` newer versions use.
pub(super) fn roots() -> Vec<Root> {
    let home = crate::providers::paths::home().ok();
    let config = crate::providers::paths::config();
    roots_of(&homes::shown(), home.as_deref(), config.as_deref())
}

fn roots_of(homes: &[ClaudeHome], home: Option<&Path>, config: Option<&Path>) -> Vec<Root> {
    // The same folder can arrive by two routes (CLAUDE_CONFIG_DIR and XDG).
    let mut seen = std::collections::HashSet::new();
    homes
        .iter()
        .flat_map(|h| {
            h.roots_in(home, config)
                .into_iter()
                .map(move |dir| (h, dir))
        })
        .filter(|(_, dir)| dir.is_dir())
        .filter(|(_, dir)| seen.insert(std::fs::canonicalize(dir).unwrap_or_else(|_| dir.clone())))
        .map(|(h, dir)| Root {
            dir,
            folder: h.key.clone(),
            account: h.account.clone(),
        })
        .collect()
}

/// The account a transcript's tokens count for ("" for the default).
pub(super) fn account_of(path: &Path, roots: &[Root]) -> String {
    roots
        .iter()
        .find(|r| path.starts_with(&r.dir))
        .map(|r| r.account.clone())
        .unwrap_or_default()
}

pub(super) type BucketMap = HashMap<(i64, String), super::HourBucket>;

pub(super) fn totals_of(
    totals: &HashMap<String, BucketMap>,
    since: i64,
) -> HashMap<String, Totals> {
    totals
        .iter()
        .map(|(folder, map)| (folder.clone(), Totals::from_map(map.clone(), since)))
        .collect()
}

/// Every folder's buckets, each named after the account it counts for.
pub(super) fn tagged(totals: HashMap<String, Totals>, roots: &[Root]) -> Vec<super::HourBucket> {
    let mut buckets = Vec::new();
    for (folder, t) in totals {
        let Some(root) = roots.iter().find(|r| r.folder == folder) else {
            continue;
        };
        buckets.extend(t.buckets.into_iter().map(|b| super::HourBucket {
            account: root.account.clone(),
            ..b
        }));
    }
    buckets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(dir: PathBuf, key: &str, account: &str) -> ClaudeHome {
        ClaudeHome {
            dir,
            key: key.into(),
            account: account.into(),
            label: key.into(),
            hidden: false,
            added: false,
        }
    }

    #[test]
    fn each_transcript_folder_is_read_once_and_xdg_is_found_everywhere() {
        let home = std::env::temp_dir().join(format!("tokai-a06-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let xdg = home.join(".config").join("claude");
        std::fs::create_dir_all(xdg.join("projects")).unwrap();
        std::fs::create_dir_all(home.join(".claude").join("projects")).unwrap();
        std::fs::create_dir_all(home.join(".claude-work").join("projects")).unwrap();
        let homes = [
            folder(home.join(".claude"), "", ""),
            folder(home.join(".claude-work"), "w1", "w1"),
        ];
        // Linux: paths::config() is ~/.config, so the XDG folder arrives twice.
        let linux = roots_of(&homes, Some(&home), Some(&home.join(".config")));
        // macOS: paths::config() is Application Support; ~/.config/claude still holds transcripts.
        let mac = roots_of(
            &homes,
            Some(&home),
            Some(&home.join("Library/Application Support")),
        );
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(linux.len(), 3, "a folder read twice: {linux:?}");
        assert!(
            mac.iter()
                .any(|r| r.dir == xdg.join("projects") && r.account.is_empty()),
            "~/.config/claude missed: {mac:?}"
        );
        let work = mac.iter().find(|r| r.folder == "w1").expect("work folder");
        assert_eq!(account_of(&work.dir.join("p/s.jsonl"), &mac), "w1");
        assert_eq!(account_of(&xdg.join("projects/p/s.jsonl"), &mac), "");
    }

    #[test]
    fn each_folder_keeps_its_own_tokens_under_its_account() {
        let bucket = |model: &str| super::super::HourBucket {
            source: "claude".into(),
            model: model.into(),
            hour: 900,
            input: 1,
            ..Default::default()
        };
        let totals: HashMap<String, Totals> = [
            (
                "".to_string(),
                Totals {
                    buckets: vec![bucket("m")],
                },
            ),
            (
                "w1".to_string(),
                Totals {
                    buckets: vec![bucket("m")],
                },
            ),
            (
                "w2".to_string(),
                Totals {
                    buckets: vec![bucket("m")],
                },
            ),
            (
                "gone".to_string(),
                Totals {
                    buckets: vec![bucket("m")],
                },
            ),
        ]
        .into();
        let root = |folder: &str, account: &str| Root {
            dir: PathBuf::from(folder),
            folder: folder.into(),
            account: account.into(),
        };
        // w2 is signed in to the same account as w1; "gone" is hidden now.
        let roots = [root("", ""), root("w1", "w1"), root("w2", "w1")];
        let mut accounts: Vec<String> = tagged(totals, &roots)
            .into_iter()
            .map(|b| b.account)
            .collect();
        accounts.sort();
        assert_eq!(accounts, ["", "w1", "w1"]);
    }
}
