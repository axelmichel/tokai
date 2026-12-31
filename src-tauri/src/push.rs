//! Phone delivery for alerts: ntfy and Telegram, ported from Token Furnace
//! (`services/notifications.ts`). `alerts::process` decides what to announce;
//! this module only sends it over the channels the user switched on.
//!
//! A send that fails is queued in `~/.cache/tokai/push-pending.json` and tried
//! again on the next refreshes, [`MAX_TRIES`] times in all. Errors never carry
//! the destination URL, the topic or the token. Sending runs on its own thread
//! so a slow server never holds up the snapshot.

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::alerts::{Alert, AlertSettings};
use crate::text::t;

const TIMEOUT: Duration = Duration::from_secs(10);
/// A message is sent at most this many times per channel, then dropped.
pub(crate) const MAX_TRIES: u32 = 3;
/// The queue never grows past this; the oldest messages go first.
const QUEUE_MAX: usize = 50;
const TELEGRAM_API: &str = "https://api.telegram.org";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Channel {
    Ntfy,
    Telegram,
}

impl Channel {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "ntfy" => Some(Self::Ntfy),
            "telegram" => Some(Self::Telegram),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Ntfy => "ntfy",
            Self::Telegram => "telegram",
        }
    }
}

/// The channels that are switched on. Whether each one is set up right is
/// [`problem`]'s question.
pub(crate) fn enabled(settings: &AlertSettings) -> Vec<Channel> {
    let mut on = Vec::new();
    if settings.ntfy_enabled {
        on.push(Channel::Ntfy);
    }
    if settings.telegram_enabled {
        on.push(Channel::Telegram);
    }
    on
}

/// What is wrong with a channel's settings, in words the user can act on.
pub(crate) fn problem(settings: &AlertSettings, channel: Channel) -> Option<String> {
    match channel {
        Channel::Ntfy => {
            let topic = settings.ntfy_topic.trim();
            let ok = (1..=64).contains(&topic.len())
                && topic
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
            if !ok {
                return Some("The ntfy topic needs 1-64 letters, digits, - or _.".into());
            }
            url_problem(settings.ntfy_server.trim()).map(|p| format!("ntfy server: {p}"))
        }
        Channel::Telegram => {
            // A bot token is digits, a colon, then the secret. Checked, never echoed.
            let token = settings.telegram_bot_token.trim();
            let token_ok = token.split_once(':').is_some_and(|(id, secret)| {
                (5..=12).contains(&id.len())
                    && id.bytes().all(|b| b.is_ascii_digit())
                    && (30..=60).contains(&secret.len())
                    && secret
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            });
            if !token_ok {
                return Some("The Telegram bot token looks wrong.".into());
            }
            let chat = settings.telegram_chat_id.trim();
            let digits = chat.strip_prefix('-').unwrap_or(chat);
            if !((5..=20).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())) {
                return Some("The Telegram chat id looks wrong.".into());
            }
            None
        }
    }
}

/// https anywhere, http only on loopback (a self-hosted server), and never a
/// URL that carries its own username or password.
fn url_problem(url: &str) -> Option<&'static str> {
    let rest = if let Some(rest) = url.strip_prefix("https://") {
        rest
    } else if let Some(rest) = url.strip_prefix("http://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host = host.rsplit_once(':').map_or(host, |(h, port)| {
            if port.bytes().all(|b| b.is_ascii_digit()) {
                h
            } else {
                host
            }
        });
        if !matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
            return Some("needs https, or http on this computer for a self-hosted server.");
        }
        rest
    } else {
        return Some("needs to be a full URL, such as https://ntfy.sh.");
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return Some("needs to be a full URL, such as https://ntfy.sh.");
    }
    if authority.contains('@') {
        return Some("must not carry a username or password.");
    }
    None
}

/// One HTTP request, built apart from sending so it can be checked.
#[derive(Debug, PartialEq)]
pub(crate) struct Request {
    pub url: String,
    pub bearer: Option<String>,
    pub body: Value,
}

/// ntfy takes JSON at the server root, which keeps UTF-8 titles intact
/// (a `Title` header cannot); Telegram gets title and body as one text.
pub(crate) fn request(
    settings: &AlertSettings,
    channel: Channel,
    title: &str,
    body: &str,
) -> Request {
    match channel {
        Channel::Ntfy => Request {
            url: format!("{}/", settings.ntfy_server.trim().trim_end_matches('/')),
            bearer: Some(settings.ntfy_token.trim().to_string()).filter(|t| !t.is_empty()),
            body: json!({
                "topic": settings.ntfy_topic.trim(),
                "title": title,
                "message": body,
            }),
        },
        Channel::Telegram => Request {
            url: format!(
                "{TELEGRAM_API}/bot{}/sendMessage",
                settings.telegram_bot_token.trim()
            ),
            bearer: None,
            body: json!({
                "chat_id": settings.telegram_chat_id.trim(),
                "text": format!("{title}\n{body}"),
            }),
        },
    }
}

/// Sends one request. The error names the channel and the status only.
fn post(channel: Channel, req: &Request) -> Result<(), String> {
    let name = channel.name();
    let mut call = ureq::post(&req.url)
        .set("User-Agent", "tokai")
        .timeout(TIMEOUT);
    if let Some(token) = &req.bearer {
        call = call.set("Authorization", &format!("Bearer {token}"));
    }
    let response = call.send_json(req.body.clone()).map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("{name} answered HTTP {code}."),
        ureq::Error::Transport(_) => format!("{name} could not be reached."),
    })?;
    if channel == Channel::Telegram {
        // Telegram can answer 200 with ok:false; the body decides.
        let body: Value = response.into_json().unwrap_or(Value::Null);
        if body.get("ok") != Some(&Value::Bool(true)) {
            return Err("telegram did not accept the message.".into());
        }
    }
    Ok(())
}

/// Sends one message now over one channel, for the Settings test button.
pub(crate) fn send_test(settings: &AlertSettings, channel: Channel) -> Result<(), String> {
    if let Some(p) = problem(settings, channel) {
        return Err(p);
    }
    let req = request(
        settings,
        channel,
        &t("alert.test", &[]),
        &t("alert.testPhone", &[]),
    );
    post(channel, &req)
}

/// A message still to deliver on one channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pending {
    pub channel: Channel,
    pub title: String,
    pub body: String,
    pub tries: u32,
}

/// Queues `alerts` on every channel that is on, then tries the whole queue
/// through `send`. A message that fails stays queued until [`MAX_TRIES`].
/// Messages for a channel that was switched off are dropped. Returns what is
/// left to try on the next refresh.
pub(crate) fn drain(
    mut queue: Vec<Pending>,
    alerts: &[Alert],
    settings: &AlertSettings,
    mut send: impl FnMut(&Pending) -> Result<(), String>,
) -> Vec<Pending> {
    let on = if settings.enabled {
        enabled(settings)
    } else {
        Vec::new()
    };
    for channel in &on {
        queue.extend(alerts.iter().map(|a| Pending {
            channel: *channel,
            title: a.title.clone(),
            body: a.body.clone(),
            tries: 0,
        }));
    }
    let skip = queue.len().saturating_sub(QUEUE_MAX);
    let mut left = Vec::new();
    for mut item in queue.into_iter().skip(skip) {
        if !on.contains(&item.channel) {
            continue;
        }
        if let Err(err) = send(&item) {
            log!("[tokai] {err}");
            item.tries += 1;
            if item.tries < MAX_TRIES {
                left.push(item);
            }
        }
    }
    left
}

fn queue_path() -> Option<std::path::PathBuf> {
    crate::providers::paths::tokai_cache().map(|d| d.join("push-pending.json"))
}

static BUSY: Mutex<()> = Mutex::new(());

/// Called with every refresh's alerts. Does nothing (and starts no thread)
/// unless a channel is on or a retry is waiting.
pub(crate) fn send(settings: &AlertSettings, alerts: Vec<Alert>) {
    start(settings, alerts, true);
}

/// Sends only `alerts`, from a side check (burn spike, reset feed). Retrying
/// the queue is left to [`send`], once per refresh: a side check that also
/// retried would spend all [`MAX_TRIES`] in one refresh.
pub(crate) fn send_new(settings: &AlertSettings, alerts: Vec<Alert>) {
    start(settings, alerts, false);
}

/// Whether a sender thread has work: new alerts on a switched-on channel, or
/// (for the once-per-refresh caller) a queue left from earlier refreshes.
fn has_work(settings: &AlertSettings, new_alerts: bool, queued: bool, retry: bool) -> bool {
    (retry && queued) || (new_alerts && settings.enabled && !enabled(settings).is_empty())
}

fn start(settings: &AlertSettings, alerts: Vec<Alert>, retry: bool) {
    let queued = queue_path().is_some_and(|p| p.exists());
    if !has_work(settings, !alerts.is_empty(), queued, retry) {
        return;
    }
    let settings = settings.clone();
    std::thread::spawn(move || {
        // One sender at a time: the next refresh retries what is left.
        let _guard = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        let path = queue_path();
        let queue: Vec<Pending> = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let left = drain(queue, &alerts, &settings, |item| {
            if let Some(p) = problem(&settings, item.channel) {
                return Err(p);
            }
            post(
                item.channel,
                &request(&settings, item.channel, &item.title, &item.body),
            )
        });
        let Some(path) = path else { return };
        let saved = if left.is_empty() {
            std::fs::remove_file(&path).or_else(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    Ok(())
                } else {
                    Err(e)
                }
            })
        } else {
            serde_json::to_vec(&left)
                .map_err(std::io::Error::other)
                .and_then(|bytes| std::fs::write(&path, bytes))
        };
        if let Err(err) = saved {
            log!("[tokai] push queue not saved: {err}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::AlertKind;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A made-up bot token in the right shape, built at run time so the source
    /// holds no token-shaped literal for secret scanners to report.
    fn token() -> String {
        format!("{}:{}", 123_456_789, "x".repeat(35))
    }

    #[test]
    fn only_the_refresh_retries_the_queue() {
        let on = both();
        // The once-per-refresh caller retries a waiting queue, even with no new alert.
        assert!(has_work(&on, false, true, true));
        // A side check with nothing new leaves the queue alone, so one refresh
        // cannot spend every try.
        assert!(!has_work(&on, false, true, false));
        // New alerts go out from either caller, on a switched-on channel only.
        assert!(has_work(&on, true, false, false));
        let off = AlertSettings {
            enabled: false,
            ..both()
        };
        assert!(!has_work(&off, true, false, false));
        assert!(!has_work(
            &AlertSettings {
                enabled: true,
                ..AlertSettings::default()
            },
            true,
            false,
            true
        ));
    }

    fn both() -> AlertSettings {
        AlertSettings {
            enabled: true,
            ntfy_enabled: true,
            ntfy_topic: "tokai-alerts".into(),
            telegram_enabled: true,
            telegram_bot_token: token(),
            telegram_chat_id: "-1001234567".into(),
            ..AlertSettings::default()
        }
    }

    fn alert(title: &str) -> Alert {
        Alert {
            kind: AlertKind::Limit,
            title: title.into(),
            body: "Resets in 3d 4h.".into(),
        }
    }

    #[test]
    fn settings_problems_are_named_without_echoing_secrets() {
        assert_eq!(problem(&both(), Channel::Ntfy), None);
        assert_eq!(problem(&both(), Channel::Telegram), None);
        let with = |f: &dyn Fn(&mut AlertSettings)| {
            let mut s = both();
            f(&mut s);
            s
        };
        for topic in ["", "has space", "slash/no", &"x".repeat(65)] {
            let s = with(&|s| s.ntfy_topic = topic.into());
            assert!(
                problem(&s, Channel::Ntfy).unwrap().contains("topic"),
                "{topic}"
            );
        }
        for (server, ok) in [
            ("https://ntfy.example.com/", true),
            ("http://localhost:8080", true),
            ("http://127.0.0.1", true),
            ("http://ntfy.example.com", false),
            ("https://user:pw@ntfy.sh", false),
            ("ntfy.sh", false),
            ("https://", false),
        ] {
            let s = with(&|s| s.ntfy_server = server.into());
            assert_eq!(problem(&s, Channel::Ntfy).is_none(), ok, "{server}");
        }
        for token in [
            "",
            "abc:def",
            "123456789:short",
            &format!("12:{}", "x".repeat(35)),
        ] {
            let s = with(&|s| s.telegram_bot_token = token.into());
            let p = problem(&s, Channel::Telegram).unwrap();
            assert!(
                p.contains("token") && !p.contains(token) || token.is_empty(),
                "{p}"
            );
        }
        for chat in ["", "abc", "12", "-1001234567x"] {
            let s = with(&|s| s.telegram_chat_id = chat.into());
            assert!(
                problem(&s, Channel::Telegram).unwrap().contains("chat id"),
                "{chat}"
            );
        }
    }

    #[test]
    fn requests_carry_utf8_title_and_body() {
        let mut s = both();
        s.ntfy_server = "https://ntfy.example.com//".into();
        s.ntfy_token = " tk_secret ".into();
        let r = request(&s, Channel::Ntfy, "Claude reset — 85%", "Next × 2");
        assert_eq!(r.url, "https://ntfy.example.com/");
        assert_eq!(r.bearer.as_deref(), Some("tk_secret"));
        assert_eq!(
            r.body,
            json!({"topic": "tokai-alerts", "title": "Claude reset — 85%", "message": "Next × 2"})
        );
        let r = request(&both(), Channel::Telegram, "Title", "Body");
        assert_eq!(
            r.url,
            format!("https://api.telegram.org/bot{}/sendMessage", token())
        );
        assert_eq!(r.bearer, None);
        assert_eq!(
            r.body,
            json!({"chat_id": "-1001234567", "text": "Title\nBody"})
        );
        // The default server is ntfy.sh.
        let r = request(&AlertSettings::default(), Channel::Ntfy, "t", "b");
        assert_eq!(r.url, "https://ntfy.sh/");
    }

    #[test]
    fn a_failed_send_is_retried_then_dropped_and_one_channel_never_blocks_the_other() {
        let s = both();
        let mut sent = Vec::new();
        // ntfy fails, Telegram works.
        let left = drain(vec![], &[alert("A")], &s, |p| {
            sent.push((p.channel, p.title.clone()));
            if p.channel == Channel::Ntfy {
                Err("ntfy answered HTTP 502.".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(
            sent,
            vec![(Channel::Ntfy, "A".into()), (Channel::Telegram, "A".into())]
        );
        assert_eq!(left.len(), 1);
        assert_eq!((left[0].channel, left[0].tries), (Channel::Ntfy, 1));
        // The next refresh retries only the miss, and it goes through.
        let mut again = Vec::new();
        let left = drain(left, &[], &s, |p| {
            again.push(p.channel);
            Ok(())
        });
        assert_eq!(again, vec![Channel::Ntfy]);
        assert!(left.is_empty());
        // A channel that keeps failing gives up after MAX_TRIES.
        let mut tries = 0;
        let mut left = drain(
            vec![],
            &[alert("B")],
            &AlertSettings {
                telegram_enabled: false,
                ..both()
            },
            |_| {
                tries += 1;
                Err("down".into())
            },
        );
        for _ in 0..5 {
            left = drain(left, &[], &s, |_| {
                tries += 1;
                Err("down".into())
            });
        }
        assert_eq!(tries, 3, "three tries in all");
        assert!(left.is_empty());
    }

    #[test]
    fn switching_a_channel_or_alerts_off_drops_its_queue() {
        let queued = vec![
            Pending {
                channel: Channel::Ntfy,
                title: "A".into(),
                body: String::new(),
                tries: 1,
            },
            Pending {
                channel: Channel::Telegram,
                title: "A".into(),
                body: String::new(),
                tries: 1,
            },
        ];
        let mut sent = Vec::new();
        let off = AlertSettings {
            ntfy_enabled: false,
            ..both()
        };
        drain(queued.clone(), &[], &off, |p| {
            sent.push(p.channel);
            Ok(())
        });
        assert_eq!(sent, vec![Channel::Telegram]);
        let none = drain(
            queued,
            &[alert("x")],
            &AlertSettings {
                enabled: false,
                ..both()
            },
            |_| panic!("nothing is sent while alerts are off"),
        );
        assert!(none.is_empty());
        // Nothing on: nothing queued, nothing sent.
        let left = drain(vec![], &[alert("x")], &AlertSettings::default(), |_| {
            panic!("sent")
        });
        assert!(left.is_empty());
    }

    #[test]
    fn the_queue_is_bounded() {
        let s = AlertSettings {
            telegram_enabled: false,
            ..both()
        };
        let many: Vec<Alert> = (0..80).map(|i| alert(&i.to_string())).collect();
        let left = drain(vec![], &many, &s, |_| Err("down".into()));
        assert_eq!(left.len(), QUEUE_MAX);
        assert_eq!(left[0].title, "30", "the oldest are dropped first");
    }

    /// A one-shot HTTP server on loopback: answers `status` and `body`, and
    /// hands back the raw request it saw.
    fn serve(
        status: &'static str,
        body: &'static str,
    ) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            // Headers, then as much body as Content-Length says.
            loop {
                let n = stream.read(&mut buf).unwrap();
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw).to_string();
                if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                    let len = head
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if rest.len() >= len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let reply = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&raw).to_string()
        });
        (url, handle)
    }

    #[test]
    fn ntfy_posts_json_with_the_token_over_real_http() {
        let (url, server) = serve("200 OK", "{}");
        let s = AlertSettings {
            ntfy_server: url,
            ntfy_token: "tk_1".into(),
            ..both()
        };
        let r = request(
            &s,
            Channel::Ntfy,
            "Codex weekly limit at 85%",
            "Resets in 3d — soon",
        );
        post(Channel::Ntfy, &r).unwrap();
        let raw = server.join().unwrap();
        assert!(raw.starts_with("POST / HTTP/1.1"), "{raw}");
        assert!(raw.contains("Authorization: Bearer tk_1"), "{raw}");
        assert!(
            raw.contains(r#""title":"Codex weekly limit at 85%""#),
            "{raw}"
        );
        assert!(raw.contains("Resets in 3d — soon"), "{raw}");
    }

    #[test]
    fn telegram_refusals_and_http_errors_fail_without_leaking_the_token() {
        let (url, server) = serve("200 OK", r#"{"ok":false,"description":"chat not found"}"#);
        let r = Request {
            url: format!("{url}/bot{}/sendMessage", token()),
            bearer: None,
            body: json!({}),
        };
        let err = post(Channel::Telegram, &r).unwrap_err();
        assert_eq!(err, "telegram did not accept the message.");
        assert!(server
            .join()
            .unwrap()
            .contains(&format!("POST /bot{}/sendMessage", token())));

        let (url, server) = serve("401 Unauthorized", "{}");
        let r = Request {
            url: format!("{url}/bot{}/sendMessage", token()),
            bearer: None,
            body: json!({}),
        };
        let err = post(Channel::Telegram, &r).unwrap_err();
        assert_eq!(err, "telegram answered HTTP 401.");
        server.join().unwrap();

        let (url, server) = serve("200 OK", r#"{"ok":true}"#);
        let r = Request {
            url: format!("{url}/bot{}/sendMessage", token()),
            bearer: None,
            body: json!({}),
        };
        post(Channel::Telegram, &r).unwrap();
        server.join().unwrap();

        // Nothing listening: "could not be reached", no URL.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = closed.local_addr().unwrap();
        drop(closed);
        let r = Request {
            url: format!("http://{addr}/bot{}/sendMessage", token()),
            bearer: None,
            body: json!({}),
        };
        assert_eq!(
            post(Channel::Telegram, &r).unwrap_err(),
            "telegram could not be reached."
        );
    }

    #[test]
    fn the_test_button_checks_settings_before_any_request() {
        let s = AlertSettings {
            ntfy_topic: String::new(),
            ..both()
        };
        assert!(send_test(&s, Channel::Ntfy).unwrap_err().contains("topic"));
        assert_eq!(Channel::parse("ntfy"), Some(Channel::Ntfy));
        assert_eq!(Channel::parse("sms"), None);
    }
}
