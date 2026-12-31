//! Index files in Tokai's cache folder: how far each log has been read, and
//! the totals so far. A version bump rebuilds them.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How a reader uses its index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Scan {
    /// Resume from the saved index and save it again: the regular read.
    Resume,
    /// Read everything from the start and leave the index alone: the one-time
    /// read of older records (`older.rs`).
    Fresh,
}

impl Scan {
    pub(super) fn load<T: for<'de> Deserialize<'de> + Default>(
        self,
        name: &str,
        version: u32,
    ) -> T {
        match self {
            Scan::Resume => load_index(name, version),
            Scan::Fresh => T::default(),
        }
    }

    pub(super) fn save<T: Serialize>(self, name: &str, index: &T) {
        if self == Scan::Resume {
            save_index(name, index);
        }
    }
}

fn load_index<T: for<'de> Deserialize<'de> + Default>(name: &str, version: u32) -> T {
    #[derive(Deserialize)]
    struct Versioned {
        version: u32,
    }
    let Some(path) = index_path(name) else {
        return T::default();
    };
    let Ok(raw) = fs::read(&path) else {
        return T::default();
    };
    match serde_json::from_slice::<Versioned>(&raw) {
        Ok(v) if v.version == version => serde_json::from_slice(&raw).unwrap_or_default(),
        _ => T::default(),
    }
}

fn save_index<T: Serialize>(name: &str, index: &T) {
    let Some(path) = index_path(name) else { return };
    let Some(dir) = path.parent() else { return };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    // One temp file per process: the panel and `tokai --mcp` / `--json` can save at once.
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    if let Ok(body) = serde_json::to_vec(index) {
        if fs::write(&tmp, body).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

fn index_path(name: &str) -> Option<PathBuf> {
    Some(crate::providers::paths::tokai_cache()?.join(format!("{name}.json")))
}
