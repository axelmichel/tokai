//! pi (pi-coding-agent, also run as leanpi) session logs:
//! `~/.pi/agent/sessions/<folder>/<time>_<id>.jsonl` (`PI_CODING_AGENT_DIR`
//! moves the agent folder). Each assistant `message` line carries its
//! provider, model and usage once. Replies through OpenCode Go or Zen
//! (provider `opencode…`) count for the OpenCode source: they draw on the same
//! plan meters as OpenCode itself. Other providers are left out (no meter to
//! match). A forked or subagent session copies earlier replies into its own
//! file, so each reply counts once, by its response id.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::tail::recent_jsonl;
use super::{add_to, read_new_lines, FileCursor, HourBucket, Scan, Tokens, Totals};

const INDEX: &str = "history-pi";
/// 2: a short read no longer cuts the index (#154), so what one cut is read again once.
const VERSION: u32 = 2;

#[derive(Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    files: HashMap<String, FileCursor>,
    /// Reply key hash -> when it was counted, so a copied reply counts once.
    seen: HashMap<u64, i64>,
    totals: Totals,
}

#[derive(Deserialize)]
struct Line {
    message: Option<Message>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    role: Option<String>,
    provider: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
    /// Unix milliseconds.
    timestamp: Option<f64>,
    response_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Usage {
    input: Option<u64>,
    output: Option<u64>,
    cache_read: Option<u64>,
    cache_write: Option<u64>,
}

fn sessions_dir() -> Option<PathBuf> {
    let agent = match std::env::var_os("PI_CODING_AGENT_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => crate::providers::paths::home()
            .ok()?
            .join(".pi")
            .join("agent"),
    };
    Some(agent.join("sessions")).filter(|dir| dir.is_dir())
}

/// OpenCode buckets from pi sessions since `since`, and the number of session files.
/// None when pi is not on this machine.
pub(super) fn read_opencode(since: i64, mode: Scan) -> Option<(Vec<HourBucket>, usize)> {
    let dir = sessions_dir()?;
    let mut index: Index = mode.load(INDEX, VERSION);
    index.version = VERSION;
    let files = scan(&dir, &mut index, since);
    mode.save(INDEX, &index);
    Some((index.totals.buckets, files))
}

fn scan(dir: &Path, index: &mut Index, since: i64) -> usize {
    let mut totals = std::mem::take(&mut index.totals).into_map();
    let files = recent_jsonl(dir, since);
    for path in &files {
        let key = path.to_string_lossy().to_string();
        let mut cursor = index.files.remove(&key).unwrap_or_default();
        let _ = read_new_lines(path, &mut cursor, &[b"\"opencode"], |raw| {
            let Some((hash, at, model, tokens)) = parse(raw) else {
                return;
            };
            if at < since || index.seen.contains_key(&hash) {
                return;
            }
            index.seen.insert(hash, at);
            add_to(&mut totals, "opencode", &model, at, &tokens);
        });
        index.files.insert(key, cursor);
    }
    // Forget files and replies that have aged out of the window.
    let live: std::collections::HashSet<String> = files
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    index.files.retain(|k, _| live.contains(k));
    index.seen.retain(|_, at| *at >= since);
    index.totals = Totals::from_map(totals, since);
    files.len()
}

/// (dedup hash, unix seconds, "provider/model", tokens) for one OpenCode reply with usage.
fn parse(raw: &[u8]) -> Option<(u64, i64, String, Tokens)> {
    let message = serde_json::from_slice::<Line>(raw).ok()?.message?;
    if message.role.as_deref() != Some("assistant") {
        return None;
    }
    let provider = message.provider.filter(|p| p.starts_with("opencode"))?;
    let model = message.model.filter(|m| !m.is_empty())?;
    let usage = message.usage?;
    let tokens = Tokens {
        input: usage.input.unwrap_or(0),
        output: usage.output.unwrap_or(0),
        cache_read: usage.cache_read.unwrap_or(0),
        cache_write: usage.cache_write.unwrap_or(0),
        requests: 1,
        cents: 0.0,
    };
    if tokens.input + tokens.output + tokens.cache_read + tokens.cache_write == 0 {
        return None;
    }
    let at_ms = message.timestamp? as i64;
    let key = match message.response_id.filter(|id| !id.is_empty()) {
        Some(id) => id,
        None => format!("{at_ms}|{provider}|{model}"),
    };
    let digest = Sha256::digest(key.as_bytes());
    let hash = u64::from_le_bytes(digest[..8].try_into().ok()?);
    Some((hash, at_ms / 1000, format!("{provider}/{model}"), tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = r#"{"type":"message","id":"5cc8e34d","message":{"role":"assistant","provider":"opencode-go","model":"deepseek-v4.1-flash","usage":{"input":9820,"output":62,"cacheRead":100,"cacheWrite":0,"reasoning":0,"totalTokens":9982},"timestamp":1797353051062,"responseId":"gw-1"}}"#;

    #[test]
    fn opencode_replies_count_once_across_copied_files() {
        let dir = std::env::temp_dir().join(format!("tokai-pi-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("--proj--")).unwrap();
        let other = REPLY
            .replace("opencode-go", "anthropic")
            .replace("gw-1", "gw-2");
        let user = r#"{"type":"message","message":{"role":"user","content":"opencode please"}}"#;
        // A fork copies the first reply, then adds one of its own.
        let fork = format!("{REPLY}\n{}\n", REPLY.replace("gw-1", "gw-3"));
        std::fs::write(
            dir.join("--proj--/a.jsonl"),
            format!("{user}\n{REPLY}\n{other}\n"),
        )
        .unwrap();
        std::fs::write(dir.join("--proj--/b.jsonl"), fork).unwrap();

        let mut index = Index::default();
        assert_eq!(scan(&dir, &mut index, 0), 2);
        let buckets = &index.totals.buckets;
        assert_eq!(buckets.len(), 1);
        let b = &buckets[0];
        assert_eq!(
            (b.source.as_str(), b.model.as_str()),
            ("opencode", "opencode-go/deepseek-v4.1-flash")
        );
        assert_eq!(
            (b.requests, b.input, b.output, b.cache_read),
            (2, 19_640, 124, 200)
        );

        // A second read adds nothing: the offsets moved past every line.
        scan(&dir, &mut index, 0);
        assert_eq!(index.totals.buckets[0].requests, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
