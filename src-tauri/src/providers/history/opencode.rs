//! OpenCode sessions: one SQLite file, `opencode.db`, opened read-only. It holds
//! the tables of OpenCode 1, of OpenCode 2, or both (`opencode_tables.rs`). Each
//! assistant message carries its model and token counts once; OpenCode 1's
//! step-finish parts repeat those numbers, so they are not added again. The
//! message tables are small next to the whole file (the tool outputs), so each
//! read scans just the messages inside the window.
//!
//! The Active agents card (`active_sessions`) reads only the sessions updated in
//! its window, and each one through the `(session_id, time_created)` index.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

use rusqlite::types::ValueRef;
use rusqlite::Connection;
use serde::Deserialize;

use super::opencode_tables::{Tables, COMPACTION, V1};
use super::sessions::{
    project_name, short_title, ActiveSession, ACTIVE_SECS, HOUR_SECS, MAX_SESSIONS,
};
use super::speed::{self, Speed, Turn, BURN_SECS};
use super::work::{self, Span};
use super::{add_to, HourBucket, Scan, SourceRead, Tokens};

/// The `data` of a row, as OpenCode 1 writes it.
#[derive(Deserialize)]
struct Message {
    role: Option<String>,
    #[serde(rename = "modelID")]
    model_id: Option<String>,
    #[serde(rename = "providerID")]
    provider_id: Option<String>,
    tokens: Option<Usage>,
    time: Option<Time>,
}

/// As OpenCode 2 writes it: the row's type says whose message it is.
#[derive(Deserialize)]
struct MessageV2 {
    model: Option<ModelV2>,
    tokens: Option<Usage>,
    time: Option<Time>,
}

#[derive(Deserialize)]
struct ModelV2 {
    id: Option<String>,
    #[serde(rename = "providerID")]
    provider_id: Option<String>,
}

#[derive(Deserialize)]
struct Time {
    created: Option<f64>,
    /// When the model stopped writing, before its tools finished (OpenCode 2 only).
    streamed: Option<f64>,
    /// When the reply was finished: the message row times its own turn.
    completed: Option<f64>,
}

/// `output` leaves reasoning out in both versions.
#[derive(Deserialize)]
struct Usage {
    input: Option<f64>,
    output: Option<f64>,
    reasoning: Option<f64>,
    cache: Option<Cache>,
}

#[derive(Deserialize)]
struct Cache {
    read: Option<f64>,
    write: Option<f64>,
}

/// OpenCode's own replies, plus OpenCode Go/Zen replies made through pi
/// (`pi.rs`): both draw on the same plan meters.
pub(super) fn read(since: i64, _now: i64, scan: Scan) -> SourceRead {
    let pi = super::pi::read_opencode(since, scan);
    let path = crate::providers::opencode::db_path()
        .ok()
        .filter(|path| path.is_file());
    let (mut buckets, mut notes, mut work) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(path) = &path {
        match read_db(path, since) {
            Ok(None) => {}
            Ok(Some((db, spans, replies))) => {
                (buckets, work) = (db, spans);
                notes.push(format!("{replies} assistant replies read"));
            }
            Err(err) if pi.is_none() => {
                return SourceRead::error("opencode", &format!("could not read opencode.db: {err}"))
            }
            Err(err) => notes.push(format!("could not read opencode.db: {err}")),
        }
    }
    if let Some((pi_buckets, files)) = pi {
        buckets.extend(pi_buckets);
        notes.push(format!("{files} pi sessions read"));
    }
    if notes.is_empty() {
        return SourceRead::not_set_up("opencode", "No OpenCode history on this machine.");
    }
    SourceRead {
        work,
        ..SourceRead::ok("opencode", buckets, notes.join(", "))
    }
}

pub(super) type Replies = (Vec<HourBucket>, Vec<Span>, u64);

/// None when the database holds no OpenCode sessions, of either version.
pub(super) fn read_db(path: &Path, since: i64) -> rusqlite::Result<Option<Replies>> {
    let db = super::sqlite::open_read_only(path)?;
    let Some(tables) = Tables::of(&db)? else {
        return Ok(None);
    };
    let mut query = db.prepare(&tables.replies(false))?;
    let mut rows = query.query([since * 1000])?;
    let mut totals: HashMap<(i64, String), HourBucket> = HashMap::new();
    let (mut work, mut replies) = (Vec::new(), 0);
    while let Some(row) = rows.next()? {
        let created: i64 = row.get(0)?;
        let Some(message) = assistant(row)? else {
            continue;
        };
        work.extend(worked(&message));
        if let Some((at, model, tokens, turn)) = parse(message, created) {
            if at >= since {
                add_to(&mut totals, "opencode", &model, at, &tokens);
                if let Some(t) = turn {
                    speed::add_timed(&mut totals, "opencode", &model, at, (t.output, t.ms));
                }
                replies += 1;
            }
        }
    }
    Ok(Some((totals.into_values().collect(), work, replies)))
}

/// The assistant message in a row of `Tables::replies`; None for a user's or an unreadable one.
fn assistant(row: &rusqlite::Row) -> rusqlite::Result<Option<Message>> {
    let (ValueRef::Text(raw) | ValueRef::Blob(raw)) = row.get_ref(1)? else {
        return Ok(None);
    };
    Ok(message(row.get_ref(2)?.as_str()?, raw))
}

fn message(kind: &str, raw: &[u8]) -> Option<Message> {
    if kind == V1 {
        let message: Message = serde_json::from_slice(raw).ok()?;
        return (message.role.as_deref() == Some("assistant")).then_some(message);
    }
    let MessageV2 {
        model,
        tokens,
        time,
    } = serde_json::from_slice(raw).ok()?;
    let (model_id, provider_id) = model.map_or((None, None), |m| (m.id, m.provider_id));
    Some(Message {
        role: None,
        model_id,
        provider_id,
        tokens,
        time,
    })
}

/// When one assistant message was at work: it runs its own tools before it completes.
fn worked(message: &Message) -> Option<Span> {
    let time = message.time.as_ref()?;
    work::timed(time.created? as i64 / 1000, time.completed? as i64 / 1000)
}

/// Sessions (sub-agents too: each is an agent running) with a message in the
/// last 30 minutes, newest first, and whether the deadline stopped the read.
pub(super) fn active_sessions(now: i64, deadline: Instant) -> (Vec<ActiveSession>, bool) {
    let Ok(path) = crate::providers::opencode::db_path() else {
        return (Vec::new(), false);
    };
    if !path.is_file() {
        return (Vec::new(), false);
    }
    super::sqlite::open_read_only(&path)
        .and_then(|db| active_in(&db, now, deadline))
        .unwrap_or_default()
}

pub(super) fn active_in(
    db: &Connection,
    now: i64,
    deadline: Instant,
) -> rusqlite::Result<(Vec<ActiveSession>, bool)> {
    let since = now - ACTIVE_SECS;
    let Some(tables) = Tables::of(db)? else {
        return Ok((Vec::new(), false));
    };
    let mut list = db.prepare(&tables.sessions())?;
    let mut last_message = db.prepare(&tables.last_message())?;
    let mut hour = db.prepare(&tables.replies(true))?;
    let mut seen = HashSet::new();
    let mut rows = list.query([since * 1000])?;
    let mut sessions = Vec::new();
    while let Some(row) = rows.next()? {
        if Instant::now() > deadline {
            return Ok((sessions, true));
        }
        let (id, title, dir, created): (String, Option<String>, String, i64) =
            (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
        if !seen.insert(id.clone()) {
            continue;
        }
        // The session row is touched by edits too; its last message decides.
        let last_ms: Option<i64> = last_message.query_row([&id], |r| r.get(0))?;
        let Some(last_at) = last_ms.map(|ms| ms / 1000).filter(|at| *at >= since) else {
            continue;
        };

        let hour_start = now - HOUR_SECS;
        let mut hour_tokens = 0;
        let (mut turns, mut burn) = (Vec::new(), 0);
        // (time, model, context) of the newest reply.
        let mut newest: Option<(i64, String, u64)> = None;
        let mut replies = hour.query((hour_start * 1000, &id))?;
        while let Some(reply) = replies.next()? {
            let created: i64 = reply.get(0)?;
            let Some((at, model, t, turn)) =
                assistant(reply)?.and_then(|message| parse(message, created))
            else {
                continue;
            };
            hour_tokens += t.input + t.output + t.cache_write;
            turns.extend(turn);
            if at >= now - BURN_SECS {
                burn += t.input + t.output + t.cache_write;
            }
            // A compaction read the context it then replaced.
            let compaction = reply.get_ref(2)?.as_str()? == COMPACTION;
            if !compaction && newest.as_ref().is_none_or(|n| at >= n.0) {
                newest = Some((at, model, t.input + t.cache_read + t.cache_write));
            }
        }
        let (_, model, context_tokens) = newest.unwrap_or_default();

        // A new session is named "New session - <time>", or nothing by
        // OpenCode 2, until it gets its title.
        let title = title.unwrap_or_default();
        let title = if title.trim().is_empty() || title.starts_with("New session - ") {
            first_prompt(db, &tables, &id)
        } else {
            short_title(&title)
        };
        sessions.push(ActiveSession {
            source: "opencode".into(),
            account: String::new(),
            id,
            title,
            project: project_name(Some(&dir)),
            model,
            started_at: created / 1000,
            last_at,
            hour_tokens,
            context_tokens,
            speed: Speed::of(&turns, burn),
            leaks: Default::default(),
            agents: Default::default(),
        });
    }
    sessions.sort_by_key(|s| std::cmp::Reverse(s.last_at));
    sessions.truncate(MAX_SESSIONS);
    Ok((sessions, false))
}

/// The first text of the session's first prompt, cut short.
fn first_prompt(db: &Connection, tables: &Tables, session_id: &str) -> String {
    /// A part of OpenCode 1 says it is text; a user message of OpenCode 2 just has one.
    #[derive(Deserialize)]
    struct Prompt {
        #[serde(rename = "type")]
        kind: Option<String>,
        text: Option<String>,
    }
    let texts = |sql: &str| -> rusqlite::Result<Vec<String>> {
        let mut query = db.prepare_cached(sql)?;
        let rows = query.query_map([session_id], |r| r.get(0))?;
        rows.collect()
    };
    tables
        .first_prompts()
        .into_iter()
        .flat_map(|sql| texts(sql).unwrap_or_default())
        .filter_map(|raw| serde_json::from_str::<Prompt>(&raw).ok())
        .filter(|p| p.kind.as_deref().is_none_or(|kind| kind == "text"))
        .filter_map(|p| p.text)
        .find(|t| !t.trim().is_empty())
        .map_or_else(|| "Untitled session".into(), |t| short_title(&t))
}

/// (unix seconds, "provider/model", tokens, timed turn) for one assistant message with usage.
fn parse(message: Message, created_ms: i64) -> Option<(i64, String, Tokens, Option<Turn>)> {
    let usage = message.tokens?;
    let count = |v: Option<f64>| v.filter(|n| *n > 0.0).unwrap_or(0.0) as u64;
    let tokens = Tokens {
        input: count(usage.input),
        // Reasoning tokens are billed as output.
        output: count(usage.output) + count(usage.reasoning),
        cache_read: count(usage.cache.as_ref().and_then(|c| c.read)),
        cache_write: count(usage.cache.as_ref().and_then(|c| c.write)),
        requests: 1,
        cents: 0.0,
    };
    if tokens.input + tokens.output + tokens.cache_read + tokens.cache_write == 0 {
        return None;
    }
    let time = message.time.as_ref();
    let at_ms = time
        .and_then(|t| t.created)
        .map_or(created_ms, |ms| ms as i64);
    let turn = time
        .and_then(|t| t.streamed.or(t.completed))
        .and_then(|end| Turn::new(at_ms, end as i64, tokens.output));
    let model = match (
        message.provider_id.filter(|p| !p.is_empty()),
        message.model_id.filter(|m| !m.is_empty()),
    ) {
        (Some(provider), Some(model)) => format!("{provider}/{model}"),
        (None, Some(model)) => model,
        _ => "unknown".into(),
    };
    Some((at_ms / 1000, model, tokens, turn))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_reply_times_its_own_turn() {
        let done = br#"{"role":"assistant","modelID":"m","tokens":{"input":10,"output":900,"reasoning":100},"time":{"created":1796186520000,"completed":1796186540000}}"#;
        let (_, _, tokens, turn) = parse(message(V1, done).unwrap(), 0).unwrap();
        assert_eq!(tokens.output, 1000, "reasoning is OpenCode output too");
        assert_eq!(turn.map(|t| (t.output, t.ms)), Some((1000, 20_000)));
        let writing = br#"{"role":"assistant","modelID":"m","tokens":{"output":900},"time":{"created":1796186520000}}"#;
        assert_eq!(parse(message(V1, writing).unwrap(), 0).unwrap().3, None);
    }

    #[test]
    fn counts_each_assistant_message_once_and_ignores_the_rest() {
        let dir = std::env::temp_dir().join(format!("tokai-opencode-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("opencode.db");
        let _ = std::fs::remove_file(&path);
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(
                r#"CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT, time_created INTEGER, time_updated INTEGER, data TEXT);
                CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT, data TEXT);
                INSERT INTO message VALUES ('m1','s',1796186520608,1796186528982,
                  '{"role":"assistant","modelID":"deepseek-v4.1-flash","providerID":"opencode-go","tokens":{"total":40524,"input":38728,"output":4,"reasoning":6,"cache":{"write":3,"read":1792}},"time":{"created":1796186520608}}');
                INSERT INTO message VALUES ('m2','s',1796186600000,1796186600000,'{"role":"user","time":{"created":1796186600000}}');
                INSERT INTO message VALUES ('m3','s',1796186700000,1796186700000,'{"role":"assistant","modelID":"x","tokens":{"input":0,"output":0,"cache":{"read":0,"write":0}}}');
                INSERT INTO message VALUES ('old','s',1000000,1000000,'{"role":"assistant","modelID":"x","tokens":{"input":9}}');
                INSERT INTO message VALUES ('bad','s',1796186800000,1796186800000,'not json');
                INSERT INTO part VALUES ('p1','m1','{"type":"step-finish","tokens":{"input":38728,"output":4}}');"#,
            )
            .unwrap();
        }
        let (buckets, _, replies) = read_db(&path, 1_796_000_000).unwrap().unwrap();
        assert_eq!(
            replies, 1,
            "user, empty, old and unreadable rows add nothing"
        );
        assert_eq!(buckets.len(), 1);
        let b = &buckets[0];
        assert_eq!(b.model, "opencode-go/deepseek-v4.1-flash");
        assert_eq!(
            (b.input, b.output, b.cache_read, b.cache_write, b.requests),
            (38728, 10, 1792, 3, 1)
        );
        assert_eq!(
            b.hour,
            1_796_186_520 - 1_796_186_520 % super::super::BUCKET_SECS
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn active_sessions_read_only_the_window_with_title_model_and_context() {
        let dir = std::env::temp_dir().join(format!("tokai-opencode-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("opencode.db");
        let _ = std::fs::remove_file(&path);
        let now = 1_800_000_000_i64;
        let ms = |secs: i64| (now - secs) * 1000;
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE session (id TEXT PRIMARY KEY, title TEXT, directory TEXT, time_created INTEGER, time_updated INTEGER);
                 CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT, time_created INTEGER, time_updated INTEGER, data TEXT);
                 CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT, data TEXT);",
            )
            .unwrap();
            let reply = |id: &str, ses: &str, age: i64, input: u64, read: u64, write: u64| {
                db.execute(
                    "INSERT INTO message VALUES (?1, ?2, ?3, ?3, ?4)",
                    (
                        id,
                        ses,
                        ms(age),
                        format!(r#"{{"role":"assistant","modelID":"m","providerID":"p","tokens":{{"input":{input},"output":10,"cache":{{"read":{read},"write":{write}}}}}}}"#),
                    ),
                )
                .unwrap();
            };
            // Named session: an old reply (outside the hour) and two in the hour.
            db.execute(
                "INSERT INTO session VALUES ('named','Fix the login bug','/work/my-app',?1,?2)",
                (ms(7200), ms(60)),
            )
            .unwrap();
            reply("a0", "named", 5000, 999, 0, 0);
            reply("a1", "named", 600, 100, 4000, 20);
            reply("a2", "named", 60, 200, 9000, 30);
            // Untitled session: the first prompt names it.
            db.execute(
                "INSERT INTO session VALUES ('fresh','New session - 2026-12-07','/work/api',?1,?2)",
                (ms(300), ms(200)),
            )
            .unwrap();
            db.execute(
                "INSERT INTO message VALUES ('u1','fresh',?1,?1,'{\"role\":\"user\"}')",
                [ms(300)],
            )
            .unwrap();
            db.execute("INSERT INTO part VALUES ('p1','u1','{\"type\":\"text\",\"text\":\"Add   the retry\\nqueue\"}')", []).unwrap();
            reply("f1", "fresh", 200, 5, 0, 0);
            // Session row touched recently, but its last message is old: idle.
            db.execute(
                "INSERT INTO session VALUES ('idle','x','/a',?1,?2)",
                (ms(9000), ms(10)),
            )
            .unwrap();
            reply("i1", "idle", 5000, 1, 0, 0);
            // Session row older than the window: not even listed.
            db.execute(
                "INSERT INTO session VALUES ('old','x','/a',?1,?1)",
                [ms(90_000)],
            )
            .unwrap();
            reply("o1", "old", 90_000, 1, 0, 0);
        }
        let db = crate::providers::history::sqlite::open_read_only(&path).unwrap();
        let (found, partial) =
            active_in(&db, now, Instant::now() + std::time::Duration::from_secs(5)).unwrap();
        assert!(!partial);
        let ids: Vec<_> = found.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["named", "fresh"]);
        let named = &found[0];
        assert_eq!(
            (
                named.title.as_str(),
                named.project.as_str(),
                named.model.as_str()
            ),
            ("Fix the login bug", "my-app", "p/m")
        );
        // In the hour: (100+10+20) + (200+10+30); the reply before the hour is not counted.
        assert_eq!(named.hour_tokens, 130 + 240);
        assert_eq!(named.context_tokens, 200 + 9000 + 30);
        assert_eq!((named.started_at, named.last_at), (now - 7200, now - 60));
        assert_eq!(found[1].title, "Add the retry queue");

        // A past deadline returns what it has and says so.
        let (none, partial) =
            active_in(&db, now, Instant::now() - std::time::Duration::from_secs(1)).unwrap();
        assert!(none.is_empty() && partial);
        drop(db);
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["opencode.db"], "the read left no -wal/-shm behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_message_is_work_from_its_start_to_its_end() {
        let span_of = |role: &str, time: &str| {
            let raw = format!(r#"{{"role":"{role}","time":{time}}}"#);
            message(V1, raw.as_bytes()).and_then(|m| worked(&m))
        };
        let done = r#"{"created":1796186500000,"completed":1796186560000}"#;
        let span = Some((1_796_186_500, 1_796_186_560));
        assert_eq!(span_of("assistant", done), span);
        assert_eq!(span_of("user", done), None);
        // Still being written: counted once it ends.
        assert_eq!(span_of("assistant", r#"{"created":1796186500000}"#), None);
    }
}
