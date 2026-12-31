//! Claude Code transcripts: every assistant reply records its model and token
//! usage. A reply is written several times while it streams (identical usage
//! each time), and resumed sessions copy earlier replies into new files, so
//! replies are counted once by message id + request id.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

pub(super) use super::claude_line::parse;
use super::claude_line::{reply_of, ClaudeLine, Reply};
pub(super) use super::claude_roots::{account_of, roots};
use super::claude_roots::{tagged, totals_of, BucketMap};
use super::leaks::{ClaudeScan, Leaks};
use super::sessions::project_name;
use super::speed::{self, ClaudeClock, Closed};
use super::spent::subagent_logs;
use super::stats::FileStats;
use super::tail::{has, modified};
use super::work::Step;
use super::{add_to, read_new_lines, recent_jsonl, FileCursor, Scan, SourceRead, Totals};
use serde::{Deserialize, Serialize};

const INDEX: &str = "history-claude";
/// 5: when agents worked is kept too (#167), so every log is read again once.
/// 6: totals are kept per config folder, so each account's tokens stay apart.
const VERSION: u32 = 6;
/// Mixed into a reply's key to mark its timing as counted in `seen`.
const TIMED: u64 = 0x7469_6d65_6400_0001;

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    files: HashMap<String, FileCursor>,
    /// Reply key hash -> hour it was counted in, so it is counted once.
    seen: HashMap<u64, i64>,
    /// Config folder key -> its hourly totals.
    totals: HashMap<String, Totals>,
}

/// Sessions written to since `since`, by their own log or a subagent's. The
/// subagents' logs sit in nested folders and belong to their session.
pub(super) fn session_files(since: i64) -> Vec<PathBuf> {
    let projects = roots()
        .into_iter()
        .filter_map(|r| std::fs::read_dir(r.dir).ok());
    let files = projects
        .flatten()
        .flatten()
        .filter_map(|project| std::fs::read_dir(project.path()).ok());
    files
        .flatten()
        .flatten()
        .filter(|file| file.path().extension().is_some_and(|e| e == "jsonl"))
        .filter(|file| {
            modified(file).is_some_and(|m| m >= since)
                || !subagent_logs(&file.path(), since).is_empty()
        })
        .map(|file| file.path())
        .collect()
}

pub(super) fn read(since: i64, _now: i64, scan: Scan) -> SourceRead {
    let roots = roots();
    if roots.is_empty() {
        return SourceRead::not_set_up("claude", "No Claude Code transcripts on this machine.");
    }
    let mut index: Index = scan.load(INDEX, VERSION);
    index.version = VERSION;
    // A folder no longer read (hidden in Settings) takes its totals with it:
    // its files are dropped below, so showing it again reads them afresh.
    let mut totals: HashMap<String, BucketMap> = std::mem::take(&mut index.totals)
        .into_iter()
        .filter(|(folder, _)| roots.iter().any(|r| r.folder == *folder))
        .map(|(folder, t)| (folder, t.into_map()))
        .collect();

    let mut folder_of: HashMap<PathBuf, String> = HashMap::new();
    let files: Vec<PathBuf> = roots
        .iter()
        .flat_map(|r| recent_jsonl(&r.dir, since).into_iter().map(move |p| (p, r)))
        .map(|(path, root)| {
            folder_of.insert(path.clone(), root.folder.clone());
            path
        })
        .collect();
    let mut failed = 0;
    // Files are read on worker threads a chunk at a time, then counted in file
    // order, so a reply copied into several files still counts in the first.
    for chunk in files.chunks(CHUNK) {
        let jobs: Vec<(PathBuf, FileCursor)> = chunk
            .iter()
            .map(|path| {
                let key = path.to_string_lossy().to_string();
                (path.clone(), index.files.remove(&key).unwrap_or_default())
            })
            .collect();
        for read in read_parallel(jobs, since) {
            failed += usize::from(read.failed);
            let key = read.path.to_string_lossy().to_string();
            let folder = folder_of.get(&read.path).cloned().unwrap_or_default();
            let into = totals.entry(folder).or_default();
            let cursor = count_file(read, &mut index.seen, into, since);
            index.files.insert(key, cursor);
        }
        // A first scan can take a while; keep progress if Tokai quits midway.
        index.totals = totals_of(&totals, since);
        scan.save(INDEX, &index);
    }

    // Forget files and replies that have aged out of the window.
    let live: std::collections::HashSet<String> = files
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    index.files.retain(|k, _| live.contains(k));
    index.seen.retain(|_, hour| *hour >= since);
    index.totals = totals_of(&totals, since);
    scan.save(INDEX, &index);
    let stats = index
        .files
        .iter()
        .map(|(path, cursor)| FileStats {
            source: "claude",
            path: path.clone(),
            stats: cursor.stats.clone(),
        })
        .collect();

    let note = if failed > 0 {
        format!(
            "{} transcripts read, {failed} unreadable",
            files.len() - failed
        )
    } else {
        format!("{} transcripts read", files.len())
    };
    SourceRead {
        stats,
        ..SourceRead::ok("claude", tagged(index.totals, &roots), note)
    }
}
/// Files read in parallel per chunk; progress is saved after each chunk.
const CHUNK: usize = 64;

/// What one transcript's appended lines hold, read on a worker thread.
struct FileRead {
    path: PathBuf,
    cursor: FileCursor,
    /// Replies in file order, not yet deduplicated.
    replies: Vec<Reply>,
    /// Replies whose turn closed in this read, with their timing.
    timings: Vec<Closed>,
    leaks: Leaks,
    project: Option<String>,
    failed: bool,
}

/// Read every job on up to 8 threads; the reads come back in job order.
fn read_parallel(jobs: Vec<(PathBuf, FileCursor)>, since: i64) -> Vec<FileRead> {
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(1, 8)
        .min(jobs.len());
    let queue = Mutex::new(jobs.into_iter().enumerate().rev().collect::<Vec<_>>());
    let next = || queue.lock().ok().and_then(|mut q| q.pop());
    let mut reads: Vec<(usize, FileRead)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while let Some((n, (path, cursor))) = next() {
                        done.push((n, read_file(path, cursor, since)));
                    }
                    done
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .flatten()
            .collect()
    });
    reads.sort_by_key(|(n, _)| *n);
    reads.into_iter().map(|(_, read)| read).collect()
}

/// Parse a transcript's appended lines once each: replies, project and leak counts.
fn read_file(path: PathBuf, mut cursor: FileCursor, since: i64) -> FileRead {
    // A file that shrank was rewritten: its stats go with the old cursor.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() < cursor.offset) {
        cursor = FileCursor::default();
    }
    let mut scan = ClaudeScan::default();
    let mut replies = Vec::new();
    let mut timings = Vec::new();
    let mut clock: ClaudeClock = serde_json::from_value(cursor.state.clone()).unwrap_or_default();
    let mut project = None;
    let mut need_project = cursor.stats.project.is_empty();
    let mut work = std::mem::take(&mut cursor.stats.work);
    let needles: [&[u8]; 2] = [b"\"usage\"", b"\"type\":\"user\""];
    let result = read_new_lines(&path, &mut cursor, &needles, |raw| {
        let leak = ClaudeScan::wants(raw);
        let usage = has(raw, b"\"usage\"");
        let cwd = need_project && has(raw, b"\"cwd\"");
        // Every user line, tool results too, starts the next reply's clock.
        if has(raw, b"\"type\":\"user\"") {
            let tool_result = has(raw, b"\"tool_result\"");
            if let Some(ms) = speed::claude_user_ms(raw) {
                timings.extend(clock.user(ms, tool_result));
                let step = if tool_result {
                    Step::Agent
                } else {
                    Step::Prompt
                };
                work.step(ms / 1000, step);
            }
        }
        if !(leak || usage || cwd) {
            return;
        }
        let Ok(line) = serde_json::from_slice::<ClaudeLine>(raw) else {
            // An odd line the typed read rejects: still count its tokens the old way.
            replies.extend(usage.then(|| parse(raw, since)).flatten());
            return;
        };
        if leak {
            scan.parsed(&line);
        }
        if cwd {
            let name = project_name(line.cwd.as_deref());
            need_project = name.is_empty();
            project = (!name.is_empty()).then_some(name);
        }
        let ms = speed::line_ms(line.timestamp.as_deref());
        if let Some(ms) = ms.filter(|_| usage && line.kind.as_deref() == Some("assistant")) {
            work.claude_reply(ms / 1000, raw);
        }
        if let Some(reply) = reply_of(&line, since).filter(|_| usage) {
            if let Some(ms) = ms {
                let (key, at, model, tokens) = &reply;
                timings.extend(clock.reply(*key, *at, model, tokens.output, ms));
            }
            replies.push(reply);
        }
    });
    cursor.state = serde_json::to_value(&clock).unwrap_or_default();
    cursor.stats.work = work;
    FileRead {
        path,
        cursor,
        replies,
        timings,
        leaks: scan.leaks,
        project,
        failed: result.is_err(),
    }
}

/// Count a file's replies once each and fold them into its session stats.
fn count_file(
    read: FileRead,
    seen: &mut HashMap<u64, i64>,
    totals: &mut BucketMap,
    since: i64,
) -> FileCursor {
    let mut cursor = read.cursor;
    let mut stats = std::mem::take(&mut cursor.stats);
    if let Some(project) = read.project {
        stats.project = project;
    }
    for (hash, at, model, tokens) in read.replies {
        if let Some(hash) = hash {
            if seen.contains_key(&hash) {
                continue;
            }
            seen.insert(hash, at);
        }
        add_to(totals, "claude", &model, at, &tokens);
        let context = tokens.input + tokens.cache_read + tokens.cache_write;
        stats.turn(at, &tokens, context);
    }
    // A reply copied into a resumed session is timed once too.
    for (reply, turn) in read.timings {
        if let Some(key) = reply.key.map(|k| k ^ TIMED) {
            if seen.insert(key, reply.at).is_some() {
                continue;
            }
        }
        speed::add_timed(
            totals,
            "claude",
            &reply.model,
            reply.at,
            (turn.output, turn.ms),
        );
    }
    if cursor.offset > 0 {
        stats.add_leaks(read.leaks, Leaks::default());
        stats.forget_before(since);
        cursor.stats = stats;
    }
    cursor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::timefmt::parse_iso_to_unix;

    #[test]
    fn a_reply_is_timed_once_from_its_prompt_to_its_last_line() {
        let dir = std::env::temp_dir().join(format!("tokai-claude-speed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let at = |t: &str| format!("2026-12-07T17:{t}Z");
        let user = |t: &str| {
            format!(
                r#"{{"type":"user","timestamp":"{}","message":{{"role":"user","content":"go"}}}}"#,
                at(t)
            )
        };
        let result = |t: &str| {
            format!(
                r#"{{"type":"user","timestamp":"{}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t","content":"ok"}}]}}}}"#,
                at(t)
            )
        };
        let reply = |t: &str, id: &str, out: u64| {
            format!(
                r#"{{"type":"assistant","timestamp":"{}","requestId":"r-{id}","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":10,"output_tokens":{out}}}}}}}"#,
                at(t)
            )
        };
        let session = [
            user("00:00.000"),
            reply("00:04.000", "a", 600),
            reply("00:10.000", "a", 600),
            // The tool runs 50 s; the next reply is timed from its result.
            result("01:00.000"),
            reply("01:05.500", "b", 300),
            user("02:00.000"),
        ];
        // A resumed session copies reply a, prompt and all.
        let copy = [
            user("00:00.000"),
            reply("00:10.000", "a", 600),
            user("00:30.000"),
        ];
        let files: Vec<PathBuf> = [session.join("\n"), copy.join("\n")]
            .iter()
            .enumerate()
            .map(|(n, body)| {
                let path = dir.join(format!("{n}.jsonl"));
                std::fs::write(&path, format!("{body}\n")).unwrap();
                path
            })
            .collect();
        let since = parse_iso_to_unix("2026-12-01T00:00:00Z").unwrap();
        let jobs = files
            .iter()
            .map(|p| (p.clone(), FileCursor::default()))
            .collect();
        let (mut seen, mut totals) = (HashMap::new(), HashMap::new());
        for read in read_parallel(jobs, since) {
            count_file(read, &mut seen, &mut totals, since);
        }
        let _ = std::fs::remove_dir_all(&dir);
        let timed = totals
            .values()
            .fold((0, 0), |(o, m), b| (o + b.timed_output, m + b.timed_ms));
        // a: 600 in 10 s; b: 300 in 5.5 s; the copy of a adds nothing.
        assert_eq!(timed, (900, 15_500));
        assert_eq!(totals.values().map(|b| b.output).sum::<u64>(), 900);
    }

    #[test]
    fn parallel_reads_count_a_copied_reply_once_in_file_order() {
        let dir = std::env::temp_dir().join(format!("tokai-claude-par-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let reply = |id: &str| {
            format!(
                r#"{{"type":"assistant","timestamp":"2026-12-07T17:00:00Z","requestId":"r-{id}","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":10,"output_tokens":1}},"content":[{{"type":"tool_use","id":"t-{id}","name":"Read","input":{{}}}}]}}}}"#
            )
        };
        // A resumed session copies the first file's reply; an odd line still counts its tokens.
        let first = format!("{{\"type\":\"user\",\"cwd\":\"/work/tokai\",\"message\":{{\"content\":\"go\"}}}}\n{}\n", reply("a"));
        let odd = r#"{"type":"assistant","timestamp":"2026-12-07T17:05:00Z","message":{"id":"c","model":"claude-opus-5-5","usage":{"input_tokens":5},"content":[{"type":"tool_use","input":"not an object"}]}}"#;
        let second = format!("{}\n{}\n{odd}\n", reply("a"), reply("b"));
        let files: Vec<PathBuf> = [first, second]
            .iter()
            .enumerate()
            .map(|(n, body)| {
                let path = dir.join(format!("{n}.jsonl"));
                std::fs::write(&path, body).unwrap();
                path
            })
            .collect();
        let since = parse_iso_to_unix("2026-12-01T00:00:00Z").unwrap();
        let jobs = files
            .iter()
            .map(|p| (p.clone(), FileCursor::default()))
            .collect();
        let (mut seen, mut totals) = (HashMap::new(), HashMap::new());
        let cursors: Vec<FileCursor> = read_parallel(jobs, since)
            .into_iter()
            .map(|read| count_file(read, &mut seen, &mut totals, since))
            .collect();
        let _ = std::fs::remove_dir_all(&dir);

        let input: u64 = totals.values().map(|b| b.input).sum();
        assert_eq!(
            input,
            10 + 10 + 5,
            "reply a counted once, b and the odd line once each"
        );
        assert_eq!(cursors[0].stats.project, "tokai");
        assert_eq!(
            (cursors[0].stats.leaks.turns, cursors[0].stats.leaks.prompts),
            (1, 1)
        );
        assert_eq!(
            cursors[1].stats.leaks.turns, 2,
            "the copy of a is not the second file's turn"
        );
        assert_eq!(
            cursors[1].stats.leaks.reads, 2,
            "each file counts its own tool calls"
        );
    }

    #[test]
    fn parses_a_reply_and_skips_synthetic_or_old_ones() {
        let line = br#"{"type":"assistant","timestamp":"2026-12-07T17:26:47.457Z","requestId":"req_1","message":{"id":"msg_1","model":"claude-opus-5-5","usage":{"input_tokens":3,"output_tokens":40,"cache_read_input_tokens":1000,"cache_creation_input_tokens":200}}}"#;
        let since = parse_iso_to_unix("2026-12-01T00:00:00Z").unwrap();
        let (hash, at, model, tokens) = parse(line, since).expect("reply");
        assert!(hash.is_some());
        assert_eq!(model, "claude-opus-5-5");
        assert_eq!(at, parse_iso_to_unix("2026-12-07T17:26:47Z").unwrap());
        assert_eq!(
            (
                tokens.input,
                tokens.output,
                tokens.cache_read,
                tokens.cache_write
            ),
            (3, 40, 1000, 200)
        );

        let synthetic = br#"{"timestamp":"2026-12-07T17:26:47Z","message":{"model":"<synthetic>","usage":{"input_tokens":1}}}"#;
        assert!(parse(synthetic, since).is_none());
        let old = br#"{"timestamp":"2026-11-01T00:00:00Z","message":{"model":"claude-opus-5-5","usage":{"input_tokens":1}}}"#;
        assert!(parse(old, since).is_none());
        let user_text = br#"{"timestamp":"2026-12-07T17:26:47Z","message":"usage is a word here"}"#;
        assert!(parse(user_text, since).is_none());
    }
}
