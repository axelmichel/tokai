//! Antigravity CLI (agy): one SQLite file per conversation, rows of protobuf.
//! Each `gen_metadata` row is one model call with its usage; the first step it
//! produced carries the time. Files are opened read-only and resumed from the
//! next unread row, so a refresh reads only new calls.
//!
//! The Active agents card (`active_sessions`) opens only the files changed in
//! its window, takes the last event from the newest steps, and counts the
//! last hour from the newest calls backward.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use rusqlite::types::ValueRef;
use rusqlite::Statement;
use serde::{Deserialize, Serialize};

use super::proto::Message;
use super::sessions::{
    project_name, short_title, ActiveSession, ACTIVE_SECS, HOUR_SECS, MAX_SESSIONS,
};
use super::{add_to, HourBucket, Scan, SourceRead, Tokens, Totals};

const INDEX: &str = "history-agy";
/// 3: a short read no longer cuts the index (#154), so what one cut is read again once.
const VERSION: u32 = 3;
/// A conversation changed this recently may still be writing its steps.
const LIVE_SECS: i64 = 600;
/// The card reads at most this many of a conversation's newest calls.
const ACTIVE_CALLS: i64 = 1000;
/// `step_type` of the person's own message.
const USER_STEP: i64 = 14;

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    files: HashMap<String, Cursor>,
    totals: Totals,
}

/// How far one conversation file has been read.
#[derive(Default, Clone, Serialize, Deserialize)]
struct Cursor {
    /// Modified time and size when last read; an unchanged file is skipped.
    stamp: String,
    /// First `gen_metadata` row not yet counted.
    next_idx: i64,
}

pub(super) fn read(since: i64, now: i64, scan: Scan) -> SourceRead {
    let roots = crate::providers::agy::conversation_dirs();
    if roots.is_empty() {
        return SourceRead::not_set_up("agy", "No Antigravity conversations on this machine.");
    }
    let mut index: Index = scan.load(INDEX, VERSION);
    index.version = VERSION;
    let mut totals = std::mem::take(&mut index.totals).into_map();

    let files: Vec<_> = roots
        .iter()
        .flat_map(|root| recent_conversations(root, since))
        .collect();
    let mut failed = 0;
    for (n, (path, modified, stamp)) in files.iter().enumerate() {
        let key = path.to_string_lossy().to_string();
        let mut cursor = index.files.remove(&key).unwrap_or_default();
        if cursor.stamp != *stamp {
            let live = now - modified < LIVE_SECS;
            match read_file(path, cursor.next_idx, since, live, &mut totals) {
                Ok(next_idx) => {
                    cursor.next_idx = next_idx;
                    // A live file is looked at again next time, even if it then stops changing.
                    cursor.stamp = if live { String::new() } else { stamp.clone() };
                }
                Err(_) => failed += 1,
            }
        }
        index.files.insert(key, cursor);
        // A first scan can take a while; keep progress if Tokai quits midway.
        if n % 100 == 99 {
            index.totals = Totals::from_map(totals.clone(), since);
            scan.save(INDEX, &index);
        }
    }

    let live: std::collections::HashSet<String> = files
        .iter()
        .map(|(p, _, _)| p.to_string_lossy().to_string())
        .collect();
    index.files.retain(|k, _| live.contains(k));
    index.totals = Totals::from_map(totals, since);
    scan.save(INDEX, &index);

    let note = if failed > 0 {
        format!(
            "{} conversations read, {failed} unreadable",
            files.len() - failed
        )
    } else {
        format!("{} conversations read", files.len())
    };
    SourceRead::ok("agy", index.totals.buckets, note)
}

/// `*.db` conversation files changed at or after `since`, with their change
/// time and a stamp (database plus WAL time and size).
fn recent_conversations(root: &Path, since: i64) -> Vec<(PathBuf, i64, String)> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let stat = |path: &Path| {
        let meta = std::fs::metadata(path).ok()?;
        let secs = meta
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_secs() as i64;
        Some((secs, meta.len()))
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "db"))
        .filter_map(|path| {
            let (db_secs, db_len) = stat(&path)?;
            let (wal_secs, wal_len) =
                stat(&PathBuf::from(format!("{}-wal", path.display()))).unwrap_or((0, 0));
            let modified = db_secs.max(wal_secs);
            (modified >= since)
                .then(|| (path, modified, format!("{modified}-{}", db_len + wal_len)))
        })
        .collect()
}

/// What a call's first step says about its time.
enum Step {
    At(i64),
    /// The step row exists but carries no time: it never will.
    Untimed,
    /// The step row is not written yet.
    NotYet,
}

/// One `gen_metadata` row.
enum Call {
    Turn(i64, String, Tokens),
    /// Usage is recorded but its steps are not: a live conversation is still writing.
    Pending,
    /// Nothing to count (no usage, no steps).
    Skip,
}

/// Counts the calls from `from_idx` on and returns the next unread row. In a
/// live conversation, a call whose steps are not written yet holds the cursor back.
/// `totals` changes only on success, so an error keeps calls and cursor in step.
fn read_file(
    path: &Path,
    from_idx: i64,
    since: i64,
    live: bool,
    totals: &mut HashMap<(i64, String), HourBucket>,
) -> rusqlite::Result<i64> {
    let db = super::sqlite::open_read_only(path)?;
    let mut step = db.prepare("SELECT metadata FROM steps WHERE idx = ?1")?;
    let mut calls =
        db.prepare("SELECT idx, data FROM gen_metadata WHERE idx >= ?1 ORDER BY idx")?;
    let mut rows = calls.query([from_idx])?;
    let mut next = from_idx;
    let mut added = Vec::new();
    while let Some(row) = rows.next()? {
        let idx: i64 = row.get(0)?;
        // The column is BLOB, but SQLite lets a row hold TEXT: parse its bytes.
        let data = match row.get_ref(1)? {
            ValueRef::Blob(b) | ValueRef::Text(b) => b,
            _ => &[],
        };
        match parse_call(data, |step_idx| step_time(&mut step, step_idx)) {
            Call::Turn(at, model, tokens) => {
                if at >= since {
                    added.push((at, model, tokens));
                }
            }
            Call::Pending if live => break,
            Call::Pending | Call::Skip => {}
        }
        next = idx + 1;
    }
    for (at, model, tokens) in added {
        add_to(totals, "agy", &model, at, &tokens);
    }
    Ok(next)
}

/// The time of one step, by index.
fn step_time(step: &mut Statement, step_idx: u64) -> Step {
    match step.query_row([step_idx as i64], |r| r.get::<_, Option<Vec<u8>>>(0)) {
        Ok(meta) => meta
            .and_then(|m| Some(Message::parse(&m).sub(1)?.int(1) as i64))
            .filter(|t| *t > 0)
            .map_or(Step::Untimed, Step::At),
        Err(_) => Step::NotYet,
    }
}

/// One model call; `step_time` looks up a step by index.
fn parse_call(data: &[u8], step_time: impl FnOnce(u64) -> Step) -> Call {
    let top = Message::parse(data);
    let (Some(call), Some(first_step)) = (top.sub(1), top.repeated(2).first().copied()) else {
        return Call::Skip;
    };
    let Some(usage) = call.sub(4) else {
        return Call::Skip;
    };
    let at = match step_time(first_step) {
        Step::At(at) => at,
        Step::NotYet => return Call::Pending,
        Step::Untimed => return Call::Skip,
    };
    let model = Some(call.text(19))
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "unknown".into());
    Call::Turn(
        at,
        model,
        Tokens {
            input: usage.int(2),
            output: usage.int(3),
            cache_write: usage.int(4),
            cache_read: usage.int(5),
            requests: 1,
            cents: 0.0,
        },
    )
}

/// Conversations with a step in the last 30 minutes, newest first, and whether
/// the deadline stopped the read.
pub(super) fn active_sessions(now: i64, deadline: Instant) -> (Vec<ActiveSession>, bool) {
    let roots = crate::providers::agy::conversation_dirs();
    let mut sessions = Vec::new();
    // File times only narrow the candidates; the last step inside decides.
    let recent = roots
        .iter()
        .flat_map(|root| recent_conversations(root, now - ACTIVE_SECS));
    for (path, _, _) in recent {
        if Instant::now() > deadline {
            return (sessions, true);
        }
        if let Ok(Some(session)) = active_in(&path, now) {
            sessions.push(session);
        }
    }
    sessions.sort_by_key(|s| std::cmp::Reverse(s.last_at));
    sessions.truncate(MAX_SESSIONS);
    (sessions, false)
}

/// The latest time a step reports (created, then the later stage times).
fn step_secs(meta: &[u8]) -> i64 {
    let meta = Message::parse(meta);
    [1, 6, 7, 8]
        .iter()
        .filter_map(|f| meta.sub(*f))
        .map(|t| t.int(1) as i64)
        .max()
        .unwrap_or(0)
}

fn active_in(path: &Path, now: i64) -> rusqlite::Result<Option<ActiveSession>> {
    let db = super::sqlite::open_read_only(path)?;
    let blob = |sql: &str| -> rusqlite::Result<Vec<Vec<u8>>> {
        db.prepare(sql)?
            .query_map([], |r| {
                Ok(r.get::<_, Option<Vec<u8>>>(0)?.unwrap_or_default())
            })?
            .collect()
    };
    let last_at = blob("SELECT metadata FROM steps ORDER BY idx DESC LIMIT 3")?
        .iter()
        .map(|m| step_secs(m))
        .max()
        .unwrap_or(0);
    if last_at < now - ACTIVE_SECS {
        return Ok(None);
    }
    let started_at = blob("SELECT metadata FROM steps ORDER BY idx LIMIT 1")?
        .first()
        .map_or(0, |m| step_secs(m));
    // The first message of the person: its text is the prompt, its folder the project.
    let first = blob(&format!(
        "SELECT step_payload FROM steps WHERE step_type = {USER_STEP} ORDER BY idx LIMIT 1"
    ))?;
    let input = first
        .first()
        .map(|p| Message::parse(p))
        .and_then(|m| m.sub(19));
    let prompt = input.as_ref().map(|i| i.text(2)).unwrap_or_default();
    let folder = input
        .as_ref()
        .and_then(|i| i.sub(12))
        .map(|w| w.text(12))
        .unwrap_or_default();

    let hour_start = now - HOUR_SECS;
    let mut step = db.prepare("SELECT metadata FROM steps WHERE idx = ?1")?;
    let mut calls = db.prepare("SELECT data FROM gen_metadata ORDER BY idx DESC LIMIT ?1")?;
    let mut rows = calls.query([ACTIVE_CALLS])?;
    let mut hour_tokens = 0;
    // (model, context) of the newest call.
    let mut newest: Option<(String, u64)> = None;
    while let Some(row) = rows.next()? {
        let data: Vec<u8> = row.get::<_, Option<Vec<u8>>>(0)?.unwrap_or_default();
        let Call::Turn(at, model, t) = parse_call(&data, |i| step_time(&mut step, i)) else {
            continue;
        };
        if newest.is_none() {
            newest = Some((model, t.input + t.cache_read + t.cache_write));
        }
        // Calls run in time order, so the first one before the hour ends the count.
        if at < hour_start {
            break;
        }
        hour_tokens += t.input + t.output + t.cache_write;
    }
    let (model, context_tokens) = newest.unwrap_or_default();
    Ok(Some(ActiveSession {
        source: "agy".into(),
        account: String::new(),
        id: path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        title: if prompt.trim().is_empty() {
            "Untitled session".into()
        } else {
            short_title(&prompt)
        },
        project: project_name(Some(folder.strip_prefix("file://").unwrap_or(&folder))),
        model,
        started_at: if started_at > 0 { started_at } else { last_at },
        last_at,
        hour_tokens,
        context_tokens,
        speed: Default::default(),
        leaks: Default::default(),
        agents: Default::default(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }
    fn int_field(field: u64, v: u64) -> Vec<u8> {
        [varint(field << 3), varint(v)].concat()
    }
    fn bytes_field(field: u64, b: &[u8]) -> Vec<u8> {
        [varint(field << 3 | 2), varint(b.len() as u64), b.to_vec()].concat()
    }

    /// A model call: usage (input, output, cache write, cache read) and the steps it made.
    fn call(model: &str, usage: [u64; 4], steps: &[u64]) -> Vec<u8> {
        let usage_msg = [
            int_field(2, usage[0]),
            int_field(3, usage[1]),
            int_field(4, usage[2]),
            int_field(5, usage[3]),
        ]
        .concat();
        let gen = [
            bytes_field(4, &usage_msg),
            bytes_field(19, model.as_bytes()),
        ]
        .concat();
        let packed: Vec<u8> = steps.iter().flat_map(|s| varint(*s)).collect();
        [bytes_field(1, &gen), bytes_field(2, &packed)].concat()
    }

    fn step_meta(seconds: u64) -> Vec<u8> {
        bytes_field(1, &int_field(1, seconds))
    }

    #[test]
    fn each_model_call_is_one_turn_with_the_time_of_its_first_step() {
        let data = call("gemini-3.5-pro", [100, 20, 5, 900], &[7, 8]);
        let Call::Turn(at, model, t) = parse_call(&data, |idx| {
            assert_eq!(idx, 7);
            Step::At(1_796_186_520)
        }) else {
            panic!("a turn");
        };
        assert_eq!((at, model.as_str()), (1_796_186_520, "gemini-3.5-pro"));
        assert_eq!(
            (t.input, t.output, t.cache_write, t.cache_read),
            (100, 20, 5, 900)
        );
        assert_eq!(t.requests, 1);
        assert!(matches!(parse_call(&data, |_| Step::NotYet), Call::Pending));
        assert!(matches!(parse_call(&data, |_| Step::Untimed), Call::Skip));
        assert!(matches!(
            parse_call(&bytes_field(1, &[]), |_| Step::At(1)),
            Call::Skip
        ));
    }

    #[test]
    fn reads_a_conversation_and_resumes_after_the_last_call() {
        let dir = std::env::temp_dir().join(format!("tokai-agy-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("c1.db");
        let _ = std::fs::remove_file(&path);
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, metadata BLOB);
             CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB, size INTEGER);",
        )
        .unwrap();
        let add = |idx: i64, step: i64, seconds: Option<u64>, usage: [u64; 4]| {
            if let Some(s) = seconds {
                db.execute("INSERT INTO steps VALUES (?1, 0, ?2)", (step, step_meta(s)))
                    .unwrap();
            }
            db.execute(
                "INSERT INTO gen_metadata VALUES (?1, ?2, 0)",
                (idx, call("m", usage, &[step as u64])),
            )
            .unwrap();
        };
        add(0, 1, Some(1_796_186_520), [10, 1, 0, 100]);
        add(1, 2, Some(1_796_186_530), [20, 2, 0, 200]);
        add(2, 3, None, [30, 3, 0, 300]); // steps not written yet

        let mut totals = HashMap::new();
        // Live file: the unfinished call holds the cursor back.
        let next = read_file(&path, 0, 0, true, &mut totals).unwrap();
        assert_eq!(next, 2);
        let sum = |t: &HashMap<(i64, String), HourBucket>| {
            t.values()
                .fold((0, 0), |a, b| (a.0 + b.input, a.1 + b.requests))
        };
        assert_eq!(sum(&totals), (30, 2));

        // The steps arrive; the next read adds only the third call.
        db.execute(
            "INSERT INTO steps VALUES (3, 0, ?1)",
            [step_meta(1_796_186_540)],
        )
        .unwrap();
        let next = read_file(&path, next, 0, true, &mut totals).unwrap();
        assert_eq!(next, 3);
        assert_eq!(sum(&totals), (60, 3));

        // A call whose step has no time never will: skipped, even while live.
        db.execute("INSERT INTO steps VALUES (4, 0, NULL)", [])
            .unwrap();
        db.execute(
            "INSERT INTO gen_metadata VALUES (3, ?1, 0)",
            [call("m", [40, 4, 0, 400], &[4])],
        )
        .unwrap();
        let next = read_file(&path, next, 0, true, &mut totals).unwrap();
        assert_eq!(next, 4);
        assert_eq!(sum(&totals), (60, 3));

        // Calls older than the window are skipped.
        let mut old = HashMap::new();
        read_file(&path, 0, 1_796_186_535, false, &mut old).unwrap();
        assert_eq!(sum(&old), (30, 1));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_later_row_never_adds_the_earlier_calls_again() {
        let dir = std::env::temp_dir().join(format!("tokai-agy-h02-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("c1.db");
        let _ = std::fs::remove_file(&path);
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, metadata BLOB);
             CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB, size INTEGER);",
        )
        .unwrap();
        db.execute(
            "INSERT INTO steps VALUES (1, 0, ?1)",
            [step_meta(1_796_186_520)],
        )
        .unwrap();
        db.execute(
            "INSERT INTO gen_metadata VALUES (0, ?1, 0)",
            [call("m", [100, 0, 0, 0], &[1])],
        )
        .unwrap();
        // A TEXT value in the BLOB column.
        db.execute("INSERT INTO gen_metadata VALUES (1, 'not protobuf', 0)", [])
            .unwrap();
        drop(db);

        let mut totals = HashMap::new();
        let mut next = 0;
        for _ in 0..3 {
            if let Ok(n) = read_file(&path, next, 0, false, &mut totals) {
                next = n;
            }
        }
        let input: u64 = totals.values().map(|b| b.input).sum();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(input, 100, "earlier calls were added again on each retry");
    }

    #[test]
    fn an_active_conversation_gives_prompt_folder_model_hour_and_context() {
        let dir = std::env::temp_dir().join(format!("tokai-agy-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = 1_800_000_000_i64;
        let make = |name: &str, last_age: i64| {
            let path = dir.join(name);
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE steps (idx INTEGER PRIMARY KEY, step_type INTEGER, metadata BLOB, step_payload BLOB);
                 CREATE TABLE gen_metadata (idx INTEGER PRIMARY KEY, data BLOB, size INTEGER);",
            )
            .unwrap();
            let secs = |age: i64| (now - age) as u64;
            let prompt = bytes_field(
                19,
                &[
                    bytes_field(2, b"Fix   the\nlogin bug"),
                    bytes_field(12, &bytes_field(12, b"file:///work/my-app")),
                ]
                .concat(),
            );
            db.execute(
                "INSERT INTO steps VALUES (0, ?1, ?2, ?3)",
                (USER_STEP, step_meta(secs(7200)), prompt),
            )
            .unwrap();
            // Three calls: before the hour, then two inside it (steps 1, 2, 3).
            for (idx, age, usage) in [
                (1, 5000, [999, 1, 0, 0]),
                (2, 600.max(last_age + 10), [10, 20, 5, 4000]),
                (3, last_age, [30, 40, 6, 9000]),
            ] {
                db.execute(
                    "INSERT INTO steps VALUES (?1, 0, ?2, NULL)",
                    (idx, step_meta(secs(age))),
                )
                .unwrap();
                db.execute(
                    "INSERT INTO gen_metadata VALUES (?1, ?2, 0)",
                    (idx, call("gemini-x", usage, &[idx as u64])),
                )
                .unwrap();
            }
            path
        };

        let live = make("live.db", 60);
        let s = active_in(&live, now).unwrap().expect("active");
        assert_eq!(
            (
                s.id.as_str(),
                s.title.as_str(),
                s.project.as_str(),
                s.model.as_str()
            ),
            ("live", "Fix the login bug", "my-app", "gemini-x")
        );
        // In the hour: (10+20+5) + (30+40+6); the call before the hour is not counted.
        assert_eq!(s.hour_tokens, 35 + 76);
        assert_eq!(s.context_tokens, 30 + 9000 + 6);
        assert_eq!((s.started_at, s.last_at), (now - 7200, now - 60));

        // Its last step is older than the window: idle, whatever the file time says.
        let idle = make("idle.db", 4000);
        assert!(active_in(&idle, now).unwrap().is_none());
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names.len(),
            2,
            "the reads left no -wal/-shm behind: {names:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
