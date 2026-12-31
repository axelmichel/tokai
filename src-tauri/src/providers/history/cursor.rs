//! Cursor usage events from the account's dashboard API: one event per
//! request, with its model and token counts. Only on-demand events
//! (`USAGE_EVENT_KIND_USAGE_BASED`) are billed; other kinds carry a
//! `chargedCents` that is the plan's own accounting, not a charge.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{add_to, HourBucket, SourceRead, Tokens};
use crate::providers::timefmt::now_unix_ms;
use crate::providers::ProviderError;

const EVENTS_URL: &str = "https://cursor.com/api/dashboard/get-filtered-usage-events";
const PAGE_SIZE: u64 = 500;
/// A month of heavy use stays well under this; it bounds a runaway read.
const MAX_PAGES: u64 = 40;
const REUSE_MS: u64 = 5 * 60 * 1000;

struct Cached {
    fetched_ms: u64,
    since: i64,
    account: String,
    buckets: Vec<HourBucket>,
    seen: u64,
    total: u64,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);

/// Buckets, the events read, and the events the API reports.
type Pages = (Vec<HourBucket>, u64, u64);

pub(super) fn read(since: i64, now: i64) -> SourceRead {
    let now_ms = now_unix_ms();
    if let Ok(guard) = CACHE.lock() {
        if let Some(c) = guard.as_ref() {
            if now_ms < c.fetched_ms + REUSE_MS && c.since <= since {
                let pages = (c.buckets.clone(), c.seen, c.total);
                return finish(pages, c.account.clone());
            }
        }
    }
    let cookie = match cookie() {
        Ok(cookie) => cookie,
        Err(err) => return no_cookie(&err),
    };
    match fetch_pages(|page| post(&cookie, (since, now), page, PAGE_SIZE)) {
        Ok(pages) => {
            let account = account_of(&cookie);
            if let Ok(mut guard) = CACHE.lock() {
                *guard = Some(Cached {
                    fetched_ms: now_ms,
                    since,
                    account: account.clone(),
                    buckets: pages.0.clone(),
                    seen: pages.1,
                    total: pages.2,
                });
            }
            finish(pages, account)
        }
        Err(err) => SourceRead::error("cursor", &err),
    }
}

/// The events from `from` up to `to`, for the one-time older read (`older.rs`).
/// Both are slot edges; an event on `to` belongs to the span after it.
pub(super) fn read_span(from: i64, to: i64) -> SourceRead {
    let cookie = match cookie() {
        Ok(cookie) => cookie,
        Err(err) => return no_cookie(&err),
    };
    let account = account_of(&cookie);
    match fetch_pages(|page| post(&cookie, (from, to), page, PAGE_SIZE)) {
        Ok((mut buckets, seen, total)) => {
            buckets.retain(|b| (from..to).contains(&b.hour));
            finish((buckets, seen, total), account)
        }
        Err(err) => SourceRead {
            account,
            ..SourceRead::error("cursor", &err)
        },
    }
}

/// True when the account has no event from `start` up to `to`.
pub(super) fn none_before(start: i64, to: i64) -> bool {
    start >= to
        || cookie().is_ok_and(|cookie| {
            post(&cookie, (start, to), 1, 1).is_ok_and(|body| total_of(&body) == Some(0))
        })
}

/// A short hash of the signed-in Cursor account: enough to keep two accounts'
/// days apart without writing the account's id down.
pub(super) fn account() -> Option<String> {
    cookie().ok().map(|cookie| account_of(&cookie))
}

/// The cookie is `WorkosCursorSessionToken=<user id>%3A%3A<token>`; the token changes, the id does not.
fn account_of(cookie: &str) -> String {
    let user = cookie.split("%3A%3A").next().unwrap_or_default();
    let digest = Sha256::digest(user.as_bytes());
    digest[..6].iter().map(|b| format!("{b:02x}")).collect()
}

fn cookie() -> Result<String, ProviderError> {
    crate::providers::cursor::session_cookie()
}

fn no_cookie(err: &ProviderError) -> SourceRead {
    match err {
        ProviderError::Missing(note) => SourceRead::not_set_up("cursor", note),
        err => SourceRead::error("cursor", &err.to_string()),
    }
}

fn post(cookie: &str, (from, to): (i64, i64), page: u64, size: u64) -> Result<Value, String> {
    ureq::post(EVENTS_URL)
        .timeout(std::time::Duration::from_secs(15))
        .set("Cookie", cookie)
        .set("Origin", "https://cursor.com")
        .send_json(serde_json::json!({
            "startDate": (from * 1000).to_string(),
            "endDate": (to * 1000).to_string(),
            "page": page,
            "pageSize": size,
        }))
        .map_err(|e| format!("Cursor usage events: {e}"))?
        .into_json()
        .map_err(|e| format!("Cursor usage events json: {e}"))
}

/// None when the reply carries no count, which is not the same as zero events.
fn total_of(body: &Value) -> Option<u64> {
    body.get("totalUsageEventsCount")
        .and_then(number)
        .map(|n| n as u64)
}

/// The read's result. A read stopped by [`MAX_PAGES`] says so, with counts.
fn finish((buckets, seen, total): Pages, account: String) -> SourceRead {
    let mut read = SourceRead {
        account,
        ..SourceRead::ok("cursor", buckets, format!("{seen} usage events read"))
    };
    if seen < total {
        read.status.status = "partial".into();
        read.status.note =
            format!("{seen} of {total} usage events read (page limit); totals are short");
    }
    read
}

/// Reads up to [`MAX_PAGES`] pages; returns the buckets, the events read and
/// the events the API reports.
fn fetch_pages(mut page: impl FnMut(u64) -> Result<Value, String>) -> Result<Pages, String> {
    let mut totals: HashMap<(i64, String), HourBucket> = HashMap::new();
    let (mut seen, mut total) = (0u64, 0u64);
    for n in 1..=MAX_PAGES {
        let body = page(n)?;
        total = total_of(&body).unwrap_or(0);
        let events = body
            .get("usageEventsDisplay")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if events.is_empty() {
            break;
        }
        for event in &events {
            if let Some((at, model, tokens)) = parse_event(event) {
                add_to(&mut totals, "cursor", &model, at, &tokens);
            }
        }
        seen += events.len() as u64;
        if seen >= total {
            break;
        }
    }
    Ok((totals.into_values().collect(), seen, total))
}

fn parse_event(event: &Value) -> Option<(i64, String, Tokens)> {
    let at = (event.get("timestamp").and_then(number)? / 1000.0) as i64;
    let model = event
        .get("model")
        .and_then(|v| v.as_str())
        .filter(|m| !m.is_empty())
        .unwrap_or("unknown")
        .to_string();
    let usage = event.get("tokenUsage");
    let tok = |key: &str| {
        usage
            .and_then(|u| u.get(key))
            .and_then(number)
            .unwrap_or(0.0) as u64
    };
    let billed = event.get("kind").and_then(|v| v.as_str()) == Some("USAGE_EVENT_KIND_USAGE_BASED")
        && event.get("isChargeable").and_then(|v| v.as_bool()) != Some(false);
    let cents = if billed {
        event
            .get("chargedCents")
            .and_then(number)
            .unwrap_or(0.0)
            .max(0.0)
    } else {
        0.0
    };
    Some((
        at,
        model,
        Tokens {
            input: tok("inputTokens"),
            output: tok("outputTokens"),
            cache_read: tok("cacheReadTokens"),
            cache_write: tok("cacheWriteTokens"),
            requests: 1,
            cents,
        },
    ))
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_read_cut_by_the_page_limit_says_it_is_incomplete() {
        let event = json!({"timestamp": 1796656871848i64, "model": "m",
            "tokenUsage": {"inputTokens": 1}});
        let page = |_| {
            Ok(json!({"totalUsageEventsCount": 20_001,
            "usageEventsDisplay": vec![event.clone(); PAGE_SIZE as usize]}))
        };
        let (buckets, seen, total) = fetch_pages(page).unwrap();
        assert_eq!((seen, total), (20_000, 20_001));
        let read = finish((buckets, seen, total), String::new());
        assert_eq!(
            read.status.status, "partial",
            "a capped read looked complete"
        );
        assert!(
            read.status.note.contains("20000 of 20001"),
            "{}",
            read.status.note
        );
        assert_eq!(read.buckets.iter().map(|b| b.input).sum::<u64>(), 20_000);
    }

    #[test]
    fn an_account_keeps_its_name_when_its_token_changes() {
        let of = |user: &str, token: &str| {
            account_of(&format!("WorkosCursorSessionToken={user}%3A%3A{token}"))
        };
        assert_eq!(of("user_1", "old"), of("user_1", "new"));
        assert_ne!(of("user_1", "old"), of("user_2", "old"));
        assert!(!of("user_1", "old").contains("user_1"));
        // A reply with no count never passes as an account with no events.
        assert_eq!(total_of(&json!({})), None);
        assert_eq!(total_of(&json!({"totalUsageEventsCount": 0})), Some(0));
    }

    #[test]
    fn only_on_demand_events_count_as_spend() {
        let included = json!({"timestamp": "1796656871848", "model": "grok-bot-default",
            "kind": "USAGE_EVENT_KIND_INCLUDED_IN_ULTRA", "chargedCents": 4.94, "isChargeable": true,
            "tokenUsage": {"inputTokens": 17740, "outputTokens": 700, "cacheReadTokens": 19456}});
        let (at, model, t) = parse_event(&included).unwrap();
        assert_eq!(at, 1_796_656_871);
        assert_eq!(model, "grok-bot-default");
        assert_eq!(
            (t.input, t.output, t.cache_read, t.cents),
            (17740, 700, 19456, 0.0)
        );

        let billed = json!({"timestamp": 1796656871848i64, "model": "claude-opus",
            "kind": "USAGE_EVENT_KIND_USAGE_BASED", "chargedCents": "12.5"});
        let (_, _, t) = parse_event(&billed).unwrap();
        assert_eq!(t.cents, 12.5);
        assert_eq!(t.input, 0, "no tokenUsage counts zero tokens");
    }
}
