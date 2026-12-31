//! Cursor usage, from the IDE or its command-line agent.
//!
//! Reads Cursor's sign-in where it is kept: the IDE's `state.vscdb`
//! (read-only, with the SQLite built into Tokai), the Cursor CLI's `auth.json`
//! or OS secret store, or the Grok host's `auth.json` (`cli.rs`); the
//! freshest token wins (`sign_in.rs`). Then it asks the same Connect
//! endpoints the IDE uses. Tokai never writes any of these and never
//! refreshes a token: it lasts weeks and Cursor (or its CLI) renews it
//! whenever it runs.

mod cli;
mod map;
mod safe_storage;
mod sign_in;
mod team;

use std::path::PathBuf;

use serde_json::Value;

use crate::providers::jwt;
use crate::providers::timefmt::{format_system_now, now_unix_ms};
use crate::providers::{checks, CheckState, ProviderBundle, ProviderError};

const PERIOD_URL: &str =
    "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const PLAN_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetPlanInfo";
const GROK_BOT_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetSandUsageStatus";
const CREDIT_GRANTS_URL: &str =
    "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCreditGrantsBalance";
const STRIPE_URL: &str = "https://cursor.com/api/auth/stripe";
const USAGE_SUMMARY_URL: &str = "https://cursor.com/api/usage-summary";
const EXPIRED: &str = "Cursor's sign-in has expired. Open Cursor once to refresh it.";

pub(super) fn collect_cursor() -> Result<ProviderBundle, ProviderError> {
    let sign_ins = sign_in::read()?;
    let (sign_in, period) = first_answer(&sign_ins)?;
    let (access, team) = (sign_in.token.as_str(), sign_in.team.id);
    // The rest only adds detail; read it side by side so one slow call costs
    // one timeout, not five.
    let (plan, grok_bot, summary, stripe, grants) = std::thread::scope(|scope| {
        let post = |url: &str| connect_post(url, access, team).unwrap_or(Value::Null);
        let plan = scope.spawn(move || post(PLAN_URL));
        let grok = scope.spawn(move || post(GROK_BOT_URL));
        let summary = scope.spawn(|| fetch_usage_summary(access, team));
        let stripe = scope.spawn(|| cursor_com_get(STRIPE_URL, access));
        let grants = scope.spawn(move || post(CREDIT_GRANTS_URL));
        let join = |h: std::thread::ScopedJoinHandle<'_, Value>| h.join().unwrap_or(Value::Null);
        (
            join(plan),
            join(grok),
            join(summary),
            join(stripe),
            join(grants),
        )
    });
    let membership = format!("{} {}", sign_in.membership, map::stripe_seat_words(&stripe));
    let mut bundle = map::bundle_from_cursor(
        membership.trim(),
        &plan,
        &period,
        &grok_bot,
        &summary,
        Some(format_system_now()),
    );
    map::apply_billing(&mut bundle, &stripe, &grants, (now_unix_ms() / 1000) as i64);
    team::apply_team(&mut bundle, sign_in.team.name.as_deref());
    Ok(bundle)
}

/// The period read with the first sign-in Cursor accepts. A token that has
/// not expired can still be refused (signed out elsewhere); the next one is
/// tried then, so a stale sign-in never hides a working one.
fn first_answer(sign_ins: &[sign_in::SignIn]) -> Result<(&sign_in::SignIn, Value), ProviderError> {
    let mut refused = ProviderError::Auth(EXPIRED.into());
    for sign_in in sign_ins {
        let place = sign_in.origin.label();
        match connect_post(PERIOD_URL, &sign_in.token, sign_in.team.id) {
            Ok(period) => {
                checks::mark("cursor", place, CheckState::Used);
                return Ok((sign_in, period));
            }
            Err(ProviderError::Auth(_)) => {
                checks::mark("cursor", place, CheckState::Expired);
                refused = sign_in.origin.expired();
            }
            Err(other) => {
                // Tried: the request failed on the way (no connection, a
                // server error), not because of this sign-in.
                checks::mark("cursor", place, CheckState::Used);
                return Err(other);
            }
        }
    }
    Err(refused)
}

/// The cursor.com session cookie for the signed-in account, for history reads.
pub(crate) fn session_cookie() -> Result<String, ProviderError> {
    let sign_ins = sign_in::read()?;
    let access = sign_ins
        .first()
        .map(|sign_in| sign_in.token.as_str())
        .ok_or_else(|| ProviderError::Missing(sign_in::NOT_INSTALLED.into()))?;
    let user_id = jwt_user_id(access)
        .ok_or_else(|| ProviderError::Parse("Cursor token names no user".into()))?;
    Ok(format!("WorkosCursorSessionToken={user_id}%3A%3A{access}"))
}

/// `~/.config/Cursor` on Linux, `~/Library/Application Support/Cursor` on
/// macOS, `%APPDATA%/Cursor` on Windows.
fn db_path() -> Option<PathBuf> {
    let config = crate::providers::paths::config()?;
    Some(
        config
            .join("Cursor")
            .join("User")
            .join("globalStorage")
            .join("state.vscdb"),
    )
}

struct CursorAuth {
    access_token: Option<String>,
    membership: Option<String>,
    /// The team Cursor has active; every request asks for its figures.
    team: team::ActiveTeam,
}

/// The IDE's sign-in from its state database, opened read-only with the
/// SQLite built into Tokai (no system sqlite3 needed, which Windows lacks).
fn ide() -> sign_in::Ide {
    use sign_in::Found;
    let absent = |found| sign_in::Ide {
        found,
        membership: None,
        team: team::ActiveTeam::default(),
    };
    let Some(path) = db_path().filter(|path| path.exists()) else {
        return absent(Found::Absent);
    };
    let auth = match read_auth_from(&path) {
        Ok(auth) => auth,
        Err(err) => return absent(Found::Unreadable(err)),
    };
    // Cursor may encrypt the token at rest; `path` is
    // <Cursor>/User/globalStorage/state.vscdb and the key sits in <Cursor>.
    let found = match (&auth.access_token, path.ancestors().nth(3)) {
        (None, _) => Found::SignedOut,
        (Some(stored), Some(cursor_dir)) => match safe_storage::token(stored, cursor_dir) {
            Ok(token) => Found::Token(token),
            Err(err) => Found::Unreadable(err),
        },
        (Some(stored), None) => Found::Token(stored.clone()),
    };
    sign_in::Ide {
        found,
        membership: auth.membership,
        team: auth.team,
    }
}

fn read_auth_from(path: &std::path::Path) -> Result<CursorAuth, ProviderError> {
    use rusqlite::types::ValueRef;

    let unreadable = |err: rusqlite::Error| {
        ProviderError::Io(format!(
            "could not read Cursor's sign-in from state.vscdb: {err}"
        ))
    };
    // Leaves no -wal/-shm files in Cursor's folder; waits briefly on a busy lock.
    let db = crate::providers::history::sqlite::open_read_only(path).map_err(unreadable)?;
    let mut query = db
        .prepare("SELECT key, value FROM ItemTable WHERE key IN (?1, ?2, ?3, ?4, ?5)")
        .map_err(unreadable)?;
    let mut auth = CursorAuth {
        access_token: None,
        membership: None,
        team: team::ActiveTeam::default(),
    };
    let (mut ai, mut cached_team, mut visible_teams) = (None, None, None);
    let mut rows = query
        .query([
            "cursorAuth/accessToken",
            "cursorAuth/stripeMembershipType",
            "cursorAuth/cachedTeam",
            team::APP_USER_KEY,
            team::VISIBLE_TEAMS_KEY,
        ])
        .map_err(unreadable)?;
    while let Some(row) = rows.next().map_err(unreadable)? {
        let key: String = row.get(0).map_err(unreadable)?;
        // VS Code's ItemTable declares value as BLOB but stores text.
        let bytes = match row.get_ref(1).map_err(unreadable)? {
            ValueRef::Text(bytes) | ValueRef::Blob(bytes) => bytes,
            _ => continue,
        };
        // Large (hundreds of KB): parsed in place, never copied.
        if key == team::APP_USER_KEY {
            ai = team::ai_settings(bytes);
            continue;
        }
        let value = String::from_utf8_lossy(bytes).trim().to_string();
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "cursorAuth/accessToken" => auth.access_token = Some(value),
            "cursorAuth/stripeMembershipType" => auth.membership = Some(value),
            "cursorAuth/cachedTeam" => cached_team = Some(value),
            team::VISIBLE_TEAMS_KEY => visible_teams = Some(value),
            _ => {}
        }
    }
    auth.team = team::resolve(
        ai.as_ref(),
        cached_team.as_deref(),
        visible_teams.as_deref(),
    );
    Ok(auth)
}

/// Team and Enterprise seats often omit plan percentages on the period call.
/// `usage-summary` carries the membership and, for those seats, the request meter.
fn fetch_usage_summary(access: &str, team: Option<i64>) -> Value {
    cursor_com_get(&usage_summary_url(team), access)
}

/// Without a team the summary answers for the account's first team, whatever
/// Cursor has active.
fn usage_summary_url(team: Option<i64>) -> String {
    match team {
        Some(id) => format!("{USAGE_SUMMARY_URL}?teamId={id}"),
        None => USAGE_SUMMARY_URL.to_string(),
    }
}

/// A cursor.com page's own read, signed with the session cookie the IDE uses.
/// Null when the token names no user or the read fails.
fn cursor_com_get(url: &str, access: &str) -> Value {
    let Some(user_id) = jwt_user_id(access) else {
        return Value::Null;
    };
    let cookie = format!("WorkosCursorSessionToken={user_id}%3A%3A{access}");
    match ureq::get(url)
        .set("Cookie", &cookie)
        .timeout(std::time::Duration::from_secs(10))
        .call()
    {
        Ok(body) => body.into_json().unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}

fn jwt_user_id(token: &str) -> Option<String> {
    let value = jwt::claims(token)?;
    let sub = value.get("sub")?.as_str()?;
    let id = sub.rsplit('|').next()?.trim();
    if id.is_empty() {
        None
    } else {
        Some(id.to_string())
    }
}

fn connect_post(url: &str, access: &str, team: Option<i64>) -> Result<Value, ProviderError> {
    let mut request = ureq::post(url)
        .set("Authorization", &format!("Bearer {access}"))
        .timeout(std::time::Duration::from_secs(10))
        .set("Content-Type", "application/json")
        .set("Connect-Protocol-Version", "1");
    if let Some(id) = team {
        request = request.set(team::TEAM_HEADER, &id.to_string());
    }
    let response = request
        .send_json(serde_json::json!({}))
        .map_err(|err| match err {
            ureq::Error::Status(401 | 403, _) => ProviderError::Auth(EXPIRED.into()),
            other => super::net::request_error("Cursor", &other, "cursor usage request failed"),
        })?;
    response
        .into_json()
        .map_err(|err| super::net::body_error("Cursor", &err, "cursor usage json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_the_sign_in_leaves_no_files_in_cursors_folder() {
        let dir = std::env::temp_dir().join(format!("tokai-a09-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.vscdb");
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(
                "PRAGMA journal_mode=WAL; CREATE TABLE ItemTable (key TEXT, value BLOB);
                 INSERT INTO ItemTable VALUES ('cursorAuth/accessToken', 'tok');",
            )
            .unwrap();
        // Cursor closed cleanly: no sidecar files.
        let _ = std::fs::remove_file(dir.join("state.vscdb-wal"));
        let _ = std::fs::remove_file(dir.join("state.vscdb-shm"));
        let _ = read_auth_from(&path);
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names, ["state.vscdb"], "the read left files behind");
    }

    #[test]
    fn reads_cursor_sign_in_from_text_or_blob_values() {
        let dir = std::env::temp_dir().join(format!("tokai-cursor-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.vscdb");
        let _ = std::fs::remove_file(&path);
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);
                 INSERT INTO ItemTable VALUES ('cursorAuth/accessToken', CAST('a.b.c' AS BLOB));
                 INSERT INTO ItemTable VALUES ('cursorAuth/stripeMembershipType', 'pro_plus');
                 INSERT INTO ItemTable VALUES ('cursorAuth/refreshToken', 'never-read');",
            )
            .unwrap();
        }
        let auth = read_auth_from(&path).expect("read-only open");
        assert_eq!(auth.access_token.as_deref(), Some("a.b.c"));
        assert_eq!(auth.membership.as_deref(), Some("pro_plus"));

        let empty = dir.join("empty.vscdb");
        let _ = std::fs::remove_file(&empty);
        rusqlite::Connection::open(&empty)
            .unwrap()
            .execute_batch("CREATE TABLE ItemTable (key TEXT, value BLOB);")
            .unwrap();
        let auth = read_auth_from(&empty).unwrap();
        assert!(auth.access_token.is_none(), "signed out: no token");
        assert_eq!(
            auth.team,
            team::ActiveTeam::default(),
            "no team keys: no team"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_the_active_team_cursor_switched_to() {
        let dir = std::env::temp_dir().join(format!("tokai-cursor-team-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.vscdb");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE ItemTable (key TEXT, value BLOB);")
            .unwrap();
        let mut insert = db
            .prepare("INSERT INTO ItemTable VALUES (?1, CAST(?2 AS BLOB))")
            .unwrap();
        // The switch went to team 28; the cached profile still names team 9.
        for (key, value) in [
            (
                team::APP_USER_KEY,
                r#"{"composer":{"x":1},"aiSettings":{"teamId":28,"teamIds":[9,28]}}"#,
            ),
            ("cursorAuth/cachedTeam", r#"{"teamId":9,"name":"Other"}"#),
            (
                team::VISIBLE_TEAMS_KEY,
                r#"{"authId":"a","teams":[{"id":9,"name":"Other"},{"id":28,"name":"Vancouver"}]}"#,
            ),
        ] {
            insert.execute([key, value]).unwrap();
        }
        drop(insert);
        drop(db);
        let auth = read_auth_from(&path).expect("read-only open");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(auth.team.id, Some(28));
        assert_eq!(auth.team.name.as_deref(), Some("Vancouver"));
    }

    #[test]
    fn the_usage_summary_asks_for_the_active_team() {
        assert_eq!(usage_summary_url(None), USAGE_SUMMARY_URL);
        assert_eq!(
            usage_summary_url(Some(28_763_405)),
            format!("{USAGE_SUMMARY_URL}?teamId=28763405")
        );
    }

    #[test]
    fn reads_live_cursor_period_when_signed_in() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        match sign_in::read() {
            Ok(found) => log!(
                "cursor sign-ins, in the order tried: {:?}",
                found.iter().map(|s| s.origin).collect::<Vec<_>>()
            ),
            Err(err) => log!("cursor sign-in: {err}"),
        }
        let bundle = match collect_cursor() {
            Ok(bundle) => bundle,
            Err(err) => {
                log!("cursor usage skipped: {err}");
                return;
            }
        };
        assert_eq!(bundle.provider.source, "cursor");
        assert!(!bundle.provider.plan.is_empty());
        log!(
            "cursor ok type={} plan={} api={} limits={:?}",
            bundle.provider.account_type,
            bundle.provider.plan,
            bundle.provider.has_api,
            bundle
                .provider
                .limits
                .iter()
                .map(|limit| format!(
                    "{} {}% {}",
                    limit.label,
                    limit.used_percent,
                    limit.detail.as_deref().unwrap_or("")
                ))
                .collect::<Vec<_>>()
        );
        for row in &bundle.provider.info {
            log!("cursor info {}: {}", row.label, row.detail);
        }
    }
}
