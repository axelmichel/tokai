//! Codex CLI usage.
//!
//! Live: the same ChatGPT endpoint Codex's `/status` reads,
//! `GET https://chatgpt.com/backend-api/wham/usage`, with the access token from
//! `~/.codex/auth.json`.
//!
//! Fallback: the newest `rate_limits` snapshot Codex writes into its session
//! logs under `~/.codex/sessions`.
//!
//! Tokai never refreshes or rewrites Codex's tokens. OpenAI refresh tokens are
//! single use, so rotating one here would sign Codex out. An expired access
//! token falls back to the session snapshot until Codex refreshes it.

mod home;
mod map;

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::providers::jwt;
use crate::providers::timefmt::{format_system_now, now_unix_ms, parse_iso_to_unix};
use crate::providers::{Confidence, ProviderBundle, ProviderError};

use home::codex_home;
use map::{CodexContext, CodexUsage};

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const NOT_SIGNED_IN: &str = "Codex is installed but not signed in. Run codex login.";
const USER_AGENT: &str = "codex_cli_rs";
/// How much of a session log to scan from the end. Logs grow past 20 MB.
const TAIL_BYTES: u64 = 2 * 1024 * 1024;
/// Newest session logs to try before giving up.
const SESSION_FILES: usize = 6;
/// Snapshots older than this are shown with Low confidence.
const STALE_AFTER_SECS: i64 = 15 * 60;

#[derive(Default)]
struct CodexAuth {
    access_token: Option<String>,
    account_id: Option<String>,
    plan_hint: Option<String>,
    has_api_key: bool,
    chatgpt: bool,
}

pub(super) fn collect_codex() -> Result<ProviderBundle, ProviderError> {
    let home = codex_home()?;
    if !home.exists() {
        return Err(ProviderError::Missing(
            "Install Codex, then run codex login.".into(),
        ));
    }
    collect_with_auth(&home, load_auth(&home))
}

/// Everything after the sign-in read, so a test can pass the read's outcome.
fn collect_with_auth(
    home: &Path,
    auth: Result<CodexAuth, ProviderError>,
) -> Result<ProviderBundle, ProviderError> {
    // A credential store that refused (a denied prompt, a locked keyring) still
    // leaves the session logs; their limits show, with the sign-in error kept.
    let (auth, store_err) = match auth {
        Ok(auth) => (auth, None),
        Err(ProviderError::Auth(msg)) => (
            CodexAuth {
                chatgpt: true,
                ..Default::default()
            },
            Some(msg),
        ),
        Err(err) => return Err(err),
    };

    if !auth.chatgpt {
        if auth.has_api_key {
            return Ok(map::api_only_bundle());
        }
        return Err(ProviderError::Missing(NOT_SIGNED_IN.into()));
    }

    let now_ms = now_unix_ms();
    let now = (now_ms / 1000) as i64;
    let expired = auth
        .access_token
        .as_deref()
        .and_then(jwt::exp_ms)
        .is_some_and(|exp| exp <= now_ms.saturating_add(60_000));

    let live_err = match (&auth.access_token, expired) {
        (Some(token), false) => match fetch_live(token, auth.account_id.as_deref()) {
            Ok(body) => {
                let mut usage = map::usage_from_live(&body, now);
                let grants = match usage.resets_available.filter(|n| *n > 0) {
                    Some(count) => reset_grants(token, auth.account_id.as_deref(), count, now_ms),
                    None => Vec::new(),
                };
                usage.resets_soonest_expiry = grants.iter().map(|g| g.expires_at).min();
                let mut bundle = map::bundle_from_codex(
                    &usage,
                    CodexContext {
                        plan_hint: auth.plan_hint.as_deref(),
                        has_api: auth.has_api_key,
                        note: "Codex usage via ChatGPT".into(),
                        confidence: Confidence::High,
                        updated_at: Some(format_system_now()),
                    },
                );
                bundle.provider.resets = grants;
                return Ok(bundle);
            }
            Err(err) => err,
        },
        (Some(_), true) => {
            ProviderError::Auth("Codex sign-in expired. Open Codex once to refresh it.".into())
        }
        (None, _) => match store_err {
            Some(msg) => ProviderError::Auth(msg),
            None => ProviderError::Missing("Codex access token missing".into()),
        },
    };
    log!("[tokai] codex live usage failed ({live_err}); falling back to session logs");

    let Some((rate_limits, at)) = latest_session_snapshot(&home.join("sessions")) else {
        return Err(live_err);
    };
    let mut usage: CodexUsage = map::usage_from_session(&rate_limits);
    let dropped = map::drop_expired(&mut usage, now);
    let age = at.map(|at| now - at);
    let mut note = format!(
        "Codex session snapshot{}",
        age.map(|secs| format!(" from {}", ago(secs)))
            .unwrap_or_default()
    );
    if dropped > 0 {
        note.push_str(&format!("; {dropped} window(s) past reset hidden"));
    }
    if expired {
        note.push_str("; open Codex to refresh live usage");
    }
    let confidence = if age.is_none_or(|secs| secs > STALE_AFTER_SECS) || dropped > 0 {
        Confidence::Low
    } else {
        Confidence::Medium
    };
    Ok(map::bundle_from_codex(
        &usage,
        CodexContext {
            plan_hint: auth.plan_hint.as_deref(),
            has_api: auth.has_api_key,
            note,
            confidence,
            updated_at: at.map(|secs| format!("{secs}Z")),
        },
    ))
}

/// Codex keeps its sign-in in `auth.json` by default. With
/// `cli_auth_credentials_store = "keyring"` (or `auto` where a keyring works)
/// the same JSON lives in the OS credential store instead.
fn load_auth(home: &Path) -> Result<CodexAuth, ProviderError> {
    let file = home.join("auth.json");
    if file.exists() {
        return read_auth(&file);
    }
    let stored =
        crate::providers::secrets::read(KEYRING_SERVICE, &keyring_account(home)).map_err(|e| {
            ProviderError::Auth(format!(
                "Could not read Codex's sign-in from the credential store ({e})."
            ))
        })?;
    if let Some(raw) = stored {
        let root: Value = serde_json::from_str(&raw)
            .map_err(|e| ProviderError::Parse(format!("parse Codex keyring entry: {e}")))?;
        return parse_auth(&root);
    }
    Err(ProviderError::Missing(NOT_SIGNED_IN.into()))
}

/// Codex's keyring service name.
const KEYRING_SERVICE: &str = "Codex Auth";

/// Codex names its keyring account after its home folder:
/// `cli|` + the first 16 hex digits of SHA-256 over the canonical path.
fn keyring_account(home: &Path) -> String {
    use sha2::{Digest, Sha256};
    let canonical = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("cli|{}", &hex[..16])
}

fn read_auth(path: &Path) -> Result<CodexAuth, ProviderError> {
    if !path.exists() {
        return Err(ProviderError::Missing(NOT_SIGNED_IN.into()));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| ProviderError::Io(format!("read {}: {e}", path.display())))?;
    let root: Value = serde_json::from_str(&raw)
        .map_err(|e| ProviderError::Parse(format!("parse {}: {e}", path.display())))?;
    parse_auth(&root)
}

fn parse_auth(root: &Value) -> Result<CodexAuth, ProviderError> {
    let token = |key: &str| {
        root.pointer(&format!("/tokens/{key}"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from)
    };
    let access_token = token("access_token");
    let id_token = token("id_token");
    let mode = root
        .get("auth_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let has_api_key = root
        .get("OPENAI_API_KEY")
        .and_then(|v| v.as_str())
        .is_some_and(|k| !k.is_empty());
    // Older auth files have no auth_mode; tokens alone mean a ChatGPT login.
    let chatgpt = mode == "chatgpt" || (mode != "apikey" && access_token.is_some());

    let plan_hint = [id_token.as_deref(), access_token.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|t| {
            jwt::claims(t)?
                .pointer("/https:~1~1api.openai.com~1auth/chatgpt_plan_type")?
                .as_str()
                .map(String::from)
        });
    let account_id = token("account_id").or_else(|| {
        access_token.as_deref().and_then(|t| {
            jwt::claims(t)?
                .pointer("/https:~1~1api.openai.com~1auth/chatgpt_account_id")?
                .as_str()
                .map(String::from)
        })
    });

    // API-key mode: the key is the whole account even when it lives in the
    // environment instead of auth.json.
    let api_mode = mode == "apikey";
    Ok(CodexAuth {
        access_token,
        account_id,
        plan_hint,
        has_api_key: has_api_key || api_mode,
        chatgpt: chatgpt && !api_mode,
    })
}

fn fetch_live(token: &str, account_id: Option<&str>) -> Result<Value, ProviderError> {
    let mut request = ureq::get(USAGE_URL)
        .set("Authorization", &format!("Bearer {token}"))
        .set("User-Agent", USER_AGENT)
        .timeout(std::time::Duration::from_secs(15));
    if let Some(id) = account_id {
        request = request.set("ChatGPT-Account-Id", id);
    }
    let response = request.call().map_err(|e| match e {
        ureq::Error::Status(401 | 403, _) => {
            ProviderError::Auth("Codex sign-in was rejected. Open Codex once to refresh it.".into())
        }
        other => ProviderError::Io(format!("codex usage request failed: {other}")),
    })?;
    response
        .into_json()
        .map_err(|e| ProviderError::Parse(format!("codex usage json: {e}")))
}

const RESET_CREDITS_URL: &str = "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits";
const RESET_CREDITS_EVERY_MS: u64 = 60 * 60 * 1000;
const RESET_CREDITS_RETRY_MS: u64 = 5 * 60 * 1000;

/// Refetched hourly, or as soon as the count changes (a reset spent or granted).
struct ResetExpiryCache {
    account: String,
    count: u32,
    fetched_ms: u64,
    grants: Vec<crate::providers::ResetGrant>,
}

static RESET_EXPIRY: std::sync::Mutex<Option<ResetExpiryCache>> = std::sync::Mutex::new(None);

fn reset_grants(
    token: &str,
    account_id: Option<&str>,
    count: u32,
    now_ms: u64,
) -> Vec<crate::providers::ResetGrant> {
    reset_grants_with(account_id.unwrap_or(""), count, now_ms, || {
        fetch_reset_grants(token, account_id, count)
    })
}

/// The cache step of [`reset_grants`]; `fetch` is the network read.
fn reset_grants_with(
    account: &str,
    count: u32,
    now_ms: u64,
    fetch: impl FnOnce() -> Option<Vec<crate::providers::ResetGrant>>,
) -> Vec<crate::providers::ResetGrant> {
    let account = account.to_string();
    let mut last = Vec::new();
    if let Ok(guard) = RESET_EXPIRY.lock() {
        if let Some(c) = guard
            .as_ref()
            .filter(|c| c.account == account && c.count == count)
        {
            if now_ms < c.fetched_ms + RESET_CREDITS_EVERY_MS {
                return c.grants.clone();
            }
            last = c.grants.clone();
        }
    }
    // A failed read keeps the last details for the same count and is tried
    // again after RESET_CREDITS_RETRY_MS instead of a full hour.
    let (grants, fetched_ms) = match fetch() {
        Some(fresh) => (fresh, now_ms),
        None => (
            last,
            (now_ms + RESET_CREDITS_RETRY_MS).saturating_sub(RESET_CREDITS_EVERY_MS),
        ),
    };
    if let Ok(mut guard) = RESET_EXPIRY.lock() {
        *guard = Some(ResetExpiryCache {
            account,
            count,
            fetched_ms,
            grants: grants.clone(),
        });
    }
    grants
}

/// The reset credits with their expiry, or None when the read fails.
fn fetch_reset_grants(
    token: &str,
    account_id: Option<&str>,
    count: u32,
) -> Option<Vec<crate::providers::ResetGrant>> {
    let mut request = ureq::get(RESET_CREDITS_URL)
        .set("Authorization", &format!("Bearer {token}"))
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json")
        // The endpoint expects the Codex desktop client's headers.
        .set("OpenAI-Beta", "codex-1")
        .set("originator", "Codex Desktop")
        .timeout(std::time::Duration::from_secs(10));
    if let Some(id) = account_id {
        request = request.set("ChatGPT-Account-Id", id);
    }
    request
        .call()
        .map_err(|e| log!("[tokai] codex reset expiries skipped: {e}"))
        .ok()
        .and_then(|r| r.into_json::<Value>().ok())
        .and_then(|list| map::reset_grants(&list, count))
}

/// Newest `rate_limits` object across the most recent session logs, with the
/// line's timestamp in unix seconds. Modification time picks the files and
/// breaks ties; the event timestamp picks the snapshot.
fn latest_session_snapshot(dir: &Path) -> Option<(Value, Option<i64>)> {
    let mut files = Vec::new();
    collect_jsonl(dir, &mut files, 0);
    files.sort_by_key(|(mtime, _)| std::cmp::Reverse(*mtime));
    files
        .into_iter()
        .take(SESSION_FILES)
        .filter_map(|(_, path)| snapshot_in(&path))
        .fold(None, |best: Option<(Value, Option<i64>)>, s| match best {
            Some(b) if b.1 >= s.1 => Some(b),
            _ => Some(s),
        })
}

fn collect_jsonl(dir: &Path, out: &mut Vec<(u64, PathBuf)>, depth: usize) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_jsonl(&path, out, depth + 1);
        } else if path.extension().is_some_and(|ext| ext == "jsonl") {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push((mtime, path));
        }
    }
}

fn snapshot_in(path: &Path) -> Option<(Value, Option<i64>)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<&str> = text.lines().collect();
    if start > 0 && !lines.is_empty() {
        // The first line was cut mid-way by the seek.
        lines.remove(0);
    }
    lines
        .iter()
        .rev()
        .find_map(|line| parse_snapshot_line(line))
}

fn parse_snapshot_line(line: &str) -> Option<(Value, Option<i64>)> {
    if !line.contains("\"rate_limits\":{") {
        return None;
    }
    let value: Value = serde_json::from_str(line).ok()?;
    let rate_limits = value.pointer("/payload/rate_limits")?;
    if !rate_limits.is_object() {
        return None;
    }
    let at = value
        .get("timestamp")
        .and_then(|v| v.as_str())
        .and_then(parse_iso_to_unix);
    Some((rate_limits.clone(), at))
}

fn ago(secs: i64) -> String {
    match secs {
        s if s < 60 => "just now".into(),
        s if s < 3_600 => format!("{}m ago", s / 60),
        s if s < 86_400 => format!("{}h ago", s / 3_600),
        s => format!("{}d ago", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_credential_store_still_shows_the_session_log_limits() {
        let home = std::env::temp_dir().join(format!("tokai-a07-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("sessions")).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let line = format!(
            r#"{{"timestamp":"{}Z","payload":{{"rate_limits":{{"primary":{{"used_percent":42,"window_minutes":10080,"resets_at":{}}}}}}}}}"#,
            now - 60,
            now + 86_400
        );
        // parse_iso_to_unix wants a date; write it as one.
        let iso = |t: i64| {
            let (d, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
            let (y, m, dd) = civil(d);
            format!(
                "{y:04}-{m:02}-{dd:02}T{:02}:{:02}:{:02}Z",
                s / 3600,
                s % 3600 / 60,
                s % 60
            )
        };
        let line = line.replace(&format!("{}Z", now - 60), &iso(now - 60));
        fs::write(home.join("sessions").join("s.jsonl"), format!("{line}\n")).unwrap();
        let denied = || {
            Err(ProviderError::Auth(
                "Could not read Codex's sign-in (denied).".into(),
            ))
        };
        let got = collect_with_auth(&home, denied());
        // No session logs: the sign-in error shows.
        fs::remove_dir_all(home.join("sessions")).unwrap();
        let empty = collect_with_auth(&home, denied());
        let _ = fs::remove_dir_all(&home);
        let bundle = got.expect("the session logs still show the limits");
        assert!(!bundle.provider.limits.is_empty());
        assert!(
            matches!(empty, Err(ProviderError::Auth(ref m)) if m.contains("denied")),
            "with no session logs the store error shows"
        );
    }

    /// Days since 1970-01-01 to (year, month, day).
    fn civil(z: i64) -> (i64, i64, i64) {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (yoe + era * 400 + i64::from(m <= 2), m, d)
    }

    #[test]
    fn a_failed_reset_lookup_is_retried_soon() {
        let grant = |at| crate::providers::ResetGrant {
            title: "Full reset".into(),
            granted_at: None,
            expires_at: at,
            count: 1,
        };
        let t0 = 5_000_000_000_000;
        assert!(reset_grants_with("f06-test", 1, t0, || None).is_empty());
        // Ten minutes later the service is back: the grant shows.
        let got = reset_grants_with("f06-test", 1, t0 + 10 * 60_000, || Some(vec![grant(9)]));
        assert_eq!(
            got.len(),
            1,
            "a failed lookup was cached as empty for an hour"
        );
        // A later failure keeps the last good details for the same count.
        let got = reset_grants_with("f06-test", 1, t0 + 2 * 3_600_000, || None);
        assert_eq!(got.len(), 1);
    }

    #[test]
    fn the_newest_limit_event_wins_across_session_files() {
        let dir = std::env::temp_dir().join(format!("tokai-f15-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let meter = |ts: &str, pct: u32| {
            format!(
                r#"{{"timestamp":"{ts}","payload":{{"rate_limits":{{"primary":{{"used_percent":{pct}}}}}}}}}"#
            )
        };
        // Session A: an 08:00 meter, then an 18:00 event with no meter (newest mtime).
        let a = dir.join("a.jsonl");
        fs::write(
            &a,
            format!(
                "{}\n{{\"timestamp\":\"2026-12-07T18:00:00Z\",\"payload\":{{}}}}\n",
                meter("2026-12-07T08:00:00Z", 10)
            ),
        )
        .unwrap();
        // Session B: a 16:00 meter, written earlier.
        let b = dir.join("b.jsonl");
        fs::write(&b, format!("{}\n", meter("2026-12-07T16:00:00Z", 60))).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
        File::options()
            .write(true)
            .open(&b)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let (_, at) = latest_session_snapshot(&dir).expect("a snapshot");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(at, parse_iso_to_unix("2026-12-07T16:00:00Z"));
    }

    #[test]
    fn snapshot_line_needs_a_rate_limits_object() {
        let line = r#"{"timestamp":"2026-12-07T07:15:21.972Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{"primary":{"used_percent":65.0,"window_minutes":300,"resets_at":1796637819},"plan_type":"plus"}}}"#;
        let (rl, at) = parse_snapshot_line(line).expect("snapshot");
        assert_eq!(rl["plan_type"], "plus");
        assert_eq!(at, parse_iso_to_unix("2026-12-07T07:15:21Z"));
        assert!(parse_snapshot_line(r#"{"payload":{"rate_limits":null}}"#).is_none());
    }

    #[test]
    fn keyring_account_matches_codex_naming() {
        // Same derivation as codex-rs/login/src/auth/storage.rs compute_store_key.
        let account = keyring_account(Path::new("/nonexistent/codex-home"));
        assert!(account.starts_with("cli|"));
        assert_eq!(account.len(), 4 + 16);
        // Independent check: python3 -c "import hashlib;
        // print(hashlib.sha256(b'/nonexistent/codex-home').hexdigest()[:16])"
        assert_eq!(account, "cli|b5d85b424b15c4d9");
    }

    #[test]
    fn auth_modes_resolve_to_plan_api_or_signed_out() {
        let dir = std::env::temp_dir().join(format!("tokai-codex-auth-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("auth.json");

        fs::write(
            &path,
            r#"{"auth_mode":"apikey","OPENAI_API_KEY":"sk-test","tokens":null}"#,
        )
        .unwrap();
        let auth = read_auth(&path).unwrap();
        assert!(!auth.chatgpt);
        assert!(auth.has_api_key);

        fs::write(&path, r#"{"auth_mode":"chatgpt","OPENAI_API_KEY":"sk-test","tokens":{"access_token":"a.b.c","account_id":"acct"}}"#).unwrap();
        let auth = read_auth(&path).unwrap();
        assert!(auth.chatgpt);
        assert!(auth.has_api_key, "API key beside a plan is a second pocket");
        assert_eq!(auth.account_id.as_deref(), Some("acct"));

        fs::write(
            &path,
            r#"{"OPENAI_API_KEY":null,"tokens":{"access_token":"a.b.c"}}"#,
        )
        .unwrap();
        let auth = read_auth(&path).unwrap();
        assert!(auth.chatgpt, "older files have no auth_mode");
        assert!(!auth.has_api_key);

        fs::write(&path, r#"{"OPENAI_API_KEY":null,"tokens":null}"#).unwrap();
        let auth = read_auth(&path).unwrap();
        assert!(!auth.chatgpt && !auth.has_api_key);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn reads_live_codex_when_signed_in() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        let Ok(home) = codex_home() else { return };
        if !home.join("auth.json").exists() {
            return;
        }
        match collect_codex() {
            Ok(bundle) => log!(
                "codex ok type={} plan={} api={} hero={:?} info={:?} conf={:?} limits={:?}",
                bundle.provider.account_type,
                bundle.provider.plan,
                bundle.provider.has_api,
                bundle.provider.hero_label,
                bundle.provider.info,
                bundle.confidence,
                bundle
                    .provider
                    .limits
                    .iter()
                    .map(|l| format!("{} {}% {}", l.label, l.used_percent, l.resets_in))
                    .collect::<Vec<_>>()
            ),
            Err(err) => log!("codex skipped: {err}"),
        }
    }
}
