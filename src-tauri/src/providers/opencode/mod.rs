//! OpenCode Go plan meters.
//!
//! Reads the `opencode-go` key OpenCode itself saved in `auth.json` (or
//! `OPENCODE_API_KEY`) and asks the endpoint OpenCode's own dashboard uses.
//! Tokai only reads the key; it never writes OpenCode's files.

use std::path::PathBuf;

use serde_json::Value;

use crate::providers::checks::{self, check};
use crate::providers::meter::{self, Meters};
use crate::providers::timefmt::{format_system_now, parse_iso_to_unix};
use crate::providers::{CheckState, ProviderBundle, ProviderError, UsageLimit};

const USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";
const REJECTED: &str = "OpenCode Go rejected the saved key. Run opencode auth login again.";
const NOT_SIGNED_IN: &str = "OpenCode has no OpenCode Go sign-in. In OpenCode run /connect (or opencode auth login in a terminal) and choose OpenCode Go.";
const SAVED: &str = "OpenCode sign-in";
const ENV_KEY: &str = "OPENCODE_API_KEY";

/// (field in the reply, row label, window length in seconds)
const WINDOWS: [(&str, &str, i64); 3] = [
    ("rolling", "5-hour limit", 5 * 3600),
    ("weekly", "Weekly limit", 7 * 86_400),
    ("monthly", "Monthly limit", 30 * 86_400),
];

/// Where OpenCode's key was looked for. The desktop app runs the same server
/// on the same data folder, so its own settings folder only says it is here.
fn record_checks(saved: Option<&Option<String>>, env: bool) {
    let state = match saved {
        Some(Some(_)) => CheckState::Ready,
        Some(None) => CheckState::SignedOut,
        None => CheckState::NotFound,
    };
    let mut found = vec![check(SAVED, state)];
    if env {
        found.push(check(ENV_KEY, CheckState::Ready));
    }
    let desktop = crate::providers::paths::config()
        .is_some_and(|dir| dir.join("ai.opencode.desktop").is_dir());
    if desktop {
        found.push(check("OpenCode desktop app", CheckState::Present));
    }
    checks::record("opencode", found);
}

/// OpenCode's data folder: `OPENCODE_DATA_DIR`, else `$XDG_DATA_HOME/opencode`,
/// else `~/.local/share/opencode` (OpenCode uses this path on every OS).
pub(crate) fn data_dir() -> Result<PathBuf, ProviderError> {
    let env_dir = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(dir) = env_dir("OPENCODE_DATA_DIR") {
        return Ok(PathBuf::from(dir));
    }
    if let Some(dir) = env_dir("XDG_DATA_HOME") {
        return Ok(PathBuf::from(dir).join("opencode"));
    }
    Ok(crate::providers::paths::home()?
        .join(".local")
        .join("share")
        .join("opencode"))
}

pub(crate) fn db_path() -> Result<PathBuf, ProviderError> {
    Ok(data_dir()?.join("opencode.db"))
}

pub(super) fn collect_opencode() -> Result<ProviderBundle, ProviderError> {
    let dir = data_dir()?;
    // OpenCode's own login goes first; the env key is a fallback account.
    let saved = std::fs::read_to_string(dir.join("auth.json"))
        .ok()
        .map(|raw| go_key(&raw));
    let env = std::env::var(ENV_KEY).ok().filter(|k| !k.is_empty());
    record_checks(saved.as_ref(), env.is_some());
    let mut keys: Vec<(&str, String)> = Vec::new();
    keys.extend(saved.flatten().map(|key| (SAVED, key)));
    keys.extend(env.map(|key| (ENV_KEY, key)));
    keys.dedup_by(|a, b| a.1 == b.1);
    if keys.is_empty() {
        return Err(ProviderError::Missing(if dir.exists() {
            NOT_SIGNED_IN.into()
        } else {
            "Install OpenCode, then run opencode auth login and choose OpenCode Go.".into()
        }));
    }

    let mut last = ProviderError::Auth(REJECTED.into());
    for (place, key) in &keys {
        match fetch(key) {
            Ok(body) => {
                checks::mark("opencode", place, CheckState::Used);
                let limits = limits_from(&body);
                if limits.is_empty() {
                    return Err(ProviderError::Parse(
                        "OpenCode Go reported no usage meters".into(),
                    ));
                }
                return Ok(meter::bundle(
                    Meters {
                        id: "opencode",
                        name: "OpenCode",
                        symbol: "Oc",
                        plan: "Go",
                        note: "OpenCode Go usage".into(),
                        updated_at: Some(format_system_now()),
                    },
                    limits,
                ));
            }
            Err(err) => {
                checks::mark("opencode", place, CheckState::Expired);
                last = err;
            }
        }
    }
    Err(last)
}

/// The `opencode-go` key from `auth.json`.
fn go_key(raw: &str) -> Option<String> {
    let root: Value = serde_json::from_str(raw).ok()?;
    root.pointer("/opencode-go/key")?
        .as_str()
        .filter(|k| !k.is_empty())
        .map(String::from)
}

fn fetch(key: &str) -> Result<Value, ProviderError> {
    ureq::get(USAGE_URL)
        .set("Authorization", &format!("Bearer {key}"))
        .set("User-Agent", "tokai")
        .timeout(std::time::Duration::from_secs(10))
        .call()
        .map_err(|err| match err {
            ureq::Error::Status(401 | 403, _) => ProviderError::Auth(REJECTED.into()),
            other => {
                super::net::request_error("OpenCode Go", &other, "OpenCode Go usage request failed")
            }
        })?
        .into_json()
        .map_err(|err| super::net::body_error("OpenCode Go", &err, "OpenCode Go usage json"))
}

/// `{"usage": {"weekly": {"percent": 5, "resetsAt": "…Z"}, …}}` to meter rows.
fn limits_from(body: &Value) -> Vec<UsageLimit> {
    WINDOWS
        .iter()
        .filter_map(|(field, label, window)| {
            let w = body.pointer(&format!("/usage/{field}"))?;
            let percent = w.get("percent")?.as_f64().filter(|p| *p >= 0.0)?;
            let resets_at = w
                .get("resetsAt")
                .and_then(Value::as_str)
                .and_then(parse_iso_to_unix);
            Some(meter::limit(label, percent, resets_at, Some(*window)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_the_three_meters_with_their_resets() {
        let body = json!({"usage": {
            "rolling": {"status": "ok", "percent": 2, "resetsAt": "2026-12-08T04:49:59.000Z"},
            "weekly": {"status": "ok", "percent": 5.4, "resetsAt": "2026-12-14T00:00:00.000Z"},
            "monthly": {"status": "ok", "percent": 120, "resetsAt": "2027-01-02T04:40:13.000Z"}}});
        let limits = limits_from(&body);
        let rows: Vec<_> = limits
            .iter()
            .map(|l| (l.label.as_str(), l.used_percent))
            .collect();
        assert_eq!(
            rows,
            [
                ("5-hour limit", 2),
                ("Weekly limit", 5),
                ("Monthly limit", 100)
            ]
        );
        assert_eq!(
            limits[1].resets_at,
            parse_iso_to_unix("2026-12-14T00:00:00Z")
        );
        assert_eq!(limits[1].window_secs, Some(7 * 86_400));
    }

    #[test]
    fn a_reply_without_meters_maps_to_nothing() {
        assert!(limits_from(&json!({"usage": {}})).is_empty());
        assert!(limits_from(&json!({"usage": {"weekly": {"percent": "n/a"}}})).is_empty());
    }

    #[test]
    fn reads_only_the_go_key() {
        let raw = r#"{"google":{"type":"api","key":"g"},"opencode-go":{"type":"api","key":"k1"}}"#;
        assert_eq!(go_key(raw).as_deref(), Some("k1"));
        assert_eq!(go_key(r#"{"google":{"key":"g"}}"#), None);
        assert_eq!(go_key("not json"), None);
    }

    #[test]
    fn reads_live_opencode_go_when_signed_in() {
        if !crate::providers::live_tests_enabled() {
            return;
        }
        match collect_opencode() {
            Ok(bundle) => log!(
                "opencode ok plan={} limits={:?}",
                bundle.provider.plan,
                bundle
                    .provider
                    .limits
                    .iter()
                    .map(|l| format!("{} {}% {}", l.label, l.used_percent, l.resets_in))
                    .collect::<Vec<_>>()
            ),
            Err(err) => log!("opencode usage skipped: {err}"),
        }
    }
}
