//! Sessions with recent activity, for the Active agents card in Analytics.
//!
//! Transcripts are gigabytes, so nothing here reads a whole file. Per file:
//! one probe of the last 64 KB finds the last event time (files not touched
//! in the last half hour stop there), then a 512 KB head read gives the
//! project and a short title, and a tail read (4 MB, or back an hour) gives the
//! model, the tokens of the last hour and the last turn's context. The whole
//! pass stops at a deadline and returns what it has. Message text is read only to cut a title of at most 80 characters; nothing else leaves here.
//!
//! A new source adds one row to `SOURCES`. Transcript sources (Claude, Codex)
//! give a lister for candidate files and a reader for one file; `from_files`
//! runs them. Database sources (OpenCode, agy) have their own `active_sessions`
//! that opens the SQLite read-only (`sqlite.rs`) and reads only the sessions
//! or conversations whose last event falls in the window.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::session_codex::{codex_files, codex_session};
use super::speed::{self, ClaudeClock, Speed};
use super::spent::{last_subagent_event, Spent};
use super::tail::{has, last_event, lines, read_back_to, read_window, recent_part};
use super::{agents, agy, claude, leaks, opencode};
use crate::providers::timefmt::{now_unix_ms, parse_iso_to_unix};

/// A session is active when its last event is this recent.
pub(super) const ACTIVE_SECS: i64 = 30 * 60;
pub(super) const HOUR_SECS: i64 = 3600;
pub(super) const HEAD_BYTES: u64 = 512 << 10;
/// Lines longer than this are skipped unparsed (huge tool results, images).
pub(super) const MAX_LINE: usize = 1 << 20;
pub(super) const MAX_SESSIONS: usize = 24;
const DEADLINE: Duration = Duration::from_secs(5);
const TITLE_CHARS: usize = 80;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveSession {
    pub source: String,
    /// Claude Code: the account's folder key ("" for the default, left out).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
    pub id: String,
    /// The session's own name, or the start of its first prompt (80 characters at most).
    pub title: String,
    /// Last folder of the working directory.
    pub project: String,
    pub model: String,
    /// First event seen, unix seconds.
    pub started_at: i64,
    /// Last event, unix seconds.
    pub last_at: i64,
    /// Input, output and cache writes of the last hour, Claude subagents' too (`spent.rs`).
    pub hour_tokens: u64,
    /// Input and cache tokens of the last turn: how full the context is.
    pub context_tokens: u64,
    #[serde(flatten)]
    pub speed: Speed,
    #[serde(flatten)]
    pub leaks: leaks::Leaks,
    #[serde(flatten)]
    pub agents: agents::Agents,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveSessions {
    pub sessions: Vec<ActiveSession>,
    /// True when the deadline stopped the read early.
    pub partial: bool,
    pub read_at: i64,
}

type Lister = fn(since: i64) -> Vec<PathBuf>;
/// (file, now, last event) -> session.
type Reader = fn(&Path, i64, i64) -> Option<ActiveSession>;

/// One source's newest sessions, and whether the deadline stopped the read early.
type Source = fn(now: i64, deadline: Instant) -> (Vec<ActiveSession>, bool);

const SOURCES: &[(&str, Source)] = &[
    ("claude", |now, deadline| {
        from_files(now, deadline, claude::session_files, claude_session)
    }),
    ("codex", |now, deadline| {
        from_files(now, deadline, codex_files, codex_session)
    }),
    ("opencode", opencode::active_sessions),
    ("agy", agy::active_sessions),
];

pub(crate) fn collect() -> ActiveSessions {
    let now = (now_unix_ms() / 1000) as i64;
    let deadline = Instant::now() + DEADLINE;
    let mut partial = false;
    let mut sessions = Vec::new();
    for (_, source) in SOURCES {
        let (found, cut) = source(now, deadline);
        sessions.extend(found);
        if cut {
            partial = true;
            break;
        }
    }
    agents::link(&mut sessions);
    sessions.sort_by_key(|b| std::cmp::Reverse((b.hour_tokens, b.last_at)));
    sessions.truncate(MAX_SESSIONS);
    ActiveSessions {
        sessions,
        partial,
        read_at: now,
    }
}

fn from_files(
    now: i64,
    deadline: Instant,
    list: Lister,
    read: Reader,
) -> (Vec<ActiveSession>, bool) {
    let mut sessions = Vec::new();
    // File times can lie (a copy or a sync touches everything), so the
    // last event inside each file decides, not the file time.
    let mut live = Vec::new();
    for path in list(now - ACTIVE_SECS) {
        if Instant::now() > deadline {
            return (sessions, true);
        }
        // A Claude session waiting on its subagents is at work, not idle.
        let last = last_event(&path).max(last_subagent_event(&path, now - ACTIVE_SECS));
        let last = last.unwrap_or(0);
        if last >= now - ACTIVE_SECS {
            live.push((last, path));
        }
    }
    live.sort_by_key(|b| std::cmp::Reverse(b.0));
    for (last, path) in live.into_iter().take(MAX_SESSIONS) {
        if Instant::now() > deadline {
            return (sessions, true);
        }
        sessions.extend(read(&path, now, last));
    }
    (sessions, false)
}

// --- Claude Code ---------------------------------------------------------

#[derive(Default)]
struct Meta {
    cwd: Option<String>,
    started: Option<i64>,
    ai_title: Option<String>,
    /// Set by `/rename`; wins over the generated title.
    custom_title: Option<String>,
    prompt: Option<String>,
}

#[derive(Deserialize)]
struct MetaLine {
    #[serde(rename = "type")]
    kind: Option<String>,
    cwd: Option<String>,
    #[serde(rename = "aiTitle")]
    ai_title: Option<String>,
    #[serde(rename = "customTitle")]
    custom_title: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "isMeta")]
    is_meta: Option<bool>,
    message: Option<MetaMessage>,
}

#[derive(Deserialize)]
struct MetaMessage {
    content: Option<Content>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Blocks(Vec<Block>),
}

#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: Option<String>,
    text: Option<String>,
}

impl Meta {
    fn add(&mut self, buf: &[u8], skip_first: bool) {
        for raw in lines(buf, skip_first) {
            if raw.len() > MAX_LINE || !(has(raw, b"-title\"") || has(raw, b"\"type\":\"user\"")) {
                continue;
            }
            let Ok(line) = serde_json::from_slice::<MetaLine>(raw) else {
                continue;
            };
            match line.kind.as_deref() {
                Some("ai-title")
                    if line
                        .ai_title
                        .as_deref()
                        .is_some_and(|t| !t.trim().is_empty()) =>
                {
                    self.ai_title = line.ai_title;
                }
                Some("custom-title")
                    if line
                        .custom_title
                        .as_deref()
                        .is_some_and(|t| !t.trim().is_empty()) =>
                {
                    self.custom_title = line.custom_title;
                }
                Some("user") => {
                    if self.cwd.is_none() {
                        self.cwd = line.cwd;
                    }
                    if self.started.is_none() {
                        self.started = line.timestamp.as_deref().and_then(parse_iso_to_unix);
                    }
                    if self.prompt.is_none() && line.is_meta != Some(true) {
                        self.prompt = line
                            .message
                            .and_then(|m| m.content)
                            .and_then(first_prompt_text);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The first text block that is the person's own words, not a wrapper such as `<command-name>`.
fn first_prompt_text(content: Content) -> Option<String> {
    let texts: Vec<String> = match content {
        Content::Text(text) => vec![text],
        Content::Blocks(blocks) => blocks
            .into_iter()
            .filter(|b| b.kind.as_deref() == Some("text"))
            .filter_map(|b| b.text)
            .collect(),
    };
    texts
        .into_iter()
        .find(|t| !t.trim().is_empty() && !t.trim_start().starts_with('<'))
        .map(|t| short_title(&t))
}

fn claude_session(path: &Path, now: i64, last_at: i64) -> Option<ActiveSession> {
    let (head, _) = read_window(path, 0, HEAD_BYTES).ok()?;
    let (tail, tail_start) = read_back_to(path, now - HOUR_SECS).ok()?;
    let mut meta = Meta::default();
    meta.add(&head, false);
    meta.add(&tail, tail_start > 0);

    let mut spent = Spent::new(now);
    let (mut clock, mut turns) = (ClaudeClock::default(), Vec::new());
    // (time, model, context) of the newest reply.
    let mut newest: Option<(i64, String, u64)> = None;
    for raw in lines(&tail, tail_start > 0) {
        if has(raw, b"\"type\":\"user\"") {
            let tool_result = has(raw, b"\"tool_result\"");
            let closed = speed::claude_user_ms(raw).and_then(|ms| clock.user(ms, tool_result));
            turns.extend(closed.map(|(_, turn)| turn));
            continue;
        }
        if raw.len() > MAX_LINE || !has(raw, b"\"usage\"") {
            continue;
        }
        let Some((hash, at, model, t)) = claude::parse(raw, 0) else {
            continue;
        };
        // Every line of a reply moves its end; its tokens count once.
        if let Some(ms) = speed::claude_line_ms(raw) {
            let closed = clock.reply(hash, at, &model, t.output, ms);
            turns.extend(closed.map(|(_, turn)| turn));
        }
        if !spent.add(hash, at, &t) {
            continue;
        }
        if newest.as_ref().is_none_or(|n| at >= n.0) {
            newest = Some((at, model, t.input + t.cache_read + t.cache_write));
        }
    }
    turns.extend(clock.finish().map(|(_, turn)| turn));
    spent.add_subagents(path);
    let (recent, cut) = recent_part(&tail, tail_start);
    let (_, model, context_tokens) = newest.unwrap_or((0, String::new(), 0));
    Some(ActiveSession {
        source: "claude".into(),
        account: claude::account_of(path, &claude::roots()),
        id: file_stem(path),
        title: meta
            .custom_title
            .or(meta.ai_title)
            .map(|t| short_title(&t))
            .or(meta.prompt)
            .unwrap_or_else(|| "Untitled session".into()),
        project: project_name(meta.cwd.as_deref()),
        model,
        started_at: meta.started.unwrap_or(last_at),
        last_at,
        hour_tokens: spent.hour,
        context_tokens,
        speed: Speed::of(&turns, spent.burn),
        leaks: leaks::claude(recent, cut),
        agents: agents::claude(path),
    })
}

// --- Shared helpers ------------------------------------------------------

pub(super) fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(super) fn project_name(cwd: Option<&str>) -> String {
    cwd.map(|c| c.trim_end_matches(['/', '\\']))
        .and_then(|c| c.rsplit(['/', '\\']).next())
        .unwrap_or_default()
        .to_string()
}

pub(super) fn short_title(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= TITLE_CHARS {
        return flat;
    }
    let cut: String = flat.chars().take(TITLE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_half_written_last_record_does_not_hide_the_session() {
        let path = std::env::temp_dir().join(format!("tokai-h04-{}.jsonl", std::process::id()));
        let fresh = r#"{"type":"assistant","timestamp":"2026-12-07T12:00:00.000Z"}"#;
        std::fs::write(&path, format!("{fresh}\n")).unwrap();
        let want = parse_iso_to_unix("2026-12-07T12:00:00Z");
        assert_eq!(last_event(&path), want);
        // The writer has started the next record but not its timestamp value.
        std::fs::write(
            &path,
            format!("{fresh}\n{{\"type\":\"user\",\"timestamp\":\"2026-12"),
        )
        .unwrap();
        let got = last_event(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(got, want, "a partial line hid the last complete event");
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tokai-sessions-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn iso(secs: i64) -> String {
        // Days since the epoch to a civil date (Howard Hinnant's algorithm).
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
            rem / 3600,
            rem % 3600 / 60,
            rem % 60
        )
    }

    fn claude_reply(at: i64, id: &str, input: u64, output: u64, read: u64, write: u64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"{}","requestId":"req_{id}","message":{{"id":"msg_{id}","model":"claude-opus-5-5","usage":{{"input_tokens":{input},"output_tokens":{output},"cache_read_input_tokens":{read},"cache_creation_input_tokens":{write}}}}}}}"#,
            iso(at)
        )
    }

    #[test]
    fn claude_session_reads_title_project_hour_and_context() {
        let dir = temp_dir("claude");
        let path = dir.join("abc.jsonl");
        let now = 1_800_000_000;
        let mut body = String::new();
        body += &format!(
            r#"{{"type":"user","cwd":"/work/my-app","timestamp":"{}","message":{{"role":"user","content":[{{"type":"text","text":"<system-reminder>skip me</system-reminder>"}},{{"type":"text","text":"Fix   the login\nbug"}}]}}}}"#,
            iso(now - 7200)
        );
        body.push('\n');
        // Older than the hour, a streamed duplicate, then two replies in the hour.
        for line in [
            claude_reply(now - 5000, "old", 1, 100, 0, 0),
            claude_reply(now - 600, "a", 10, 200, 5000, 300),
            claude_reply(now - 600, "a", 10, 200, 5000, 300),
            claude_reply(now - 60, "b", 20, 400, 9000, 100),
        ] {
            body += &line;
            body.push('\n');
        }
        fs::write(&path, body).unwrap();

        assert_eq!(last_event(&path), Some(now - 60));
        let s = claude_session(&path, now, now - 60).unwrap();
        assert_eq!(s.title, "Fix the login bug");
        assert_eq!(s.project, "my-app");
        assert_eq!(s.model, "claude-opus-5-5");
        // Fresh tokens in the hour: (10+200+300) + (20+400+100), the duplicate counted once.
        assert_eq!(s.hour_tokens, 510 + 520);
        // Context of the newest reply: input + cache read + cache write.
        assert_eq!(s.context_tokens, 20 + 9000 + 100);
        assert_eq!(s.started_at, now - 7200);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn claude_session_reports_its_last_turn_speed_and_burn() {
        let dir = temp_dir("claude-speed");
        let path = dir.join("speed.jsonl");
        let now = 1_800_000_000;
        // ms after now - 120 s.
        let at = |ms: i64| {
            let t = (now - 120) * 1000 + ms;
            format!("{}.{:03}Z", iso(t / 1000).trim_end_matches('Z'), t % 1000)
        };
        let user = |ms: i64, tool: bool| {
            let content = if tool {
                r#"[{"type":"tool_result","content":"ok"}]"#
            } else {
                r#""go""#
            };
            format!(
                r#"{{"type":"user","timestamp":"{}","message":{{"role":"user","content":{content}}}}}"#,
                at(ms)
            )
        };
        let reply = |ms: i64, id: &str, out: u64| {
            format!(
                r#"{{"type":"assistant","timestamp":"{}","requestId":"r-{id}","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":100,"output_tokens":{out},"cache_creation_input_tokens":0}}}}}}"#,
                at(ms)
            )
        };
        let lines = [
            user(0, false),
            reply(20_000, "a", 1_500),
            reply(30_000, "a", 1_500),
            user(40_000, true),
            // A 12-token acknowledgement: counted, never timed.
            reply(40_050, "b", 12),
            user(41_000, true),
            reply(51_000, "c", 1_000),
        ];
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        let s = claude_session(&path, now, now - 60).unwrap();
        let _ = fs::remove_dir_all(&dir);
        // The newest reply is still open: shown as far as it is written.
        assert_eq!(s.speed.last_turn_tok_s, Some(100.0), "1,000 tokens in 10 s");
        assert_eq!(
            (s.speed.last_turn_output, s.speed.last_turn_ms),
            (Some(1_000), Some(10_000))
        );
        // 2,500 tokens over 40 s, the acknowledgement left out.
        assert_eq!(s.speed.recent_tok_s, Some(62.5));
        // (100 + 1,500) + (100 + 12) + (100 + 1,000) in 5 minutes.
        assert_eq!(s.speed.burn_per_min, Some(2_812 / 5));
    }

    #[test]
    fn claude_title_prefers_the_session_name() {
        let dir = temp_dir("title");
        let path = dir.join("t.jsonl");
        let now = 1_800_000_000;
        let long = "x".repeat(300);
        let body = format!(
            "{{\"type\":\"user\",\"cwd\":\"/a/b/\",\"timestamp\":\"{}\",\"message\":{{\"role\":\"user\",\"content\":\"{long}\"}}}}\n{{\"type\":\"ai-title\",\"aiTitle\":\"Buy menu migration\"}}\n{}\n",
            iso(now - 100),
            claude_reply(now - 50, "a", 1, 1, 1, 1)
        );
        fs::write(&path, &body).unwrap();
        assert_eq!(
            claude_session(&path, now, now - 50).unwrap().title,
            "Buy menu migration"
        );

        // Without a session name the prompt is cut to 80 characters.
        fs::write(&path, body.replace("ai-title", "other")).unwrap();
        let title = claude_session(&path, now, now - 50).unwrap().title;
        assert_eq!(title.chars().count(), TITLE_CHARS);
        assert!(title.ends_with('…'));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_busy_hour_past_the_usual_tail_still_counts() {
        let dir = temp_dir("big");
        let path = dir.join("big.jsonl");
        let now = 1_800_000_000;
        // 6 MB of one-line filler (a cut line at the tail window start) between two
        // replies of the last hour. The 4 MB tail alone missed the first one (#136).
        let mut body = claude_reply(now - 7_200, "old", 50_000_000, 0, 0, 0) + "\n";
        body += &(claude_reply(now - 300, "early", 1_000_000, 0, 0, 0) + "\n");
        let filler = format!(
            "{{\"type\":\"attachment\",\"pad\":\"{}\"}}\n",
            "p".repeat(50_000)
        );
        for _ in 0..(6 << 20) / filler.len() + 1 {
            body += &filler;
        }
        body += &claude_reply(now - 30, "late", 7, 3, 100, 0);
        body.push('\n');
        fs::write(&path, body).unwrap();

        let s = claude_session(&path, now, now - 30).unwrap();
        assert_eq!(s.hour_tokens, 1_000_010, "the hour, and nothing before it");
        assert_eq!(s.context_tokens, 107);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn codex_session_counts_what_the_totals_grew_by_in_the_hour() {
        let dir = temp_dir("codex");
        let path = dir.join("rollout.jsonl");
        let now = 1_800_000_000;
        let count = |at: i64, input: u64, cached: u64, output: u64, last: u64| {
            format!(
                r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{output}}},"last_token_usage":{{"input_tokens":{last}}}}}}}}}"#,
                iso(at)
            )
        };
        let lines = [
            format!(
                r#"{{"timestamp":"{}","type":"session_meta","payload":{{"id":"sess-1","timestamp":"{}","cwd":"/home/me/api"}}}}"#,
                iso(now - 9000),
                iso(now - 9000)
            ),
            format!(
                r#"{{"timestamp":"{}","type":"response_item","payload":{{"type":"message","role":"user","content":[{{"type":"input_text","text":"<codex_internal_context>x</codex_internal_context>"}},{{"type":"input_text","text":"Add the retry queue"}}]}}}}"#,
                iso(now - 8990)
            ),
            format!(
                r#"{{"timestamp":"{}","type":"turn_context","payload":{{"model":"gpt-6.1-terra"}}}}"#,
                iso(now - 8980)
            ),
            // Before the hour: 1000 in (800 cached), 50 out.
            count(now - 5000, 1000, 800, 50, 1000),
            // In the hour: +500 in (+400 cached), +30 out -> 100 + 30 fresh.
            count(now - 900, 1500, 1200, 80, 1500),
            count(now - 900, 1500, 1200, 80, 1500),
            count(now - 100, 1600, 1250, 90, 1600),
        ];
        fs::write(&path, lines.join("\n") + "\n").unwrap();

        let s = codex_session(&path, now, now - 100).unwrap();
        assert_eq!(s.id, "sess-1");
        assert_eq!(s.title, "Add the retry queue");
        assert_eq!(s.project, "api");
        assert_eq!(s.model, "gpt-6.1-terra");
        // (100 + 30) + (50 + 10); repeated totals count once.
        assert_eq!(s.hour_tokens, 190);
        assert_eq!(s.context_tokens, 1600);
        assert_eq!(s.started_at, now - 9000);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn last_event_decides_activity_not_the_file_time() {
        let dir = temp_dir("probe");
        let path = dir.join("old.jsonl");
        let now = 1_800_000_000;
        fs::write(&path, claude_reply(now - 86_400, "a", 1, 1, 1, 1) + "\n").unwrap();
        assert_eq!(last_event(&path), Some(now - 86_400));
        fs::write(&path, "no timestamps here\n").unwrap();
        assert_eq!(last_event(&path), None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Reads this machine's real transcripts: `TOKAI_LIVE_TESTS=1 cargo test --release live_sessions -- --nocapture`.
    /// Prints counts and timings only, never titles.
    #[test]
    fn live_sessions_summary() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        let started = Instant::now();
        let found = collect();
        log!(
            "active sessions: {} in {:.2}s (partial: {})",
            found.sessions.len(),
            started.elapsed().as_secs_f64(),
            found.partial
        );
        let now = (now_unix_ms() / 1000) as i64;
        for (id, source) in SOURCES {
            let began = Instant::now();
            let (rows, _) = source(now, Instant::now() + DEADLINE);
            log!(
                "  source {id}: {} sessions in {:.3}s",
                rows.len(),
                began.elapsed().as_secs_f64()
            );
        }
        for s in &found.sessions {
            log!(
                "  {} model={} hour_tokens={} context={} idle={}s title_chars={}",
                s.source,
                s.model,
                s.hour_tokens,
                s.context_tokens,
                found.read_at - s.last_at,
                s.title.chars().count()
            );
        }
    }
}
