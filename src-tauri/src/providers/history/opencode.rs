//! OpenCode sessions: one SQLite file, `opencode.db`, opened read-only. Each
//! assistant message carries its model and token counts once; the step-finish
//! parts repeat those numbers, so they are not added again. The message table
//! is small next to the whole file (the tool outputs), so each read scans just
//! the messages inside the window.
//!
//! The Active agents card (`active_sessions`) reads only the sessions updated in
//! its window, and each one through the `(session_id, time_created)` index.

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use rusqlite::types::ValueRef;
use rusqlite::Connection;
use serde::Deserialize;

use super::sessions::{
    project_name, short_title, ActiveSession, ACTIVE_SECS, HOUR_SECS, MAX_SESSIONS,
};
use super::{add_to, HourBucket, SourceRead, Tokens};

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

#[derive(Deserialize)]
struct Time {
    created: Option<f64>,
}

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

pub(super) fn read(since: i64, _now: i64) -> SourceRead {
    let path = match crate::providers::opencode::db_path() {
        Ok(path) if path.is_file() => path,
        _ => return SourceRead::not_set_up("opencode", "No OpenCode history on this machine."),
    };
    match read_db(&path, since) {
        Ok((buckets, replies)) => SourceRead::ok(
            "opencode",
            buckets,
            format!("{replies} assistant replies read"),
        ),
        Err(err) => SourceRead::error("opencode", &format!("could not read opencode.db: {err}")),
    }
}

fn read_db(path: &Path, since: i64) -> rusqlite::Result<(Vec<HourBucket>, u64)> {
    let db = super::sqlite::open_read_only(path)?;
    let mut query =
        db.prepare("SELECT time_created, data FROM message WHERE time_created >= ?1")?;
    let mut rows = query.query([since * 1000])?;
    let mut totals: HashMap<(i64, String), HourBucket> = HashMap::new();
    let mut replies = 0;
    while let Some(row) = rows.next()? {
        let created: i64 = row.get(0)?;
        let raw = match row.get_ref(1)? {
            ValueRef::Text(b) | ValueRef::Blob(b) => b,
            _ => continue,
        };
        if let Some((at, model, tokens)) = parse(raw, created) {
            if at >= since {
                add_to(&mut totals, "opencode", &model, at, &tokens);
                replies += 1;
            }
        }
    }
    Ok((totals.into_values().collect(), replies))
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

fn active_in(
    db: &Connection,
    now: i64,
    deadline: Instant,
) -> rusqlite::Result<(Vec<ActiveSession>, bool)> {
    let since = now - ACTIVE_SECS;
    let mut list = db.prepare(
        "SELECT id, title, directory, time_created FROM session
         WHERE time_updated >= ?1 ORDER BY time_updated DESC",
    )?;
    let mut last_message = db.prepare(
        "SELECT time_created FROM message WHERE session_id = ?1 ORDER BY time_created DESC LIMIT 1",
    )?;
    let mut hour = db.prepare(
        "SELECT time_created, data FROM message WHERE session_id = ?1 AND time_created >= ?2",
    )?;
    let mut first_parts = db.prepare(
        "SELECT data FROM part WHERE message_id =
           (SELECT id FROM message WHERE session_id = ?1 ORDER BY time_created, id LIMIT 1)
         ORDER BY id LIMIT 5",
    )?;
    let mut rows = list.query([since * 1000])?;
    let mut sessions = Vec::new();
    while let Some(row) = rows.next()? {
        if Instant::now() > deadline {
            return Ok((sessions, true));
        }
        let (id, title, dir, created): (String, String, String, i64) =
            (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
        // The session row is touched by edits too; its last message decides.
        let last_ms: Option<i64> = last_message.query_row([&id], |r| r.get(0)).ok();
        let Some(last_at) = last_ms.map(|ms| ms / 1000).filter(|at| *at >= since) else {
            continue;
        };

        let hour_start = now - HOUR_SECS;
        let mut hour_tokens = 0;
        // (time, model, context) of the newest reply.
        let mut newest: Option<(i64, String, u64)> = None;
        let mut replies = hour.query((&id, hour_start * 1000))?;
        while let Some(reply) = replies.next()? {
            let created: i64 = reply.get(0)?;
            let (ValueRef::Text(raw) | ValueRef::Blob(raw)) = reply.get_ref(1)? else {
                continue;
            };
            let Some((at, model, t)) = parse(raw, created) else {
                continue;
            };
            hour_tokens += t.input + t.output + t.cache_write;
            if newest.as_ref().is_none_or(|n| at >= n.0) {
                newest = Some((at, model, t.input + t.cache_read + t.cache_write));
            }
        }
        let (_, model, context_tokens) = newest.unwrap_or_default();

        // A new session is named "New session - <time>" until OpenCode titles it.
        let title = if title.trim().is_empty() || title.starts_with("New session - ") {
            first_prompt(&mut first_parts, &id)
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
            leaks: Default::default(),
            agents: Default::default(),
        });
    }
    sessions.sort_by_key(|s| std::cmp::Reverse(s.last_at));
    sessions.truncate(MAX_SESSIONS);
    Ok((sessions, false))
}

/// The first text part of the session's first message, cut short.
fn first_prompt(parts: &mut rusqlite::Statement, session_id: &str) -> String {
    #[derive(Deserialize)]
    struct Part {
        #[serde(rename = "type")]
        kind: Option<String>,
        text: Option<String>,
    }
    let found = parts
        .query_map([session_id], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|rows| {
            rows.flatten()
                .filter_map(|raw| serde_json::from_str::<Part>(&raw).ok())
                .filter(|p| p.kind.as_deref() == Some("text"))
                .filter_map(|p| p.text)
                .find(|t| !t.trim().is_empty())
        });
    found.map_or_else(|| "Untitled session".into(), |t| short_title(&t))
}

/// (unix seconds, "provider/model", tokens) for one assistant message with usage.
fn parse(raw: &[u8], created_ms: i64) -> Option<(i64, String, Tokens)> {
    let message: Message = serde_json::from_slice(raw).ok()?;
    if message.role.as_deref() != Some("assistant") {
        return None;
    }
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
    let at_ms = message
        .time
        .and_then(|t| t.created)
        .map_or(created_ms, |ms| ms as i64);
    let model = match (
        message.provider_id.filter(|p| !p.is_empty()),
        message.model_id.filter(|m| !m.is_empty()),
    ) {
        (Some(provider), Some(model)) => format!("{provider}/{model}"),
        (None, Some(model)) => model,
        _ => "unknown".into(),
    };
    Some((at_ms / 1000, model, tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let (buckets, replies) = read_db(&path, 1_796_000_000).unwrap();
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
}
