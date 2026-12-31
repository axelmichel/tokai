//! What each limit had left when it reset (#168), for Analytics → Limits.
//!
//! No tool keeps this, so Tokai notes it: the last reading of a window before
//! its reset. A window still running is one entry in a small file rewritten on
//! each read; when it ends it becomes one row in `limit-resets.json`, which is
//! written only then. Rows of windows shorter than a day are kept
//! [`KEEP_SHORT`], the rest [`KEEP_LONG`], so the file stops growing. A row
//! holds the tool, the limit, its reset time and a percentage, nothing else.
//!
//! Nothing is guessed. A reset while Tokai was not running keeps the last
//! reading and its time, and the page says how old it was; a window never seen
//! has no row. A short window nobody used is left out: those start on first
//! use, so an idle one was never there to waste.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::providers::{ProviderStatus, UsageLimit, UsageSnapshot};

const DAY: i64 = 86_400;
/// As long as the daily totals: the longest range Analytics offers.
const KEEP_LONG: i64 = 731 * DAY;
/// Windows shorter than a day (5 hours): several end each day.
const KEEP_SHORT: i64 = 90 * DAY;
/// The same window's reset time can differ by this much between two reads.
const DRIFT_SECS: i64 = 600;
const VERSION: u32 = 1;

/// One window of one limit: as last read while it runs, as it ended after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Window {
    pub(crate) source: String,
    pub(crate) label: String,
    pub(crate) resets_at: i64,
    pub(crate) window_secs: i64,
    pub(crate) used_percent: u32,
    /// When that percentage was read.
    pub(crate) seen_at: i64,
}

impl Window {
    fn same_limit(&self, other: &Self) -> bool {
        self.source == other.source && self.label == other.label
    }

    fn same_window(&self, other: &Self) -> bool {
        self.same_limit(other) && (self.resets_at - other.resets_at).abs() <= DRIFT_SECS
    }

    fn short(&self) -> bool {
        self.window_secs < DAY
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Log {
    version: u32,
    windows: Vec<Window>,
}

impl Default for Log {
    fn default() -> Self {
        Self {
            version: VERSION,
            windows: Vec::new(),
        }
    }
}

/// Dollar rows (on-demand spend, extra credits) are wallets: money not spent is not wasted.
fn is_money(limit: &UsageLimit) -> bool {
    limit.detail.as_deref().is_some_and(|d| d.contains('$'))
}

/// The windows a snapshot shows, each with the time its figures were read.
fn readings(snapshot: &UsageSnapshot, now: i64) -> Vec<Window> {
    let connected = snapshot
        .providers
        .iter()
        .filter(|p| p.status == ProviderStatus::Connected);
    connected
        .flat_map(|p| {
            let seen_at = p.fetched_at.unwrap_or(now).min(now);
            p.limits.iter().filter_map(move |limit| {
                let (resets_at, window_secs) = (limit.resets_at?, limit.window_secs?);
                let counts = window_secs > 0 && !is_money(limit) && resets_at > now;
                counts.then(|| Window {
                    source: p.source.clone(),
                    label: limit.label.clone(),
                    resets_at,
                    window_secs,
                    used_percent: limit.used_percent,
                    seen_at,
                })
            })
        })
        .collect()
}

/// Takes the windows that ended out of `open`, and the new readings in.
/// Windows are told apart by their reset time, so two accounts of one tool
/// used in turn each keep their own.
fn observe(open: &mut Vec<Window>, readings: Vec<Window>, now: i64) -> Vec<Window> {
    let (ended, mut running): (Vec<_>, Vec<_>) = std::mem::take(open)
        .into_iter()
        .partition(|w| w.resets_at <= now);
    for new in readings {
        if let Some(known) = running.iter_mut().find(|w| w.same_window(&new)) {
            known.resets_at = new.resets_at;
            // A lower figure for the same window is a stale source.
            known.used_percent = known.used_percent.max(new.used_percent);
            known.seen_at = known.seen_at.max(new.seen_at);
            continue;
        }
        // An unused window whose reset moves on has not started yet.
        running.retain(|w| w.used_percent > 0 || !w.same_limit(&new));
        running.push(new);
    }
    *open = running;
    ended
        .into_iter()
        .filter(|w| w.used_percent > 0 || !w.short())
        .collect()
}

/// Adds the windows that ended and drops those past their time. True when a row was added.
fn append(log: &mut Vec<Window>, ended: Vec<Window>, now: i64) -> bool {
    let before = log.len();
    for window in ended {
        if !log.iter().any(|w| w.same_window(&window)) {
            log.push(window);
        }
    }
    let added = log.len() > before;
    if added {
        log.sort_by(|a, b| {
            (a.resets_at, &a.source, &a.label).cmp(&(b.resets_at, &b.source, &b.label))
        });
        log.retain(|w| {
            let keep = if w.short() { KEEP_SHORT } else { KEEP_LONG };
            w.resets_at >= now - keep
        });
    }
    added
}

// ---- files ----------------------------------------------------------------

/// Reads and writes take turns within one Tokai.
static FILES: Mutex<()> = Mutex::new(());

fn file(name: &str) -> Option<PathBuf> {
    crate::providers::paths::config().map(|dir| dir.join("tokai").join(name))
}

/// Every window that ended.
fn log_path() -> Option<PathBuf> {
    file("limit-resets.json")
}

/// The windows running now. Beside the log, not in the cache: a cleared cache
/// would lose what they had used.
fn open_path() -> Option<PathBuf> {
    file("limit-windows.json")
}

/// A missing file is empty. One that cannot be read is an error, so it is never written over.
fn load<T: DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    match std::fs::read(path) {
        Ok(raw) => serde_json::from_slice(&raw).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.to_string()),
    }
}

fn load_log(path: &Path) -> Result<Log, String> {
    let log: Log = load(path)?;
    if log.version > VERSION {
        return Err("written by a newer Tokai".into());
    }
    Ok(log)
}

fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let body = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    crate::providers::paths::write_private(path, &body)
}

fn record_in(
    log_path: &Path,
    open_path: &Path,
    readings: Vec<Window>,
    now: i64,
) -> Result<(), String> {
    let before: Vec<Window> = load(open_path)?;
    let mut open = before.clone();
    let ended = observe(&mut open, readings, now);
    if !ended.is_empty() {
        // First, so a crash between the two writes repeats a row (`append`
        // drops it) and never loses one.
        let mut log = load_log(log_path)?;
        if append(&mut log.windows, ended, now) {
            save(log_path, &log)?;
        }
    }
    if open != before {
        save(open_path, &open)?;
    }
    Ok(())
}

/// Called with every complete snapshot the app reads.
pub(crate) fn record(snapshot: &UsageSnapshot) {
    if !snapshot.pending.is_empty() {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let _guard = FILES.lock().unwrap_or_else(|p| p.into_inner());
    let (Some(log), Some(open)) = (log_path(), open_path()) else {
        return;
    };
    if let Err(err) = record_in(&log, &open, readings(snapshot, now), now) {
        log!("[tokai] limit resets not saved: {err}");
    }
}

/// Every window that ended, oldest first.
pub(crate) fn windows() -> Result<Vec<Window>, String> {
    let _guard = FILES.lock().unwrap_or_else(|p| p.into_inner());
    let path = log_path().ok_or("no folder for Tokai's files")?;
    Ok(load_log(&path)?.windows)
}

/// Settings → Your data → Delete: what was kept, and what runs now.
pub(crate) fn delete() -> Result<(), String> {
    let _guard = FILES.lock().unwrap_or_else(|p| p.into_inner());
    for path in [log_path(), open_path()] {
        let path = path.ok_or("no folder for Tokai's files")?;
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;
    const WEEK: i64 = 7 * DAY;

    fn window(label: &str, window_secs: i64, resets_at: i64, used: u32, seen_at: i64) -> Window {
        Window {
            source: "codex".into(),
            label: label.into(),
            resets_at,
            window_secs,
            used_percent: used,
            seen_at,
        }
    }

    fn weekly(resets_at: i64, used: u32, seen_at: i64) -> Window {
        window("Weekly limit", WEEK, resets_at, used, seen_at)
    }

    #[test]
    fn a_window_becomes_one_row_with_its_last_reading() {
        let mut open = Vec::new();
        assert!(observe(&mut open, vec![weekly(1000, 40, 100)], 100).is_empty());
        // A few seconds' difference in the reset time is the same window; a lower figure is stale.
        assert!(observe(&mut open, vec![weekly(1003, 62, 400)], 400).is_empty());
        assert!(observe(&mut open, vec![weekly(1003, 55, 900)], 900).is_empty());
        let next = weekly(1003 + WEEK, 0, 1010);
        let ended = observe(&mut open, vec![next.clone()], 1010);
        assert_eq!(ended, vec![weekly(1003, 62, 900)]);
        assert_eq!(open, vec![next]);
    }

    #[test]
    fn a_reset_while_tokai_was_closed_keeps_the_time_of_the_last_reading() {
        let mut open = vec![weekly(WEEK, 30, 2 * DAY)];
        // Back three weeks later: one row, none for the weeks nobody saw.
        let ended = observe(&mut open, vec![weekly(5 * WEEK, 5, 4 * WEEK)], 4 * WEEK);
        assert_eq!(ended, vec![weekly(WEEK, 30, 2 * DAY)]);
    }

    #[test]
    fn an_idle_short_window_that_keeps_moving_is_never_a_row() {
        let five = |resets_at, used, seen| window("5-hour limit", 5 * HOUR, resets_at, used, seen);
        let mut open = Vec::new();
        for now in (0..DAY).step_by(900) {
            let ended = observe(&mut open, vec![five(now + 5 * HOUR, 0, now)], now);
            assert!(ended.is_empty());
            assert_eq!(open.len(), 1, "one entry however long it idles");
        }
        // Tokai asleep past its reset: still nothing was there to waste.
        assert!(observe(&mut open, vec![], 3 * DAY).is_empty());
        // Used once, it counts.
        observe(&mut open, vec![five(100 + 5 * HOUR, 12, 100)], 100);
        assert_eq!(observe(&mut open, vec![], DAY).len(), 1);
    }

    #[test]
    fn an_unused_week_is_a_row() {
        let mut open = vec![weekly(1000, 0, 900)];
        assert_eq!(observe(&mut open, vec![], 1001), vec![weekly(1000, 0, 900)]);
    }

    #[test]
    fn two_accounts_used_in_turn_keep_their_own_windows() {
        let (a, b) = (weekly(3 * DAY, 60, 10), weekly(5 * DAY, 10, 20));
        let mut open = Vec::new();
        observe(&mut open, vec![a.clone()], 10);
        observe(&mut open, vec![b.clone()], 20);
        observe(&mut open, vec![a.clone()], 30);
        assert_eq!(open.len(), 2);
        assert_eq!(observe(&mut open, vec![], 4 * DAY), vec![a]);
        assert_eq!(open, vec![b]);
    }

    #[test]
    fn the_log_stops_growing() {
        let mut log = Vec::new();
        let mut now = 0;
        // Three years of a weekly limit and four 5-hour windows a day.
        for step in 0..3 * 365 * 4 {
            now = step * 6 * HOUR;
            append(
                &mut log,
                vec![window("5-hour limit", 5 * HOUR, now, 50, now)],
                now,
            );
            if now % WEEK == 0 {
                append(&mut log, vec![weekly(now, 50, now)], now);
            }
        }
        let short = log.iter().filter(|w| w.short()).count();
        assert_eq!(short, 90 * 4 + 1);
        assert!(log.len() - short <= 105, "two years of weeks");
        assert!(log.iter().all(|w| w.resets_at >= now - KEEP_LONG));
        assert!(serde_json::to_vec(&log).unwrap().len() < 64 * 1024);
        // The same window twice (a crash between the two writes) is one row.
        let last = log.last().cloned().unwrap();
        assert!(!append(&mut log, vec![last], now));
    }

    #[test]
    fn a_damaged_or_newer_file_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("tokai-reset-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (log, open) = (dir.join("log.json"), dir.join("open.json"));
        record_in(&log, &open, vec![weekly(1000, 70, 900)], 900).unwrap();
        assert!(!log.exists(), "nothing ended yet");
        for bad in ["{\"version\":2,\"windows\":[]}", "not json"] {
            std::fs::write(&log, bad).unwrap();
            assert!(record_in(&log, &open, vec![], 1001).is_err());
            assert_eq!(std::fs::read_to_string(&log).unwrap(), bad);
        }
        std::fs::remove_file(&log).unwrap();
        record_in(&log, &open, vec![], 1001).unwrap();
        assert_eq!(load_log(&log).unwrap().windows, vec![weekly(1000, 70, 900)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
