//! Daily totals (#154): one row per local day, tool and model, kept by Tokai.
//!
//! Claude Code deletes its transcripts after 30 days, so a 12-month chart needs
//! what was counted before they went. Rows hold token counts only: no prompts,
//! file or project names. They sit in Tokai's config folder, not its cache,
//! because a cleared cache could not bring them back; days past [`KEEP_DAYS`]
//! are dropped, and Settings → Your data deletes the file.
//!
//! Only finished days are written. A day read again replaces its rows unless
//! the new read counts fewer requests: a tool that is deleting its logs must
//! not shrink a day already counted in full.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{HourBucket, BUCKET_SECS};

/// Two years and a day: the longest range Analytics offers.
pub(super) const KEEP_DAYS: i64 = 731;
const VERSION: u32 = 1;

fn is_zero<T: Default + PartialEq>(n: &T) -> bool {
    *n == T::default()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct DayRow {
    /// The local day, "2026-12-19".
    pub day: String,
    pub source: String,
    pub model: String,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub requests: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub cents: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub timed_output: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub timed_ms: u64,
    /// Whose usage, for a tool read from an account (Cursor): a short hash.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
}

/// Whose days a read covers: a source, and its account for Cursor.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Owner {
    pub source: String,
    pub account: String,
}

impl Owner {
    pub(super) fn new(source: &str, account: &str) -> Self {
        Self {
            source: source.into(),
            account: account.into(),
        }
    }

    fn key(&self) -> String {
        format!("{}:{}", self.source, self.account)
    }

    fn owns(&self, row: &DayRow) -> bool {
        row.source == self.source && row.account == self.account
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Store {
    version: u32,
    /// Owner -> the last day written.
    #[serde(default)]
    through: HashMap<String, String>,
    /// Owner -> the day its own older records have been read back to (`older.rs`).
    #[serde(default)]
    back_to: HashMap<String, String>,
    #[serde(default)]
    rows: Vec<DayRow>,
}

impl Store {
    /// A missing file is an empty store. One that cannot be read or comes from
    /// a newer Tokai is an error, so it is never written over.
    fn load(path: &Path) -> Result<Self, String> {
        let raw = match std::fs::read(path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    version: VERSION,
                    ..Self::default()
                })
            }
            Err(e) => return Err(e.to_string()),
        };
        let store: Self = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        if store.version > VERSION {
            return Err("written by a newer Tokai".into());
        }
        Ok(store)
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        let body = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        crate::providers::paths::write_private(path, &body)
    }

    /// Takes the days `first..today` of one owner's read. True when a row changed.
    fn merge(&mut self, owner: &Owner, rows: Vec<DayRow>, first: &str, today: &str) -> bool {
        let mut fresh: BTreeMap<String, Vec<DayRow>> = BTreeMap::new();
        for row in rows {
            if row.day.as_str() >= first && row.day.as_str() < today {
                fresh.entry(row.day.clone()).or_default().push(row);
            }
        }
        let mut kept: HashMap<&str, Vec<&DayRow>> = HashMap::new();
        for row in self.rows.iter().filter(|r| owner.owns(r)) {
            kept.entry(&row.day).or_default().push(row);
        }
        let requests = |n: u64, r: &DayRow| n + r.requests;
        fresh.retain(|day, new| match kept.get(day.as_str()) {
            None => true,
            Some(old) => {
                let had = old.iter().fold(0, |n, r| requests(n, r));
                let same = old.len() == new.len() && new.iter().all(|r| old.contains(&r));
                !same && new.iter().fold(0, requests) >= had
            }
        });
        if fresh.is_empty() {
            return false;
        }
        self.rows
            .retain(|r| !(owner.owns(r) && fresh.contains_key(&r.day)));
        self.rows.extend(fresh.into_values().flatten());
        self.rows.sort_by(|a, b| {
            (&a.day, &a.source, &a.account, &a.model)
                .cmp(&(&b.day, &b.source, &b.account, &b.model))
        });
        true
    }

    /// Notes that the owner is written up to yesterday. Days missed since the
    /// last write (Tokai was not run for a month) are read back again.
    fn advance(&mut self, owner: &Owner, first: &str, yesterday: &str) -> bool {
        let key = owner.key();
        let before = self.through.insert(key.clone(), yesterday.into());
        if before.as_deref().is_some_and(|through| through < first) {
            self.back_to.remove(&key);
        }
        before.as_deref() != Some(yesterday)
    }

    fn forget_before(&mut self, oldest: &str) {
        self.rows.retain(|r| r.day.as_str() >= oldest);
    }
}

/// The machine's local calendar, from the bundled SQLite: no new dependency,
/// and the same zone rules the page uses.
pub(super) struct Calendar(Connection);

impl Calendar {
    pub(super) fn new() -> Option<Self> {
        Connection::open_in_memory().ok().map(Self)
    }

    /// The local day `at` falls on, "2026-12-19".
    pub(super) fn day(&self, at: i64) -> Option<String> {
        self.0
            .prepare_cached("SELECT date(?1, 'unixepoch', 'localtime')")
            .ok()?
            .query_row([at], |r| r.get(0))
            .ok()
    }

    /// When a local day starts, unix seconds.
    pub(super) fn midnight(&self, day: &str) -> Option<i64> {
        self.0
            .prepare_cached("SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)")
            .ok()?
            .query_row([day], |r| r.get(0))
            .ok()
    }

    fn rows(&self, buckets: &[HourBucket], account: &str) -> Vec<DayRow> {
        let mut days: HashMap<i64, Option<String>> = HashMap::new();
        let mut rows: BTreeMap<(String, &str), DayRow> = BTreeMap::new();
        for b in buckets {
            // A slot's middle decides its day, as in `history.ts`.
            let day = days
                .entry(b.hour)
                .or_insert_with(|| self.day(b.hour + BUCKET_SECS / 2));
            let Some(day) = day.clone() else { continue };
            let row = rows
                .entry((day.clone(), &b.model))
                .or_insert_with(|| DayRow {
                    day,
                    source: b.source.clone(),
                    model: b.model.clone(),
                    account: account.into(),
                    ..DayRow::default()
                });
            row.input += b.input;
            row.output += b.output;
            row.cache_read += b.cache_read;
            row.cache_write += b.cache_write;
            row.requests += b.requests;
            row.cents += b.cents;
            row.timed_output += b.timed_output;
            row.timed_ms += b.timed_ms;
        }
        rows.into_values().collect()
    }
}

/// Reads and writes of the file take turns within one Tokai. Another one
/// (`tokai --json`) may write between them; the next read puts its days back.
static FILE: Mutex<()> = Mutex::new(());

fn path() -> Option<PathBuf> {
    // Tests never touch the user's own totals.
    if cfg!(test) {
        return Some(std::env::temp_dir().join(format!("tokai-daily-{}.json", std::process::id())));
    }
    Some(
        crate::providers::paths::config()?
            .join("tokai")
            .join("daily-totals.json"),
    )
}

fn update(now: i64, change: impl FnOnce(&mut Store, &Calendar) -> Option<bool>) {
    let _guard = FILE.lock().unwrap_or_else(|poison| poison.into_inner());
    let (Some(path), Some(calendar)) = (path(), Calendar::new()) else {
        return;
    };
    let saved = Store::load(&path).and_then(|mut store| {
        if change(&mut store, &calendar) != Some(true) {
            return Ok(());
        }
        if let Some(oldest) = calendar.day(now - KEEP_DAYS * 86_400) {
            store.forget_before(&oldest);
        }
        store.save(&path)
    });
    if let Err(err) = saved {
        log!("[tokai] daily totals not saved: {err}");
    }
}

/// Keeps the finished days of one regular read that started at `since`. Its
/// first day is cut by `since`, so the day after is the first whole one.
pub(super) fn record(owner: &Owner, buckets: &[HourBucket], since: i64, now: i64) {
    update(now, |store, calendar| {
        let first = calendar.day(since + 86_400)?;
        let (today, yesterday) = (calendar.day(now)?, calendar.day(now - 86_400)?);
        let rows = calendar.rows(buckets, &owner.account);
        let merged = store.merge(owner, rows, &first, &today);
        Some(store.advance(owner, &first, &yesterday) || merged)
    });
}

/// Keeps what `older.rs` read from `since` (a local midnight) and how far back it got.
pub(super) fn record_older(owner: &Owner, buckets: &[HourBucket], since: i64, now: i64) {
    update(now, |store, calendar| {
        let first = calendar.day(since)?;
        let rows = calendar.rows(buckets, &owner.account);
        store.merge(owner, rows, &first, &calendar.day(now)?);
        store.back_to.insert(owner.key(), first);
        Some(true)
    });
}

/// The day an owner's older records have been read back to, if they were.
pub(super) fn read_back_to(owner: &Owner) -> Option<String> {
    let _guard = FILE.lock().unwrap_or_else(|poison| poison.into_inner());
    Store::load(&path()?).ok()?.back_to.remove(&owner.key())
}

/// Every kept day, oldest first. Cursor's rows are those of the account signed in now.
pub(crate) fn rows() -> Result<Vec<DayRow>, String> {
    let cursor = super::cursor::account().unwrap_or_default();
    let _guard = FILE.lock().unwrap_or_else(|poison| poison.into_inner());
    let path = path().ok_or("no folder for Tokai's files")?;
    let mut rows = Store::load(&path)?.rows;
    rows.retain(|r| r.source != "cursor" || r.account == cursor);
    Ok(rows)
}

/// Settings → Your data → Delete saved history.
pub(crate) fn delete() -> Result<(), String> {
    let _guard = FILE.lock().unwrap_or_else(|poison| poison.into_inner());
    let path = path().ok_or("no folder for Tokai's files")?;
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(day: &str, model: &str, requests: u64) -> DayRow {
        DayRow {
            day: day.into(),
            source: "claude".into(),
            model: model.into(),
            input: requests * 10,
            requests,
            ..DayRow::default()
        }
    }

    fn claude() -> Owner {
        Owner::new("claude", "")
    }

    #[test]
    fn a_day_losing_its_logs_keeps_its_full_count() {
        let mut store = Store::default();
        let day = "2026-11-20";
        assert!(store.merge(
            &claude(),
            vec![row(day, "a", 9)],
            "2026-11-01",
            "2026-12-19"
        ));
        // Claude Code deleted some of that day's transcripts.
        assert!(!store.merge(
            &claude(),
            vec![row(day, "a", 4)],
            "2026-11-01",
            "2026-12-19"
        ));
        assert_eq!(store.rows, vec![row(day, "a", 9)]);
        // A fuller read replaces the day, it does not add to it.
        let fuller = vec![row(day, "a", 9), row(day, "b", 2)];
        assert!(store.merge(&claude(), fuller.clone(), "2026-11-01", "2026-12-19"));
        assert_eq!(store.rows, fuller);
        // The same read again changes nothing, so nothing is written.
        assert!(!store.merge(&claude(), fuller, "2026-11-01", "2026-12-19"));
    }

    #[test]
    fn only_whole_finished_days_are_kept() {
        let mut store = Store::default();
        let rows = ["2026-11-18", "2026-11-19", "2026-12-18", "2026-12-19"]
            .map(|day| row(day, "a", 1))
            .to_vec();
        store.merge(&claude(), rows, "2026-11-19", "2026-12-19");
        let days: Vec<_> = store.rows.iter().map(|r| r.day.as_str()).collect();
        assert_eq!(
            days,
            ["2026-11-19", "2026-12-18"],
            "a cut day or today was kept"
        );
        store.forget_before("2026-12-01");
        assert_eq!(store.rows.len(), 1);
    }

    #[test]
    fn two_cursor_accounts_never_mix() {
        let mut store = Store::default();
        let of = |account: &str, requests| {
            vec![DayRow {
                source: "cursor".into(),
                account: account.into(),
                ..row("2026-12-01", "default", requests)
            }]
        };
        for (account, requests) in [("one", 5), ("two", 3)] {
            let owner = Owner::new("cursor", account);
            assert!(store.merge(&owner, of(account, requests), "2026-11-01", "2026-12-19"));
        }
        let kept: Vec<_> = store.rows.iter().map(|r| r.requests).collect();
        assert_eq!(kept, [5, 3]);
    }

    #[test]
    fn a_gap_in_the_days_reads_older_records_again() {
        let mut store = Store::default();
        assert!(store.advance(&claude(), "2026-11-18", "2026-12-18"));
        store
            .back_to
            .insert(claude().key(), "2024-12-18".to_string());
        assert!(!store.advance(&claude(), "2026-11-18", "2026-12-18"));
        assert_eq!(store.back_to.len(), 1);
        // Two months without Tokai: the window no longer meets the last day.
        assert!(store.advance(&claude(), "2027-01-20", "2027-02-18"));
        assert!(store.back_to.is_empty(), "the missed days stay missing");
    }

    #[test]
    fn a_file_it_cannot_read_is_an_error_never_an_empty_store() {
        let path = std::env::temp_dir().join(format!("tokai-daily-bad-{}", std::process::id()));
        std::fs::write(&path, "{\"version\":1,\"rows\":[{\"da").unwrap();
        assert!(Store::load(&path).is_err(), "half a file read as empty");
        std::fs::write(&path, "{\"version\":99,\"rows\":[]}").unwrap();
        assert!(
            Store::load(&path).is_err(),
            "a newer file would be overwritten"
        );
        std::fs::remove_file(&path).unwrap();
        assert!(Store::load(&path).unwrap().rows.is_empty());
        let mut store = Store::load(&path).unwrap();
        store.merge(
            &claude(),
            vec![row("2026-12-01", "a", 3)],
            "2026-11-01",
            "2026-12-19",
        );
        store.save(&path).unwrap();
        assert_eq!(Store::load(&path).unwrap().rows, store.rows);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_calendar_follows_local_days() {
        let calendar = Calendar::new().unwrap();
        let midnight = calendar.midnight("2026-12-19").unwrap();
        assert_eq!(calendar.day(midnight).as_deref(), Some("2026-12-19"));
        assert_eq!(calendar.day(midnight - 1).as_deref(), Some("2026-12-18"));
        let bucket = |hour, input| HourBucket {
            source: "claude".into(),
            model: "m".into(),
            hour,
            input,
            requests: 1,
            ..HourBucket::default()
        };
        let slots = [
            bucket(midnight - 900, 1),
            bucket(midnight, 2),
            bucket(midnight + 900, 4),
        ];
        let inputs: Vec<_> = calendar
            .rows(&slots, "")
            .iter()
            .map(|r| (r.day.clone(), r.input, r.requests))
            .collect();
        assert_eq!(
            inputs,
            [("2026-12-18".into(), 1, 1), ("2026-12-19".into(), 6, 2)]
        );
    }
}
