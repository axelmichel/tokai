//! The one-time read of records older than the regular 30-day window, run when
//! Analytics first shows a long range (#154). Each tool's own records are read
//! as far back as they go, up to two years, and kept as daily totals
//! (`daily.rs`), so it is not repeated. Local logs are read from scratch beside
//! the regular index, which stays small; Cursor's events come a month at a
//! time, newest first, and a read stopped halfway goes on where it was.

use std::sync::Mutex;

use serde::Serialize;

use super::daily::{self, Calendar, Owner};
use super::{agy, claude, codex, cursor, opencode, HistorySource, Scan, SourceRead};
use crate::providers::timefmt::now_unix_ms;

const MONTH: i64 = 30 * 86_400;

/// How far one tool's older read is.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Progress {
    pub source: &'static str,
    pub done: u32,
    /// Months for Cursor; 1 for local logs, which are read in one go.
    pub total: u32,
}

/// One older read at a time; a second caller waits and then finds it done.
static FILLING: Mutex<()> = Mutex::new(());

/// Reads what has not been read yet. Returns the tools whose read failed or
/// came back short.
pub(crate) fn fill(progress: &(impl Fn(Progress) + Sync)) -> Vec<HistorySource> {
    let _guard = FILLING.lock().unwrap_or_else(|poison| poison.into_inner());
    let now = (now_unix_ms() / 1000) as i64;
    let Some(start) =
        Calendar::new().and_then(|c| c.midnight(&c.day(now - daily::KEEP_DAYS * 86_400)?))
    else {
        return Vec::new();
    };
    std::thread::scope(|scope| {
        let local = scope.spawn(|| fill_local(start, now, progress));
        let mut problems = fill_cursor(start, now, progress);
        problems.extend(local.join().unwrap_or_default());
        problems
    })
}

type Reader = fn(i64, i64, Scan) -> SourceRead;

fn fill_local(start: i64, now: i64, progress: &impl Fn(Progress)) -> Vec<HistorySource> {
    let readers: [(&'static str, Reader); 4] = [
        ("claude", claude::read),
        ("codex", codex::read),
        ("opencode", opencode::read),
        ("agy", agy::read),
    ];
    let mut problems = Vec::new();
    for (source, reader) in readers {
        let owner = Owner::new(source, "");
        // Local logs go back to the start in one read, so any mark means done.
        if daily::read_back_to(&owner).is_some() {
            continue;
        }
        let step = |done| Progress {
            source,
            done,
            total: 1,
        };
        progress(step(0));
        let read = reader(start, now, Scan::Fresh);
        match read.status.status.as_str() {
            "ok" => daily::record_older(&owner, &read.buckets, start, now),
            "not_set_up" => {}
            _ => problems.push(read.status),
        }
        progress(step(1));
    }
    problems
}

fn fill_cursor(start: i64, now: i64, progress: &impl Fn(Progress)) -> Vec<HistorySource> {
    let (Some(account), Some(calendar)) = (cursor::account(), Calendar::new()) else {
        return Vec::new();
    };
    let owner = Owner::new("cursor", &account);
    let resumed = daily::read_back_to(&owner).and_then(|day| calendar.midnight(&day));
    let mut to = resumed.unwrap_or(now);
    let total = months(start, now);
    let mut problems = Vec::new();
    while let Some(from) = month_before(&calendar, start, to) {
        progress(Progress {
            source: "cursor",
            done: total.saturating_sub(months(start, to)),
            total,
        });
        let read = cursor::read_span(from, to);
        // Signed in to another account meanwhile: its events are not this one's.
        if read.account != account {
            break;
        }
        match read.status.status.as_str() {
            "ok" => {}
            // Cut short: keep what came, and say so.
            "partial" => problems.push(read.status),
            _ => {
                problems.push(read.status);
                break;
            }
        }
        // Nothing this month and nothing before it: the account starts here.
        let done = read.buckets.is_empty() && cursor::none_before(start, from);
        let reached = if done { start } else { from };
        daily::record_older(&owner, &read.buckets, reached, now);
        to = reached;
    }
    progress(Progress {
        source: "cursor",
        done: total,
        total,
    });
    problems
}

fn months(start: i64, to: i64) -> u32 {
    u32::try_from((to - start + MONTH - 1).max(0) / MONTH).unwrap_or(0)
}

/// The start of the month of events ending at `to`: a local midnight, so no
/// day is split. None once `start` is reached.
fn month_before(calendar: &Calendar, start: i64, to: i64) -> Option<i64> {
    if to <= start {
        return None;
    }
    let from = calendar.midnight(&calendar.day(to - MONTH)?)?;
    Some(from.max(start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_meet_at_local_midnights_and_stop_at_the_start() {
        let calendar = Calendar::new().unwrap();
        let start = calendar.midnight("2024-12-18").unwrap();
        let now = calendar.midnight("2026-12-19").unwrap() + 50_000;
        let mut to = now;
        let mut steps = 0;
        while let Some(from) = month_before(&calendar, start, to) {
            assert!(from < to, "a step that goes nowhere never ends");
            let day = calendar.day(from).unwrap();
            assert_eq!(calendar.midnight(&day), Some(from), "{day} is split");
            to = from;
            steps += 1;
        }
        assert_eq!(to, start);
        assert!((24..=25).contains(&steps), "{steps} reads for two years");
        assert_eq!(months(start, start), 0);
    }

    /// Reads this machine's and account's real records into a temporary file:
    /// `TOKAI_LIVE_TESTS=1 cargo test --release live_older -- --nocapture`.
    #[test]
    fn live_older_records() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        for run in ["first", "second"] {
            let started = std::time::Instant::now();
            let problems = fill(&|p| {
                println!("{:5.1}s {p:?}", started.elapsed().as_secs_f64());
            });
            println!(
                "{run}: {:.1}s {problems:?}",
                started.elapsed().as_secs_f64()
            );
        }
        let mut by: std::collections::BTreeMap<String, (String, u64, usize)> = Default::default();
        for r in daily::rows().unwrap() {
            let e = by.entry(r.source.clone()).or_insert((r.day.clone(), 0, 0));
            e.1 += r.requests;
            e.2 += 1;
        }
        println!("source: (first day, requests, rows) {by:?}");
    }
}
