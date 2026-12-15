//! Measured token history from the tools' own records.
//!
//! - Claude Code: session transcripts (`~/.claude/projects/**/*.jsonl`)
//! - Codex: session logs (`~/.codex/sessions/**/*.jsonl`)
//! - Cursor: the account's usage events (cursor.com dashboard API)
//! - OpenCode: assistant messages in `opencode.db` (SQLite, read-only)
//! - Antigravity (agy): one SQLite file per conversation, protobuf rows
//!
//! Tokai stores no history of its own. Local logs are large (gigabytes for
//! Claude Code), so each reader keeps a small index in Tokai's cache folder:
//! how far it has read each file, plus the hourly totals so far. A refresh
//! reads only the lines appended since. Buckets are hourly in UTC; the UI
//! groups them into local days.

mod agents;
mod agy;
mod claude;
mod claude_line;
mod codex;
mod cursor;
mod leaks;
mod opencode;
mod proto;
pub(crate) mod sqlite;
mod stats;
mod tail;

use tail::recent_jsonl;

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::providers::timefmt::now_unix_ms;

pub(crate) mod sessions;

/// The widest range the UI asks for (30 days), plus a day of slack for time zones.
pub(crate) const MAX_DAYS: u32 = 31;

/// Bucket length. Every time zone offset in use is a multiple of 15 minutes.
pub(crate) const BUCKET_SECS: i64 = 900;

/// Tokens one model used in one UTC hour.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HourBucket {
    pub source: String,
    /// Claude Code: the account's folder key ("" for the default, left out).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    pub model: String,
    /// Start of its [`BUCKET_SECS`] slot, unix seconds (UTC). Named `hour`
    /// for the IPC contract; slots are 15 minutes so every local midnight,
    /// including +5:30 and +5:45 zones, falls on a slot edge.
    pub hour: i64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// Assistant replies (Claude, OpenCode), turns (Codex), model calls (agy), or usage events (Cursor).
    pub requests: u64,
    /// Billed on-demand spend in cents (Cursor). Zero elsewhere.
    #[serde(default)]
    pub cents: f64,
}

impl HourBucket {
    fn add(&mut self, other: &Tokens) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.requests += other.requests;
        self.cents += other.cents;
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub requests: u64,
    pub cents: f64,
}

/// How a source's history read went.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistorySource {
    pub source: String,
    /// "ok", "not_set_up", or "error".
    pub status: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageHistory {
    pub buckets: Vec<HourBucket>,
    pub sources: Vec<HistorySource>,
    /// When the history was read, unix seconds.
    pub read_at: i64,
    /// Claude Code and Codex sessions active per slot (30 minutes after each turn).
    pub activity: Vec<stats::Activity>,
    /// Sessions over a leak threshold, largest weight first.
    pub leaks: Vec<stats::LeakSession>,
    /// Weighted tokens of every session in range: the base of each leak's share.
    pub leak_weight: f64,
}

/// One read at a time: the readers update shared index files.
static COLLECTING: Mutex<()> = Mutex::new(());

/// Read every source's history for the last `days` days (at most `MAX_DAYS`).
pub(crate) fn collect(days: u32) -> UsageHistory {
    let _guard = COLLECTING
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let now = (now_unix_ms() / 1000) as i64;
    let since = now - i64::from(days.clamp(1, MAX_DAYS)) * 86_400 - 86_400;

    let (claude, codex, cursor, opencode, agy) = std::thread::scope(|scope| {
        let claude = scope.spawn(|| claude::read(since, now));
        let codex = scope.spawn(|| codex::read(since, now));
        let cursor = scope.spawn(|| cursor::read(since, now));
        let opencode = scope.spawn(|| opencode::read(since, now));
        let agy = scope.spawn(|| agy::read(since, now));
        let join = |name: &'static str, handle: std::thread::ScopedJoinHandle<'_, SourceRead>| {
            handle
                .join()
                .unwrap_or_else(|_| SourceRead::error(name, "history reader panicked"))
        };
        (
            join("claude", claude),
            join("codex", codex),
            join("cursor", cursor),
            join("opencode", opencode),
            join("agy", agy),
        )
    });

    let mut buckets = Vec::new();
    let mut sources = Vec::new();
    let mut files = Vec::new();
    for read in [claude, codex, cursor, opencode, agy] {
        buckets.extend(read.buckets.into_iter().filter(|b| b.hour >= since));
        sources.push(read.status);
        files.extend(read.stats);
    }
    let (activity, leaks, leak_weight) = stats::summarize(&files, since, now);
    buckets.sort_by(|a, b| {
        (a.hour, &a.source, &a.account, &a.model).cmp(&(b.hour, &b.source, &b.account, &b.model))
    });
    UsageHistory {
        buckets,
        sources,
        read_at: now,
        activity,
        leaks,
        leak_weight,
    }
}

pub(crate) struct SourceRead {
    pub buckets: Vec<HourBucket>,
    pub status: HistorySource,
    /// Per-session stats (Claude Code and Codex only).
    pub stats: Vec<stats::FileStats>,
}

impl SourceRead {
    fn ok(source: &str, buckets: Vec<HourBucket>, note: String) -> Self {
        Self {
            buckets,
            stats: Vec::new(),
            status: HistorySource {
                source: source.into(),
                status: "ok".into(),
                note,
            },
        }
    }

    fn not_set_up(source: &str, note: &str) -> Self {
        Self {
            buckets: Vec::new(),
            stats: Vec::new(),
            status: HistorySource {
                source: source.into(),
                status: "not_set_up".into(),
                note: note.into(),
            },
        }
    }

    fn error(source: &str, note: &str) -> Self {
        Self {
            buckets: Vec::new(),
            stats: Vec::new(),
            status: HistorySource {
                source: source.into(),
                status: "error".into(),
                note: note.into(),
            },
        }
    }
}

/// Hourly totals keyed by (hour, model).
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Totals {
    #[serde(default)]
    pub buckets: Vec<HourBucket>,
}

impl Totals {
    pub(crate) fn into_map(self) -> HashMap<(i64, String), HourBucket> {
        self.buckets
            .into_iter()
            .map(|b| ((b.hour, b.model.clone()), b))
            .collect()
    }

    pub(crate) fn from_map(map: HashMap<(i64, String), HourBucket>, since: i64) -> Self {
        Self {
            buckets: map.into_values().filter(|b| b.hour >= since).collect(),
        }
    }
}

pub(crate) fn add_to(
    map: &mut HashMap<(i64, String), HourBucket>,
    source: &str,
    model: &str,
    at: i64,
    tokens: &Tokens,
) {
    let hour = at - at.rem_euclid(BUCKET_SECS);
    map.entry((hour, model.to_string()))
        .or_insert_with(|| HourBucket {
            source: source.into(),
            model: model.into(),
            hour,
            ..Default::default()
        })
        .add(tokens);
}

/// How far a log file has been read.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct FileCursor {
    pub offset: u64,
    /// Reader-specific state carried between reads (Codex: model and running totals).
    #[serde(default)]
    pub state: serde_json::Value,
    /// What the lines read so far say about the session.
    #[serde(default)]
    pub stats: stats::SessionStats,
}

/// Feed each complete line after `cursor.offset` that contains `needle` to
/// `on_line`, then move the offset past the last complete line. A trailing
/// line still being written is left for the next read. A file that shrank
/// was rewritten, so it is read again from the start.
pub(crate) fn read_new_lines(
    path: &Path,
    cursor: &mut FileCursor,
    needles: &[&[u8]],
    mut on_line: impl FnMut(&[u8]),
) -> std::io::Result<()> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    if len < cursor.offset {
        *cursor = FileCursor::default();
    }
    if len == cursor.offset {
        return Ok(());
    }
    file.seek(SeekFrom::Start(cursor.offset))?;
    let finders: Vec<memchr::memmem::Finder<'_>> =
        needles.iter().map(memchr::memmem::Finder::new).collect();
    let mut reader = BufReader::with_capacity(1 << 20, file);
    let mut line = Vec::with_capacity(1 << 16);
    loop {
        line.clear();
        let read = reader.read_until(b'\n', &mut line)?;
        if read == 0 || line.last() != Some(&b'\n') {
            break;
        }
        cursor.offset += read as u64;
        if finders.iter().any(|f| f.find(&line).is_some()) {
            on_line(&line);
        }
    }
    Ok(())
}

/// Index files live in Tokai's cache folder; a version bump rebuilds them.
pub(crate) fn load_index<T: for<'de> Deserialize<'de> + Default>(name: &str, version: u32) -> T {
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

pub(crate) fn save_index<T: Serialize>(name: &str, index: &T) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads this machine's real logs: `TOKAI_LIVE_TESTS=1 cargo test --release live_history -- --nocapture`.
    #[test]
    fn live_history_summary() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        for run in ["first", "second"] {
            let started = std::time::Instant::now();
            let history = collect(30);
            // (input, output, cache read, cache write, requests) per (source, model).
            type Sums = (u64, u64, u64, u64, u64);
            let mut by_source: std::collections::BTreeMap<(String, String), Sums> =
                Default::default();
            for b in &history.buckets {
                let e = by_source
                    .entry((b.source.clone(), b.model.clone()))
                    .or_default();
                e.0 += b.input;
                e.1 += b.output;
                e.2 += b.cache_read;
                e.3 += b.cache_write;
                e.4 += b.requests;
            }
            log!(
                "{run} read: {:.1}s, {} hourly buckets",
                started.elapsed().as_secs_f64(),
                history.buckets.len()
            );
            if run == "second" {
                for s in &history.sources {
                    log!("  source {} {} {}", s.source, s.status, s.note);
                }
                for ((source, model), (i, o, cr, cw, n)) in by_source {
                    log!("  {source:7} {model:32} in={i} out={o} cache_read={cr} cache_write={cw} requests={n}");
                }
            }
        }
    }

    #[test]
    fn reads_only_complete_new_lines_and_resumes() {
        let dir = std::env::temp_dir().join(format!("tokai-history-lines-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.jsonl");
        fs::write(&path, "{\"usage\":1}\nskip\n{\"usage\":2}\n{\"usage\":3").unwrap();

        let mut cursor = FileCursor::default();
        let mut seen = Vec::new();
        read_new_lines(&path, &mut cursor, &[b"usage"], |l| seen.push(l.to_vec())).unwrap();
        assert_eq!(seen.len(), 2, "the unterminated third line waits");

        // The writer finishes the line and appends another.
        fs::write(
            &path,
            "{\"usage\":1}\nskip\n{\"usage\":2}\n{\"usage\":3}\n{\"usage\":4}\n",
        )
        .unwrap();
        seen.clear();
        read_new_lines(&path, &mut cursor, &[b"usage"], |l| seen.push(l.to_vec())).unwrap();
        assert_eq!(seen.len(), 2);
        assert!(String::from_utf8_lossy(&seen[0]).contains('3'));

        // Rewritten shorter: start over.
        fs::write(&path, "{\"usage\":9}\n").unwrap();
        seen.clear();
        read_new_lines(&path, &mut cursor, &[b"usage"], |l| seen.push(l.to_vec())).unwrap();
        assert_eq!(seen.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn buckets_are_quarter_hours_so_every_local_midnight_is_an_edge() {
        let mut map = HashMap::new();
        let t = Tokens {
            input: 5,
            requests: 1,
            ..Default::default()
        };
        add_to(&mut map, "claude", "m", 7_200 + 59, &t);
        add_to(&mut map, "claude", "m", 7_200 + 899, &t);
        add_to(&mut map, "claude", "m", 7_200 + 900, &t);
        assert_eq!(map[&(7_200, "m".to_string())].input, 10);
        assert_eq!(map[&(8_100, "m".to_string())].requests, 1);
        // Kolkata midnight is 18:30Z: an event at 00:10 local starts its own slot there.
        let kolkata_0010 =
            crate::providers::timefmt::parse_iso_to_unix("2026-12-07T00:10:00+05:30").unwrap();
        let slot = crate::providers::timefmt::parse_iso_to_unix("2026-12-06T18:30:00Z").unwrap();
        add_to(&mut map, "claude", "m", kolkata_0010, &t);
        assert!(
            map.contains_key(&(slot, "m".to_string())),
            "00:10 Kolkata shares a slot with 23:30"
        );
    }
}
