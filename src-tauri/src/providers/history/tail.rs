//! Bounded reads of large, append-only log files: a window, the tail, its
//! complete lines, and the time of the last event. Shared by the Active agents
//! readers (`sessions.rs`), leak counts and Codex thread names.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::providers::timefmt::parse_iso_to_unix;

pub(super) const PROBE_BYTES: u64 = 64 << 10;
/// Most a session read takes from the end of a transcript.
pub(super) const TAIL_BYTES: u64 = 4 << 20;

pub(super) fn has(line: &[u8], needle: &[u8]) -> bool {
    memchr::memmem::find(line, needle).is_some()
}

pub(super) fn modified(entry: &fs::DirEntry) -> Option<i64> {
    let secs = entry
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(secs as i64)
}

/// Up to `len` bytes from `start`, and how many bytes the file had.
pub(super) fn read_window(path: &Path, start: u64, len: u64) -> io::Result<(Vec<u8>, u64)> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    file.seek(SeekFrom::Start(start.min(size)))?;
    let mut buf = Vec::new();
    file.take(len).read_to_end(&mut buf)?;
    Ok((buf, size))
}

/// The last `len` bytes and where they start. A window that starts mid-file
/// begins inside a line, so callers skip the first piece.
pub(super) fn read_tail(path: &Path, len: u64) -> io::Result<(Vec<u8>, u64)> {
    let size = fs::metadata(path)?.len();
    let start = size.saturating_sub(len);
    let (buf, _) = read_window(path, start, len)?;
    Ok((buf, start))
}

/// Most read back to cover an hour. The busiest hours measured held 32 MB.
const HOUR_BYTES: u64 = 64 << 20;

/// The end of a log back to `since`, at least [`TAIL_BYTES`] of it, and where
/// it starts: a busy session writes far more than that in an hour, and its
/// last-hour tokens were counted short. Widens by doubling, one small probe a
/// step, then reads once.
pub(super) fn read_back_to(path: &Path, since: i64) -> io::Result<(Vec<u8>, u64)> {
    let size = fs::metadata(path)?.len();
    let mut len = TAIL_BYTES;
    while len < size.min(HOUR_BYTES) {
        let (probe, _) = read_window(path, size - len, 1 << 20)?;
        // Nothing dated here says nothing about the hour: go on.
        if newest_event(&probe).is_some_and(|at| at < since) {
            break;
        }
        len *= 2;
    }
    read_tail(path, len)
}

/// The newest `"timestamp":"..."` in a window. The newest, because a line can
/// carry older times inside it (a file snapshot's).
fn newest_event(buf: &[u8]) -> Option<i64> {
    memchr::memmem::find_iter(buf, TIMESTAMP)
        .filter_map(|i| timestamp_at(&buf[i + TIMESTAMP.len()..]))
        .max()
}

/// The last [`TAIL_BYTES`] of a longer read that began at `start`, and whether
/// it begins mid-line: leak counts are over this much of a log, whatever the
/// hour held.
pub(super) fn recent_part(tail: &[u8], start: u64) -> (&[u8], bool) {
    let skip = tail.len().saturating_sub(TAIL_BYTES as usize);
    (&tail[skip..], start > 0 || skip > 0)
}

pub(super) fn lines(buf: &[u8], skip_first: bool) -> impl DoubleEndedIterator<Item = &[u8]> {
    let mut parts = buf.split(|b| *b == b'\n');
    if skip_first {
        parts.next();
    }
    parts.filter(|line| !line.is_empty())
}

const TIMESTAMP: &[u8] = b"\"timestamp\":\"";

/// The time whose text starts `value`, up to its closing quote.
fn timestamp_at(value: &[u8]) -> Option<i64> {
    let end = value.iter().take(64).position(|b| *b == b'"')?;
    std::str::from_utf8(&value[..end])
        .ok()
        .and_then(parse_iso_to_unix)
}

/// Unix seconds of the last `"timestamp":"..."` near the end of the file. A
/// few huge lines in a row can push it out of the first 64 KB, so the window
/// widens up to the tail size; past that the file counts as idle.
pub(super) fn last_event(path: &Path) -> Option<i64> {
    for len in [PROBE_BYTES, 1 << 20, TAIL_BYTES] {
        let (buf, _) = read_tail(path, len).ok()?;
        // Complete lines only: a record still being written can hold half a
        // timestamp. Walk back past any value that does not parse.
        let mut hay = &buf[..memchr::memrchr(b'\n', &buf).unwrap_or(0)];
        while let Some(i) = memchr::memmem::rfind(hay, TIMESTAMP) {
            let at = timestamp_at(&hay[i + TIMESTAMP.len()..]);
            if at.is_some() {
                return at;
            }
            hay = &hay[..i];
        }
    }
    None
}

/// `.jsonl` files under `root` modified at or after `since` (unix seconds).
pub(super) fn recent_jsonl(root: &Path, since: i64) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(root, since, &mut out, 0);
    out
}

fn walk(dir: &Path, since: i64, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            walk(&path, since, out, depth + 1);
        } else if path.extension().is_some_and(|ext| ext == "jsonl") {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            if modified >= since {
                out.push(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_hour_is_read_whole_and_a_quiet_one_is_not_read_twice() {
        let path = std::env::temp_dir().join(format!("tokai-hour-{}.jsonl", std::process::id()));
        let line = |minute: usize| {
            // Each line carries an older time inside it, as file snapshots do.
            let pad = "x".repeat(200 << 10);
            format!(
                "{{\"timestamp\":\"2026-12-08T{:02}:{:02}:00Z\",\"was\":{{\"timestamp\":\"2026-12-01T00:00:00Z\"}},\"pad\":\"{pad}\"}}\n",
                minute / 60,
                minute % 60
            )
        };
        // Two hours at 200 KB a minute: 12 MB in the last one.
        let log: String = (0..120).map(line).collect();
        fs::write(&path, &log).unwrap();
        let since = parse_iso_to_unix("2026-12-08T01:00:00Z").unwrap();
        let (tail, start) = read_back_to(&path, since).unwrap();
        let text = String::from_utf8(tail.clone()).unwrap();
        assert!(text.contains("T01:00:00Z"), "the hour's first event is cut");
        assert!(start > 0, "the whole log was read for one hour");

        // Leak counts still see 4 MB.
        let (recent, cut) = recent_part(&tail, start);
        assert_eq!(recent.len() as u64, TAIL_BYTES);
        assert!(cut);

        // A quiet hour reads the usual tail.
        let late = parse_iso_to_unix("2026-12-08T01:59:00Z").unwrap();
        assert_eq!(
            read_back_to(&path, late).unwrap().0.len() as u64,
            TAIL_BYTES
        );
        fs::write(&path, line(1)).unwrap();
        let (whole, start) = read_back_to(&path, late).unwrap();
        assert_eq!((whole.len(), start), (line(1).len(), 0));
        assert!(!recent_part(&whole, start).1);
        fs::remove_file(&path).unwrap();
    }
}
