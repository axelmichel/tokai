//! Measured token history from the tools' own records.
//!
//! - Claude Code: session transcripts (`~/.claude/projects/**/*.jsonl`)
//! - Codex: session logs (`~/.codex/sessions/**/*.jsonl`)
//! - Cursor: the account's usage events (cursor.com dashboard API)
//! - OpenCode: assistant messages in `opencode.db`, OpenCode 1's and 2's tables (SQLite, read-only)
//! - Antigravity (agy): one SQLite file per conversation, protobuf rows
//!
//! Local logs are large (gigabytes for Claude Code), so each reader keeps a
//! small index in Tokai's cache folder: how far it has read each file, plus the
//! hourly totals so far. A refresh reads only the lines appended since. Buckets
//! are hourly in UTC; the UI groups them into local days.
//!
//! The one thing Tokai keeps itself is daily totals for the long ranges
//! (`daily.rs`), because Claude Code deletes its transcripts after 30 days.

mod agents;
mod agy;
mod claude;
mod claude_line;
mod claude_roots;
mod codex;
mod cursor;
pub(crate) mod daily;
mod index;
mod leaks;
pub(crate) mod older;
mod opencode;
mod opencode_tables;
mod pi;
mod proto;
mod session_codex;
mod speed;
mod spent;
pub(crate) mod sqlite;
mod stats;
mod tail;
mod work;

use index::Scan;
use tail::recent_jsonl;

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::Path;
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
    /// Output tokens of timed turns (`speed.rs`) and their time in ms: their
    /// ratio is the model's tokens per second. Zero where no turn is timed.
    #[serde(default)]
    pub timed_output: u64,
    #[serde(default)]
    pub timed_ms: u64,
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
    /// When each tool's agents were working, the last 8 days (`work.rs`).
    pub work: Vec<work::ToolWork>,
}

/// One read at a time: the readers update shared index files.
static COLLECTING: Mutex<()> = Mutex::new(());

/// Where the caller's range starts, and where the index readers' does. They
/// always get the whole window: each forgets what is older than its `since`,
/// so the burn alert's 8-day read used to cut days out of the 30-day charts.
fn spans(days: u32, now: i64) -> (i64, i64) {
    let back = |days: u32| now - i64::from(days) * 86_400 - 86_400;
    (back(days.clamp(1, MAX_DAYS)), back(MAX_DAYS))
}

/// Read every source's history for the last `days` days (at most `MAX_DAYS`).
pub(crate) fn collect(days: u32) -> UsageHistory {
    let _guard = COLLECTING
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let now = (now_unix_ms() / 1000) as i64;
    let (since, window) = spans(days, now);

    let (claude, codex, cursor, opencode, agy) = std::thread::scope(|scope| {
        let claude = scope.spawn(|| claude::read(window, now, Scan::Resume));
        let codex = scope.spawn(|| codex::read(window, now, Scan::Resume));
        let cursor = scope.spawn(|| cursor::read(since, now));
        let opencode = scope.spawn(|| opencode::read(window, now, Scan::Resume));
        let agy = scope.spawn(|| agy::read(window, now, Scan::Resume));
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
    let mut timed = Vec::new();
    for read in [claude, codex, cursor, opencode, agy] {
        if matches!(read.status.status.as_str(), "ok" | "partial") {
            let from = if read.status.source == "cursor" {
                since
            } else {
                window
            };
            let owner = daily::Owner::new(&read.status.source, &read.account);
            daily::record(&owner, &read.buckets, from, now);
        }
        buckets.extend(read.buckets.into_iter().filter(|b| b.hour >= since));
        sources.push(read.status);
        files.extend(read.stats);
        timed.extend(read.work);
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
        work: work::by_tool(&files, timed, now),
    }
}

pub(crate) struct SourceRead {
    pub buckets: Vec<HourBucket>,
    pub status: HistorySource,
    /// Per-session stats (Claude Code and Codex only).
    pub stats: Vec<stats::FileStats>,
    /// When its agents worked, where the tool times that itself (OpenCode).
    pub work: Vec<work::Span>,
    /// Whose usage it is, where that is an account (Cursor, `cursor::account`).
    pub account: String,
}

impl SourceRead {
    fn ok(source: &str, buckets: Vec<HourBucket>, note: String) -> Self {
        Self {
            buckets,
            ..Self::empty(source, "ok", note)
        }
    }

    fn not_set_up(source: &str, note: &str) -> Self {
        Self::empty(source, "not_set_up", note.into())
    }

    fn error(source: &str, note: &str) -> Self {
        Self::empty(source, "error", note.into())
    }

    fn empty(source: &str, status: &str, note: String) -> Self {
        Self {
            buckets: Vec::new(),
            stats: Vec::new(),
            work: Vec::new(),
            account: String::new(),
            status: HistorySource {
                source: source.into(),
                status: status.into(),
                note,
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
    fn a_short_read_leaves_the_index_its_whole_window() {
        let now = 1_800_000_000;
        let (since, window) = spans(8, now);
        assert_eq!(since, now - 9 * 86_400);
        assert_eq!(window, spans(MAX_DAYS, now).1);
        assert_eq!(window, now - 32 * 86_400, "an 8-day read cut the index");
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
