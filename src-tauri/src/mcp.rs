//! The agent API, read-only, with no network port:
//!
//! - `tokai --mcp`: a Model Context Protocol server on stdin/stdout, ported from
//!   Token Furnace (`src/mcp.ts`). Two tools: `usage_report` (see [`usage_report`])
//!   and `banked_resets`, the limit resets the Claude Code and Codex sign-ins
//!   still hold. It never redeems one. One JSON-RPC message per line.
//! - `tokai --json [days]`: the same `usage_report`, printed once on stdout.
//!
//! Both read with the panel's own collectors; logs go to stderr.

use std::io::{self, BufRead, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::pace::{owns, pace};
use crate::providers::history::{self, sessions};
use crate::providers::ProviderStatus;

/// The protocol revisions this server speaks, newest first. A client's own is echoed back.
const PROTOCOL: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const BANKED: &str = "banked_resets";
const REPORT: &str = "usage_report";
const SOURCES: [&str; 2] = ["claude", "codex"];
/// Token totals cover this many days unless asked otherwise.
pub(crate) const DEFAULT_DAYS: u32 = 7;
/// The widest range the panel's Analytics shows.
const MAX_DAYS: u32 = 30;
/// Tools whose records carry billed spend (`HourBucket::cents`); the rest report none.
const PRICED: [&str; 1] = ["cursor"];

/// `tokai --json [days]`: print the usage report once.
pub(crate) fn print_report(days: Option<&str>) -> Result<(), String> {
    let days = match days {
        None => DEFAULT_DAYS,
        Some(raw) => raw
            .parse::<u32>()
            .ok()
            .filter(|d| (1..=MAX_DAYS).contains(d))
            .ok_or_else(|| {
                format!("days must be a whole number from 1 to {MAX_DAYS}, not {raw:?}")
            })?,
    };
    let report = serde_json::to_string_pretty(&usage_report(days)).unwrap_or_default();
    let mut out = io::stdout().lock();
    writeln!(out, "{report}").map_err(|e| e.to_string())
}

/// Serve until stdin closes.
pub(crate) fn serve() {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => answer(&message, |tool, days| match tool {
                REPORT => usage_report(days),
                _ => banked_resets(),
            }),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(reply) = reply {
            if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}

/// One message in, one reply out. A notification gets none; a bad request gets the JSON-RPC error.
/// `call` runs a known tool with checked arguments: its name, and the report's days.
fn answer(message: &Value, call: impl FnOnce(&str, u32) -> Value) -> Option<Value> {
    let Some(request) = message.as_object() else {
        return Some(error(&Value::Null, -32600, "Invalid request."));
    };
    let method = request.get("method").and_then(Value::as_str)?;
    let id = request.get("id")?;
    if request.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || !(id.is_string() || id.is_number())
    {
        return Some(error(&Value::Null, -32600, "Invalid request."));
    }
    let params = request.get("params");
    let result = |value: Value| json!({"jsonrpc": "2.0", "id": id, "result": value});
    Some(match method {
        "initialize" => {
            let asked = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str);
            result(json!({
                "protocolVersion": asked.filter(|v| PROTOCOL.contains(v)).unwrap_or(PROTOCOL[0]),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "tokai", "version": env!("CARGO_PKG_VERSION")},
            }))
        }
        "ping" => result(json!({})),
        "tools/list" => result(json!({"tools": [{
            "name": REPORT,
            "title": "Usage report",
            "description": "Token burn on this machine, read-only. For every set-up tool (Claude Code, Codex, Cursor, OpenCode, Antigravity): its limits (used %, reset time in unix seconds), banked resets and token totals; the weekly limit's pace (idealPctPerHour lasts exactly to the reset; lastHourPctPerHour and last24hPctPerHour are estimated from measured tokens; runsOutAt is set when the last 24 h pace would spend it before the reset; weekly is null when the tool has no weekly limit, its weekly meter reads 0% or 100%, or no tokens were measured on this machine this week); tokens per model (cents is billed spend, null for tools that report none); and sessions active in the last 30 minutes with their estimated pctPerHour of the weekly limit.",
            "inputSchema": {"type": "object", "properties": {
                "days": {"type": "integer", "minimum": 1, "maximum": MAX_DAYS, "default": DEFAULT_DAYS,
                    "description": "Days the token totals cover."},
            }, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "openWorldHint": true},
        }, {
            "name": BANKED,
            "title": "Banked resets",
            "description": "Limit resets the Claude Code and Codex sign-ins on this machine still hold: how many, and when each one expires (unix seconds). Read-only.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "openWorldHint": true},
        }]})),
        "tools/call" => {
            let name = params.and_then(|p| p.get("name")).and_then(Value::as_str);
            let Some(tool) = name.filter(|n| [REPORT, BANKED].contains(n)) else {
                return Some(error(id, -32602, "Unknown tool."));
            };
            let empty = serde_json::Map::new();
            let args = match params.and_then(|p| p.get("arguments")) {
                None | Some(Value::Null) => &empty,
                Some(Value::Object(args)) => args,
                Some(_) => return Some(error(id, -32602, "Arguments must be an object.")),
            };
            let days = match (tool, args.get("days")) {
                (REPORT, None) => DEFAULT_DAYS,
                (REPORT, Some(d)) => {
                    match d.as_u64().filter(|d| (1..=u64::from(MAX_DAYS)).contains(d)) {
                        Some(d) => d as u32,
                        None => {
                            return Some(error(
                                id,
                                -32602,
                                &format!("days must be a whole number from 1 to {MAX_DAYS}."),
                            ))
                        }
                    }
                }
                _ => DEFAULT_DAYS,
            };
            if args.keys().any(|k| tool != REPORT || k != "days") {
                return Some(error(id, -32602, "Unknown argument."));
            }
            let answer = call(tool, days);
            let text = serde_json::to_string_pretty(&answer).unwrap_or_default();
            result(json!({
                "content": [{"type": "text", "text": text}],
                "structuredContent": answer,
                "isError": false,
            }))
        }
        _ => error(id, -32601, &format!("Unknown method: {method}")),
    })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// Each tool's reset grants, read the way the panel reads them.
fn banked_resets() -> Value {
    let snapshot = crate::providers::collect_sources(&SOURCES);
    let tools: Vec<Value> = snapshot
        .providers
        .iter()
        .filter(|p| SOURCES.contains(&p.source.as_str()))
        .map(|p| {
            json!({
                "tool": p.name,
                "status": p.status,
                "note": p.note,
                "available": p.resets.iter().map(|g| g.count).sum::<u32>(),
                "nextExpiresAt": p.resets.iter().map(|g| g.expires_at).min(),
                "grants": p.resets,
            })
        })
        .collect();
    json!({ "tools": tools })
}

/// Everything an agent asks about burn, in one read: each set-up tool's limits,
/// banked resets, weekly pace and token totals over `days`, tokens per model,
/// and live sessions. Pace figures are estimates (`pace::Pace`): the meter's
/// used % spread over the tokens measured since the weekly window began.
pub(crate) fn usage_report(days: u32) -> Value {
    let days = days.clamp(1, MAX_DAYS);
    let (snapshot, history, live) = std::thread::scope(|scope| {
        // The weekly pace needs the whole window: at least 7 days of history.
        let history = scope.spawn(|| history::collect(days.max(7)));
        let live = scope.spawn(sessions::collect);
        let snapshot = crate::providers::collect_usage_snapshot_with(|_| {});
        let history = history
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e));
        let live = live.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        (snapshot, history, live)
    });
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    build_report(&snapshot, &history.buckets, &live, days, now)
}

fn build_report(
    snapshot: &crate::providers::UsageSnapshot,
    buckets: &[history::HourBucket],
    live: &sessions::ActiveSessions,
    days: u32,
    now: i64,
) -> Value {
    let since = now - i64::from(days) * 86_400;
    let in_range = || buckets.iter().filter(|b| b.hour >= since && b.hour < now);
    let set_up: Vec<_> = snapshot
        .providers
        .iter()
        .filter(|p| p.status != ProviderStatus::NotSetUp)
        .collect();

    let tools: Vec<Value> = set_up
        .iter()
        .map(|p| {
            let weekly = pace(p, buckets, now).map(|pace| {
                let end = pace.start + pace.limit.window_secs.unwrap_or_default();
                let day = pace.recent(buckets, p, now, 24);
                let runs_out = (day > 0.0)
                    .then(|| now + ((100.0 - pace.used) / day * 3_600.0) as i64)
                    .filter(|t| *t < end);
                json!({
                    "limit": pace.limit.label,
                    "usedPct": pace.used,
                    "resetsAt": end,
                    "hoursLeft": round(pace.hours_left),
                    "idealPctPerHour": round(pace.ideal),
                    "lastHourPctPerHour": round(pace.recent(buckets, p, now, 1)),
                    "last24hPctPerHour": round(day),
                    "runsOutAt": runs_out,
                    "estimated": true,
                })
            });
            let mut tokens = Tokens::default();
            in_range()
                .filter(|b| owns(p, &b.source, &b.account))
                .for_each(|b| tokens.add(b));
            json!({
                "source": p.source,
                "name": p.name,
                "status": p.status,
                "plan": p.plan,
                "accountType": p.account_type,
                "note": p.note,
                "fetchedAt": p.fetched_at,
                "limits": p.limits,
                "bankedResets": p.resets,
                "weekly": weekly,
                "tokens": tokens.json(&p.source),
            })
        })
        .collect();

    let mut models: std::collections::BTreeMap<(&str, &str), Tokens> = Default::default();
    in_range().for_each(|b| models.entry((&b.source, &b.model)).or_default().add(b));
    let mut models: Vec<_> = models.into_iter().collect();
    models.sort_by_key(|(_, t)| std::cmp::Reverse(t.fresh()));
    let models: Vec<Value> = models
        .into_iter()
        .map(|((source, model), t)| {
            let mut row = t.json(source);
            row["source"] = json!(source);
            row["model"] = json!(model);
            row
        })
        .collect();

    let sessions: Vec<Value> = live
        .sessions
        .iter()
        .map(|s| {
            let pct = set_up
                .iter()
                .find(|p| owns(p, &s.source, &s.account))
                .and_then(|p| pace(p, buckets, now))
                .map(|pace| round(pace.rate(s.hour_tokens)));
            let mut row = serde_json::to_value(s).unwrap_or_default();
            row["pctPerHour"] = json!(pct);
            row
        })
        .collect();

    json!({
        "readAt": now,
        "days": days,
        "tools": tools,
        "models": models,
        "sessions": sessions,
        "sessionsPartial": live.partial,
    })
}

/// Token totals over a range of buckets.
#[derive(Default)]
struct Tokens {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    requests: u64,
    cents: f64,
    timed_output: u64,
    timed_ms: u64,
}

impl Tokens {
    fn add(&mut self, b: &history::HourBucket) {
        self.input += b.input;
        self.output += b.output;
        self.cache_read += b.cache_read;
        self.cache_write += b.cache_write;
        self.requests += b.requests;
        self.cents += b.cents;
        self.timed_output += b.timed_output;
        self.timed_ms += b.timed_ms;
    }

    /// The tokens that count toward limits, as `tokens_between`.
    fn fresh(&self) -> u64 {
        self.input + self.output + self.cache_write
    }

    /// `cents` is null for a tool that reports no spend, so it never reads as free.
    fn json(&self, source: &str) -> Value {
        json!({
            "input": self.input,
            "output": self.output,
            "cacheRead": self.cache_read,
            "cacheWrite": self.cache_write,
            "requests": self.requests,
            "cents": PRICED.contains(&source).then(|| round(self.cents)),
            // Timed output over timed time (docs/token-speed.md); null where no turn is timed.
            "tokPerSec": (self.timed_ms > 0).then(|| round(self.timed_output as f64 * 1000.0 / self.timed_ms as f64)),
        })
    }
}

fn round(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(message: &Value) -> Option<Value> {
        answer(message, |tool, days| json!({"tool": tool, "days": days}))
    }

    #[test]
    fn initialize_lists_and_calls_both_tools() {
        let init = ask(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-03-26"}}))
        .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "tokai");
        let newest = ask(&json!({"jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": {"protocolVersion": "1999-01-01"}}))
        .unwrap();
        assert_eq!(newest["result"]["protocolVersion"], PROTOCOL[0]);

        let list = ask(&json!({"jsonrpc": "2.0", "id": "l", "method": "tools/list"})).unwrap();
        assert_eq!(list["id"], "l");
        assert_eq!(list["result"]["tools"][0]["name"], REPORT);
        assert_eq!(list["result"]["tools"][1]["name"], BANKED);

        let call = |name: &str, arguments: Value| {
            ask(&json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {"name": name, "arguments": arguments}}))
            .unwrap()["result"]
                .clone()
        };
        let banked = call(BANKED, json!({}));
        assert_eq!(banked["structuredContent"]["tool"], BANKED);
        assert_eq!(banked["isError"], false);
        assert_eq!(
            call(REPORT, json!({}))["structuredContent"]["days"],
            DEFAULT_DAYS
        );
        assert_eq!(
            call(REPORT, json!({"days": 30}))["structuredContent"]["days"],
            30
        );
    }

    #[test]
    fn bad_requests_get_json_rpc_errors_and_notifications_get_nothing() {
        let code = |reply: Option<Value>| reply.unwrap()["error"]["code"].as_i64();
        // A notification (no id) and a client's response (no method) get no reply.
        assert_eq!(
            ask(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})),
            None
        );
        assert_eq!(ask(&json!({"jsonrpc": "2.0", "id": 9, "result": {}})), None);
        assert_eq!(
            code(ask(&json!({"jsonrpc": "2.0", "id": 1, "method": "nope"}))),
            Some(-32601)
        );
        assert_eq!(
            code(ask(&json!({"jsonrpc": "1.0", "id": 1, "method": "ping"}))),
            Some(-32600)
        );
        assert_eq!(
            code(ask(&json!({"jsonrpc": "2.0", "id": [1], "method": "ping"}))),
            Some(-32600)
        );
        assert_eq!(code(ask(&json!([1, 2]))), Some(-32600));
        assert_eq!(
            code(ask(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "redeem"}})
            )),
            Some(-32602)
        );
        assert_eq!(
            code(ask(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": BANKED, "arguments": {"days": 3}}})
            )),
            Some(-32602)
        );
        for days in [json!(0), json!(31), json!(2.5), json!("7")] {
            assert_eq!(
                code(ask(
                    &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": REPORT, "arguments": {"days": days}}})
                )),
                Some(-32602)
            );
        }
        assert_eq!(
            code(ask(
                &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": REPORT, "arguments": {"all": true}}})
            )),
            Some(-32602)
        );
    }

    #[test]
    fn the_report_gives_pace_tokens_and_session_rates() {
        use crate::alerts::tests::{session, spike_snap, week_tokens, NOW};
        // Codex weekly at 50% with 84 h left and 1M tokens 10 h ago: 50/84 %/h
        // lasts to the reset; the last 24 h ran at 50/24 %/h, which spends the
        // rest in 24 h, before the reset. A 100k-token hour is 5%/h.
        let mut snapshot = spike_snap(50);
        let mut cursor = snapshot.providers[0].clone();
        cursor.source = "cursor".into();
        cursor.status = ProviderStatus::NotSetUp;
        snapshot.providers.push(cursor);
        let live = sessions::ActiveSessions {
            sessions: vec![session("codex", "a", 100_000)],
            partial: false,
            read_at: NOW,
        };
        let r = build_report(&snapshot, &week_tokens("codex", 1_000_000), &live, 7, NOW);

        assert_eq!(
            r["tools"].as_array().unwrap().len(),
            1,
            "not set up is left out"
        );
        let w = &r["tools"][0]["weekly"];
        assert_eq!(w["usedPct"], 50.0);
        assert_eq!(w["hoursLeft"], 84.0);
        assert_eq!(w["idealPctPerHour"], 0.6);
        assert_eq!(w["lastHourPctPerHour"], 0.0);
        assert_eq!(w["last24hPctPerHour"], 2.08);
        let runs_out = w["runsOutAt"].as_i64().unwrap();
        assert!(
            (NOW + 86_399..=NOW + 86_400).contains(&runs_out),
            "{runs_out}"
        );
        assert_eq!(r["tools"][0]["tokens"]["output"], 1_000_000);
        assert_eq!(r["tools"][0]["tokens"]["cacheRead"], 9_999_999);
        assert_eq!(
            r["tools"][0]["tokens"]["cents"],
            Value::Null,
            "Codex reports no spend"
        );
        assert_eq!(r["models"][0]["model"], "m");
        assert_eq!(r["sessions"][0]["pctPerHour"], 5.0);

        // A 1-day report leaves the 10-hour-old tokens in; tokens older than the range drop out.
        let old = history::HourBucket {
            hour: NOW - 3 * 86_400,
            ..week_tokens("codex", 7)[0].clone()
        };
        let r = build_report(&snapshot, &[old], &live, 1, NOW);
        assert_eq!(r["tools"][0]["tokens"]["output"], 0);
        assert_eq!(r["models"], json!([]));
    }
}
