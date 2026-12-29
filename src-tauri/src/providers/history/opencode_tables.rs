//! Which session tables an `opencode.db` holds, and the queries over them.
//!
//! OpenCode 1 keeps `session`, `message` and `part`; OpenCode 2 keeps
//! `session_v2` and `session_message` in the same file. The tables decide, not
//! a version number, because one file can hold both: OpenCode 2 copies the
//! sessions over one at a time, newest first, and leaves the old tables where
//! they are, where OpenCode 1 can go on writing.
//!
//! A copied reply keeps its id and its token counts, so a reply is one id and
//! the `message` row wins. That row also has what the move loses: the exact end
//! time, and the tokens of compactions and of dropped replies.

use std::collections::HashSet;

use rusqlite::Connection;

/// Marks a row of OpenCode 1's `message`; a `session_message` row carries its own type.
pub(super) const V1: &str = "v1";
/// OpenCode 2's row for a summary of the session so far, with its own tokens.
pub(super) const COMPACTION: &str = "compaction";

const KNOWN: [&str; 4] = ["message", "session", "session_message", "session_v2"];

/// The names of a database's tables.
pub(super) struct Tables(HashSet<String>);

impl Tables {
    /// None when the database holds none of the session tables of either version.
    pub(super) fn of(db: &Connection) -> rusqlite::Result<Option<Self>> {
        let mut names = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?;
        let found = names
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let found = Self(found);
        Ok(KNOWN.iter().any(|name| found.has(name)).then_some(found))
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains(name)
    }

    /// (time_created, data, kind) of every row that can carry tokens from ?1
    /// (unix ms) on, each reply once; `one_session` keeps those of session ?2.
    pub(super) fn replies(&self, one_session: bool) -> String {
        let scope = if one_session {
            "m.time_created >= ?1 AND m.session_id = ?2"
        } else {
            "m.time_created >= ?1"
        };
        let mut parts = Vec::new();
        // Sessions without their messages are a layout Tokai does not know:
        // the query then fails and names the missing table.
        if self.has("message") || !self.has("session_message") {
            parts.push(format!(
                "SELECT m.time_created, m.data, '{V1}' FROM message m WHERE {scope}"
            ));
        }
        if self.has("session_message") {
            // `+type`: the time and session indexes narrow the read, not the type.
            let mut query = format!(
                "SELECT m.time_created, m.data, m.type FROM session_message m
                 WHERE {scope} AND +m.type IN ('assistant', '{COMPACTION}')"
            );
            if self.has("message") {
                // OpenCode 1 had a `session_message` too, for a while with
                // copies under other ids: there a session's `message` rows
                // stand for all of it, as they do when OpenCode 2 moves it.
                query.push_str(if self.has("session_v2") {
                    " AND NOT EXISTS (SELECT 1 FROM message o WHERE o.id = m.id)"
                } else {
                    " AND NOT EXISTS (SELECT 1 FROM message o WHERE o.session_id = m.session_id)"
                });
            }
            if self.has("session_v2") {
                // A fork starts with copies of its parent's replies, under new
                // ids but with their first times, which are before the fork's own.
                query.push_str(
                    " AND NOT EXISTS (SELECT 1 FROM session_v2 s WHERE s.id = m.session_id
                       AND s.fork_session_id IS NOT NULL AND m.time_created < s.time_created)",
                );
            }
            parts.push(query);
        }
        parts.join(" UNION ALL ")
    }

    /// (id, title, directory, time_created) of the sessions touched since ?1
    /// (unix ms), newest first. A moved session is in both tables, so its id
    /// can come twice.
    pub(super) fn sessions(&self) -> String {
        let from = |table: &str| {
            format!(
                "SELECT id, title, directory, time_created, time_updated FROM {table}
                 WHERE time_updated >= ?1"
            )
        };
        let mut parts = Vec::new();
        if self.has("session_v2") {
            parts.push(from("session_v2"));
        }
        if self.has("session") || !self.has("session_v2") {
            parts.push(from("session"));
        }
        format!("{} ORDER BY time_updated DESC", parts.join(" UNION ALL "))
    }

    /// When session ?1 got its last message, unix ms; NULL without one.
    pub(super) fn last_message(&self) -> String {
        let from = |table: &str| {
            format!("SELECT max(time_created) AS at FROM {table} WHERE session_id = ?1")
        };
        let mut parts = Vec::new();
        if self.has("message") || !self.has("session_message") {
            parts.push(from("message"));
        }
        if self.has("session_message") {
            parts.push(from("session_message"));
        }
        format!("SELECT max(at) FROM ({})", parts.join(" UNION ALL "))
    }

    /// The JSON of what can hold the first prompt of session ?1, each version's
    /// with a `text`: the first parts of OpenCode 1's first message, and
    /// OpenCode 2's first user message.
    pub(super) fn first_prompts(&self) -> Vec<&'static str> {
        let mut queries = Vec::new();
        if self.has("message") && self.has("part") {
            queries.push(
                "SELECT data FROM part WHERE message_id =
                   (SELECT id FROM message WHERE session_id = ?1 ORDER BY time_created, id LIMIT 1)
                 ORDER BY id LIMIT 5",
            );
        }
        if self.has("session_message") {
            queries.push(
                "SELECT data FROM session_message WHERE session_id = ?1 AND type = 'user'
                 ORDER BY time_created, id LIMIT 1",
            );
        }
        queries
    }
}

#[cfg(test)]
mod tests {
    //! `opencode.rs` over databases of OpenCode 1, OpenCode 2 and both, built
    //! from the table definitions the real programs create.

    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::providers::history::opencode::{active_in, read_db, Replies};
    use crate::providers::history::sessions::ActiveSession;
    use crate::providers::history::{HourBucket, BUCKET_SECS};

    const V1_SQL: &str = include_str!("fixtures/opencode_v1.sql");
    const V2_SQL: &str = include_str!("fixtures/opencode_v2.sql");
    const NOW: i64 = 1_800_000_000;

    fn ms(age: i64) -> i64 {
        (NOW - age) * 1000
    }

    /// A database file in a folder of its own, removed with it.
    struct Db {
        dir: PathBuf,
        db: Connection,
    }

    impl Drop for Db {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Db {
        fn new(name: &str, sql: &[&str]) -> Self {
            let dir = std::env::temp_dir().join(format!("tokai-oc-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let db = Connection::open(dir.join("opencode.db")).unwrap();
            // The projects the sessions point at are left out.
            db.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
            for sql in sql {
                db.execute_batch(sql).unwrap();
            }
            Self { dir, db }
        }

        fn v1(name: &str) -> Self {
            Self::new(name, &[V1_SQL])
        }

        fn v2(name: &str) -> Self {
            Self::new(name, &[V2_SQL])
        }

        /// Both versions' tables, as after a move: `session_message` is OpenCode 2's.
        fn moved(name: &str) -> Self {
            Self::new(name, &[V1_SQL, "DROP TABLE session_message", V2_SQL])
        }

        fn path(&self) -> PathBuf {
            self.dir.join("opencode.db")
        }

        fn session(&self, table: &str, id: &str, title: Option<&str>, ages: (i64, i64)) {
            let sql = format!(
            "INSERT INTO {table} (id, project_id, slug, directory, title, version, time_created, time_updated)
             VALUES (?1, 'p', 's', '/work/my-app', ?2, 'x', ?3, ?4)"
        );
            let row = (id, title, ms(ages.0), ms(ages.1));
            self.db.execute(&sql, row).unwrap();
        }

        fn v1_message(&self, id: &str, session: &str, age: i64, data: &str) {
            let sql = "INSERT INTO message VALUES (?1, ?2, ?3, ?3, ?4)";
            self.db.execute(sql, (id, session, ms(age), data)).unwrap();
        }

        fn v2_message(&self, id: &str, session: &str, kind: &str, age: i64, data: &str) {
            let sql = "INSERT INTO session_message
             SELECT ?1, ?2, ?3, count(*), ?4, ?4, ?5 FROM session_message";
            let row = (id, session, kind, ms(age), data);
            self.db.execute(sql, row).unwrap();
        }

        fn v1_reply(&self, id: &str, session: &str, age: i64, input: u64) {
            self.v1_message(id, session, age, &v1_reply(age, input));
        }

        fn v2_reply(&self, id: &str, session: &str, age: i64, input: u64) {
            self.v2_message(id, session, "assistant", age, &v2_reply(age, input));
        }

        fn read(&self, age: i64) -> Option<Replies> {
            read_db(&self.path(), NOW - age).unwrap()
        }

        /// (input, output, requests, spans of work) of the last day.
        fn totals(&self) -> (u64, u64, u64, usize) {
            let (buckets, work, replies) = self.read(86_400).unwrap();
            let sum = |of: fn(&HourBucket) -> u64| buckets.iter().map(of).sum::<u64>();
            assert_eq!(sum(|b| b.requests), replies);
            (sum(|b| b.input), sum(|b| b.output), replies, work.len())
        }

        fn active(&self) -> Vec<ActiveSession> {
            let db = crate::providers::history::sqlite::open_read_only(&self.path()).unwrap();
            let (found, partial) =
                active_in(&db, NOW, Instant::now() + Duration::from_secs(5)).unwrap();
            assert!(!partial);
            found
        }
    }

    /// Ten seconds of 70 visible and 50 reasoning tokens.
    fn v1_reply(age: i64, input: u64) -> String {
        format!(
            r#"{{"role":"assistant","modelID":"m","providerID":"p","tokens":{{"total":{},"input":{input},"output":70,"reasoning":50,"cache":{{"write":20,"read":300}}}},"time":{{"created":{},"completed":{}}},"finish":"stop"}}"#,
            input + 440,
            ms(age),
            ms(age - 10)
        )
    }

    /// The same reply by OpenCode 2, its tools done five seconds after it.
    fn v2_reply(age: i64, input: u64) -> String {
        format!(
            r#"{{"time":{{"created":{},"firstToken":{},"streamed":{},"completed":{}}},"agent":"build","model":{{"id":"m","providerID":"p","variant":"default"}},"content":[],"finish":"stop","cost":0,"tokens":{{"input":{input},"output":70,"reasoning":50,"cache":{{"read":300,"write":20}}}}}}"#,
            ms(age),
            ms(age - 1),
            ms(age - 10),
            ms(age - 15)
        )
    }

    #[test]
    fn a_version_2_reply_is_counted_timed_and_at_work() {
        let db = Db::v2("v2");
        db.session("session_v2", "s", None, (600, 60));
        db.v2_message("u", "s", "user", 600, r#"{"text":"Hi","files":[]}"#);
        db.v2_reply("a", "s", 599, 700);
        db.v2_message("i", "s", "idle", 584, r#"{"outcome":"succeeded"}"#);
        // Still being written, unreadable, and before the window.
        db.v2_message("w", "s", "assistant", 60, r#"{"time":{"created":1}}"#);
        db.v2_message("bad", "s", "assistant", 60, "not json");
        db.v2_reply("old", "s", 90_000, 1);

        let (buckets, work, replies) = db.read(86_400).unwrap();
        assert_eq!((buckets.len(), replies), (1, 1));
        let b = &buckets[0];
        assert_eq!((b.source.as_str(), b.model.as_str()), ("opencode", "p/m"));
        assert_eq!(b.hour, (NOW - 599) - (NOW - 599) % BUCKET_SECS);
        // Reasoning is not in `output`, so it is added, once.
        assert_eq!(
            (b.input, b.output, b.cache_read, b.cache_write),
            (700, 120, 300, 20)
        );
        // The speed stops with the model, the work with its tools.
        assert_eq!((b.timed_output, b.timed_ms), (120, 10_000));
        assert_eq!(work, [(NOW - 599, NOW - 584)]);
    }

    #[test]
    fn a_compaction_counts_its_tokens_but_is_no_turn_and_no_context() {
        let db = Db::v2("compaction");
        db.session("session_v2", "s", Some("Long one"), (900, 60));
        db.v2_reply("a", "s", 600, 700);
        let done = r#"{"status":"completed","reason":"auto","summary":"…","model":{"id":"small","providerID":"p"},"tokens":{"input":9000,"output":400,"reasoning":0,"cache":{"read":0,"write":0}},"time":{"created":1}}"#;
        let raw = done.replace("\"created\":1", &format!("\"created\":{}", ms(60)));
        db.v2_message("c", "s", "compaction", 60, &raw);
        // One moved from OpenCode 1 has no tokens: they stay with the old rows.
        db.v2_message("c1", "s", "compaction", 50, r#"{"status":"completed"}"#);

        assert_eq!(db.totals(), (9700, 520, 2, 1));
        let found = db.active();
        assert_eq!(
            (found[0].model.as_str(), found[0].context_tokens),
            ("p/m", 700 + 300 + 20)
        );
        assert_eq!(found[0].hour_tokens, 700 + 120 + 20 + 9400);
    }

    #[test]
    fn a_fork_does_not_count_its_parents_replies_again() {
        let db = Db::v2("fork");
        db.session("session_v2", "s", Some("Parent"), (900, 800));
        db.v2_reply("a", "s", 850, 700);
        db.session("session_v2", "f", Some("Parent (fork #1)"), (300, 60));
        db.db
            .execute(
                "UPDATE session_v2 SET fork_session_id = 's' WHERE id = 'f'",
                [],
            )
            .unwrap();
        db.v2_reply("evt_5", "f", 850, 700);
        db.v2_reply("b", "f", 100, 30);
        assert_eq!(db.totals(), (730, 240, 2, 2));
    }

    #[test]
    fn a_version_1_database_reads_as_before() {
        let db = Db::v1("v1");
        db.session("session", "s", Some("Named"), (600, 60));
        db.v1_reply("a", "s", 599, 700);
        let (buckets, work, replies) = db.read(86_400).unwrap();
        let b = &buckets[0];
        assert_eq!((b.model.as_str(), b.output, replies), ("p/m", 120, 1));
        assert_eq!((b.timed_output, b.timed_ms), (120, 10_000));
        assert_eq!(work, [(NOW - 599, NOW - 589)]);
        assert_eq!(db.active()[0].title, "Named");
    }

    #[test]
    fn version_1s_own_session_message_adds_only_sessions_without_messages() {
        let db = Db::v1("v1-api");
        // Written twice, under two ids, by some releases.
        db.session("session", "s", Some("Both"), (600, 60));
        db.v1_reply("a", "s", 599, 700);
        db.v2_reply("evt", "s", 599, 700);
        // Written only here, through the API.
        db.session("session", "api", Some("API"), (600, 60));
        db.v2_reply("b", "api", 300, 5);
        assert_eq!(db.totals(), (705, 240, 2, 2));
    }

    /// Three sessions of OpenCode 1; the move has copied `moved` of them, newest first.
    fn moving(name: &str, moved: usize) -> Db {
        let db = Db::moved(name);
        for (id, age, input) in [("s3", 300, 3), ("s2", 600, 20), ("s1", 900, 100)] {
            db.session("session", id, Some(id), (age, age - 15));
            db.v1_reply(&format!("a-{id}"), id, age, input);
        }
        for (id, age, input) in [("s3", 300, 3), ("s2", 600, 20), ("s1", 900, 100)]
            .into_iter()
            .take(moved)
        {
            db.session("session_v2", id, Some(id), (age, age - 15));
            db.v2_reply(&format!("a-{id}"), id, age, input);
        }
        db
    }

    #[test]
    fn a_move_counts_each_reply_once_however_far_it_is() {
        for moved in 0..=3 {
            let db = moving(&format!("move-{moved}"), moved);
            assert_eq!(db.totals(), (123, 360, 3, 3), "{moved} sessions moved");
            let ids: Vec<_> = db.active().into_iter().map(|s| s.id).collect();
            assert_eq!(ids, ["s3", "s2", "s1"], "{moved} sessions moved");
        }
    }

    #[test]
    fn sessions_go_on_in_either_version_after_a_move() {
        let db = moving("after", 3);
        // s1 went on in OpenCode 2, and OpenCode 1 opened a new session.
        db.v2_reply("b", "s1", 60, 1000);
        db.db
            .execute(
                "UPDATE session_v2 SET time_updated = ?1 WHERE id = 's1'",
                [ms(45)],
            )
            .unwrap();
        db.session("session", "back", Some("Back in 1"), (40, 20));
        db.v1_reply("c", "back", 30, 5000);
        assert_eq!(db.totals(), (6123, 600, 5, 5));

        let found = db.active();
        let ids: Vec<_> = found.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["back", "s1", "s3", "s2"]);
        let s1 = &found[1];
        assert_eq!(
            s1.hour_tokens,
            (100 + 140) + (1000 + 140),
            "old and new replies"
        );
        assert_eq!(s1.context_tokens, 1000 + 320);
        assert_eq!((s1.started_at, s1.last_at), (NOW - 900, NOW - 60));
    }

    #[test]
    fn a_version_2_session_without_a_title_is_named_by_its_prompt() {
        let db = Db::v2("title");
        db.session("session_v2", "s", None, (300, 60));
        db.v2_message(
            "u",
            "s",
            "user",
            300,
            r#"{"text":"Add   the retry\nqueue"}"#,
        );
        db.v2_message("u2", "s", "user", 100, r#"{"text":"And tests"}"#);
        db.v2_reply("a", "s", 90, 5);
        db.session("session_v2", "none", None, (300, 60));
        db.v2_reply("n", "none", 80, 5);
        let found = db.active();
        let seen: Vec<_> = found
            .iter()
            .map(|s| (s.title.as_str(), s.project.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("Untitled session", "my-app"),
                ("Add the retry queue", "my-app")
            ]
        );
    }

    #[test]
    fn a_database_without_session_tables_is_not_an_error() {
        let foreign = "CREATE TABLE migration (id TEXT); CREATE TABLE project (id TEXT)";
        for (name, sql) in [("empty", ""), ("foreign", foreign)] {
            let db = Db::new(name, &[sql]);
            assert!(db.read(60).is_none(), "{name}");
            assert!(db.active().is_empty(), "{name}");
        }
    }

    #[test]
    fn a_database_that_cannot_be_read_stays_an_error() {
        let error = |db: &Db| match read_db(&db.path(), 0) {
            Err(err) => err.to_string(),
            Ok(_) => panic!("read"),
        };
        let damaged = Db::new("damaged", &[]);
        std::fs::write(damaged.path(), [b'x'; 8192]).unwrap();
        assert!(error(&damaged).contains("not a database"));
        let columns = Db::new("columns", &["CREATE TABLE session_message (id TEXT)"]);
        assert!(error(&columns).contains("no such column"));
        // Sessions whose messages are somewhere Tokai does not look.
        let newer = Db::new("newer", &["CREATE TABLE session_v2 (id TEXT)"]);
        assert!(error(&newer).contains("no such table"));
    }

    #[test]
    fn reads_use_the_indexes_and_leave_no_file_behind() {
        let db = moving("plan", 2);
        db.db
            .execute_batch("PRAGMA journal_mode = WAL; PRAGMA wal_checkpoint(TRUNCATE)")
            .unwrap();
        let tables = Tables::of(&db.db).unwrap().unwrap();
        let plan = |sql: &str| {
            let mut query = db.db.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            for i in 1..=query.parameter_count() {
                query.raw_bind_parameter(i, 0).unwrap();
            }
            let mut rows = query.raw_query();
            let mut steps = Vec::new();
            while let Some(row) = rows.next().unwrap() {
                steps.push(row.get::<_, String>(3).unwrap());
            }
            steps
        };
        let history = plan(&tables.replies(false)).join("\n");
        assert!(
            history.contains("m USING INDEX session_message_time_created_idx"),
            "{history}"
        );
        for sql in [tables.replies(true), tables.last_message()] {
            let steps = plan(&sql);
            assert!(
                !steps
                    .iter()
                    .any(|s| s.starts_with("SCAN") && !s.contains("subquery")),
                "{steps:?}"
            );
        }

        let path = db.path();
        let copy = Db::new("plan-copy", &[]);
        std::fs::copy(&path, copy.path()).unwrap();
        assert_eq!(copy.totals().2, 3);
        assert_eq!(copy.active().len(), 3);
        let names: Vec<_> = std::fs::read_dir(&copy.dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names, ["opencode.db"]);
    }
}
