//! Desktop alerts: a limit nears or reaches its cap, a window resets, a limit
//! reset (banked, spendable) appears or is about to expire.
//!
//! [`evaluate`] is pure: it compares a snapshot with the remembered state and
//! returns what to announce. [`process`] is the thin side that loads and saves
//! that state and hands alerts to the OS. It runs inside `get_usage_snapshot`,
//! so alerts fire on every refresh even while the panel is hidden in the tray.
//! Everything is generic over the snapshot's providers and limits.
//!
//! [`spikes`] is the one condition that needs more than the snapshot: the
//! active sessions and the measured token history. It runs on its own thread
//! (see [`process`]) only while its toggle is on, so a slow history read never
//! holds up the snapshot.
//! [`feed_alerts`] covers provider-wide reset announcements from the public
//! feed (`providers::reset_feed`). The feed is fetched on its own thread and
//! only while one of its two switches is on (see [`check_feed`]).
//!
//! State is always tracked, even while alerts are off, so switching them on
//! does not announce what was already true. The first complete snapshot after
//! launch only seeds state, with one exception: a limit reset close to its
//! expiry still gets its one reminder, because that reminder is the point.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::pace::{pace, sessions_of};
use crate::providers::history::sessions::ActiveSession;
use crate::providers::history::HourBucket;
use crate::providers::reset_feed::{self, Feed};
use crate::providers::{ProviderStatus, ProviderUsage, UsageLimit, UsageSnapshot};

/// A window counts as rolled over when its reset time moves forward by more
/// than this, or, for a window with no reset time, when usage falls by at
/// least [`ROLLED_DROP`] points.
const ROLLED_SHIFT_SECS: i64 = 600;
const ROLLED_DROP: u32 = 10;
/// Finished limit resets stay in the state this long, then are forgotten.
const GRANT_KEEP_SECS: i64 = 86_400;
/// A notification the OS refuses is tried again on this many refreshes in all.
const MAX_TRIES: u32 = 3;
/// A session burning above this multiple of the sustainable pace is a spike
/// (Token Furnace's rule).
const SPIKE_MULTIPLE: f64 = 2.0;
/// A feed announcement older than this is history, not news (a feed seen
/// after a long time offline must not replay its archive).
const ANNOUNCE_MAX_AGE_SECS: i64 = 3 * 86_400;
/// Longest a feed summary may run in a notification body.
const SUMMARY_CHARS: usize = 180;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one switch per alert kind; this struct is the saved alerts.json schema"
)]
pub(crate) struct AlertSettings {
    /// Master switch. Off by default.
    pub enabled: bool,
    /// A limit passes `threshold_percent`, and again at 100%.
    pub limit_alerts: bool,
    pub threshold_percent: u32,
    /// A limit that was high starts a new window.
    pub window_reset: bool,
    /// A new limit reset (Claude grant, Codex reset credit) becomes available.
    pub new_banked_reset: bool,
    /// A limit reset is about to expire unused.
    pub expiry_reminder: bool,
    pub expiry_lead_mins: u32,
    /// One session burns its tool's weekly limit at more than twice the pace
    /// that lasts to the reset. Off by default: it reads the token history.
    pub session_spike: bool,
    /// A vendor announces a reset (public feed). Off by default: it reads
    /// agentresets.com.
    pub feed_announcements: bool,
    /// An announced reset is less than `feed_lead_mins` away.
    pub feed_upcoming: bool,
    pub feed_lead_mins: u32,
    /// Also send every alert to an ntfy topic (`crate::push`).
    pub ntfy_enabled: bool,
    pub ntfy_server: String,
    pub ntfy_topic: String,
    /// Access token for a protected topic or a self-hosted server. Optional.
    pub ntfy_token: String,
    /// Also send every alert to a Telegram chat through the user's own bot.
    pub telegram_enabled: bool,
    pub telegram_bot_token: String,
    pub telegram_chat_id: String,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            limit_alerts: true,
            threshold_percent: 80,
            window_reset: true,
            new_banked_reset: true,
            expiry_reminder: true,
            expiry_lead_mins: 24 * 60,
            session_spike: false,
            feed_announcements: false,
            feed_upcoming: false,
            feed_lead_mins: 60,
            ntfy_enabled: false,
            ntfy_server: "https://ntfy.sh".into(),
            ntfy_topic: String::new(),
            ntfy_token: String::new(),
            telegram_enabled: false,
            telegram_bot_token: String::new(),
            telegram_chat_id: String::new(),
        }
    }
}

impl AlertSettings {
    /// Keeps hand-edited or stale values in range.
    pub(crate) fn sanitized(mut self) -> Self {
        self.threshold_percent = self.threshold_percent.clamp(1, 99);
        self.expiry_lead_mins = self.expiry_lead_mins.clamp(1, 30 * 24 * 60);
        self.feed_lead_mins = self.feed_lead_mins.clamp(5, 24 * 60);
        for text in [
            &mut self.ntfy_server,
            &mut self.ntfy_topic,
            &mut self.ntfy_token,
            &mut self.telegram_bot_token,
            &mut self.telegram_chat_id,
        ] {
            *text = text.trim().to_string();
        }
        if self.ntfy_server.is_empty() {
            self.ntfy_server = "https://ntfy.sh".into();
        }
        self
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct AlertState {
    limits: BTreeMap<String, LimitState>,
    grants: BTreeMap<String, GrantState>,
    /// Alerts the OS refused, sent again on the next refreshes.
    #[serde(default)]
    pending: Vec<PendingAlert>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingAlert {
    title: String,
    body: String,
    tries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LimitState {
    used: u32,
    resets_at: Option<i64>,
    /// Highest usage seen in the current window.
    peak: u32,
    /// Thresholds already announced in the current window.
    fired: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GrantState {
    expires_at: i64,
    reminded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AlertKind {
    Limit,
    WindowReset,
    NewBankedReset,
    BankedExpiry,
    SessionSpike,
    FeedAnnouncement,
    FeedUpcoming,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Alert {
    pub kind: AlertKind,
    pub title: String,
    pub body: String,
}

/// Window-reset and threshold alerts for one limit.
fn evaluate_limit(
    state: &mut AlertState,
    provider_name: &str,
    provider_id: &str,
    limit: &UsageLimit,
    threshold: u32,
    alerts: &mut Vec<Alert>,
) {
    let key = format!("{}|{}", provider_id, limit.label);
    let used = limit.used_percent;
    let name = limit_name(provider_name, &limit.label);
    let known = state.limits.contains_key(&key);
    let st = state.limits.entry(key).or_insert(LimitState {
        used,
        resets_at: limit.resets_at,
        peak: 0,
        fired: Vec::new(),
    });

    // A dated window rolls only when its reset moves forward: a lower
    // reading for the same reset is a stale source, not a new window.
    let rolled = known
        && match (st.resets_at, limit.resets_at) {
            (Some(old), Some(new)) => new > old + ROLLED_SHIFT_SECS,
            _ => used + ROLLED_DROP <= st.used,
        };
    if rolled {
        if st.peak >= threshold {
            alerts.push(Alert {
                kind: AlertKind::WindowReset,
                title: format!("{name} reset — {used}% used"),
                body: format!("Next reset in {}.", reset_text(&limit.resets_in)),
            });
        }
        st.peak = 0;
        st.fired.clear();
    }
    st.used = used;
    st.resets_at = limit.resets_at;
    st.peak = st.peak.max(used);

    let crossed: Vec<u32> = [threshold, 100]
        .into_iter()
        .filter(|t| used >= *t && !st.fired.contains(t))
        .collect();
    if let Some(&top) = crossed.last() {
        st.fired.extend(&crossed);
        alerts.push(Alert {
            kind: AlertKind::Limit,
            title: if top == 100 {
                format!("{name} reached ({used}%)")
            } else {
                format!("{name} at {used}%")
            },
            body: format!("Resets in {}.", reset_text(&limit.resets_in)),
        });
    }
}

/// New banked resets, and reminders before one expires unused.
fn evaluate_grants(
    state: &mut AlertState,
    provider: &ProviderUsage,
    settings: &AlertSettings,
    now: i64,
    alerts: &mut Vec<Alert>,
) {
    let lead_secs = i64::from(settings.expiry_lead_mins) * 60;
    for grant in &provider.resets {
        let key = format!(
            "{}|{}|{}|{}",
            provider.id,
            grant.title,
            grant.granted_at.unwrap_or(0),
            grant.expires_at
        );
        let known = state.grants.contains_key(&key);
        let st = state.grants.entry(key).or_insert(GrantState {
            expires_at: grant.expires_at,
            reminded: false,
        });
        let left = grant.expires_at - now;
        if !known && left > 0 {
            alerts.push(Alert {
                kind: AlertKind::NewBankedReset,
                title: format!("{} limit reset available", provider.name),
                body: format!("{} — expires in {}.", grant.title, span(left)),
            });
        }
        if !st.reminded
            && left > 0
            && left <= lead_secs
            && settings.enabled
            && settings.expiry_reminder
        {
            st.reminded = true;
            alerts.push(Alert {
                kind: AlertKind::BankedExpiry,
                title: format!("{} limit reset expires soon", provider.name),
                body: format!("{} — expires in {}.", grant.title, span(left)),
            });
        }
    }
}

/// What to announce for `snapshot`, updating `state`. `seed` records state and
/// announces nothing (see the module note).
pub(crate) fn evaluate(
    state: &mut AlertState,
    snapshot: &UsageSnapshot,
    settings: &AlertSettings,
    now: i64,
    seed: bool,
) -> Vec<Alert> {
    let mut alerts = Vec::new();
    let threshold = settings.threshold_percent.clamp(1, 99);

    for provider in snapshot
        .providers
        .iter()
        .filter(|p| p.status == ProviderStatus::Connected)
    {
        for limit in &provider.limits {
            evaluate_limit(
                state,
                &provider.name,
                &provider.id,
                limit,
                threshold,
                &mut alerts,
            );
        }
        evaluate_grants(state, provider, settings, now, &mut alerts);
    }
    state
        .grants
        .retain(|_, g| g.expires_at + GRANT_KEEP_SECS > now);

    alerts.retain(|a| {
        settings.enabled
            && match a.kind {
                AlertKind::Limit => settings.limit_alerts,
                AlertKind::WindowReset => settings.window_reset,
                AlertKind::NewBankedReset => settings.new_banked_reset,
                AlertKind::BankedExpiry => settings.expiry_reminder,
                AlertKind::SessionSpike => settings.session_spike,
                AlertKind::FeedAnnouncement => settings.feed_announcements,
                AlertKind::FeedUpcoming => settings.feed_upcoming,
            }
            && (!seed || a.kind == AlertKind::BankedExpiry)
    });
    alerts
}

/// Sessions announced as spiking and still spiking. A session that calms down
/// or ends leaves the set, so a later spike is announced again.
pub(crate) type SpikeState = BTreeSet<String>;

/// Burn-spike alerts. A session's last-hour tokens are turned into % of its
/// tool's weekly limit per hour with the week's own ratio (used % / tokens
/// measured since the window began), as the Live gauge does. Above
/// [`SPIKE_MULTIPLE`] times the pace that lasts exactly to the reset, it is a
/// spike, announced once until it calms down. `seed` records and stays quiet.
pub(crate) fn spikes(
    state: &mut SpikeState,
    snapshot: &UsageSnapshot,
    sessions: &[ActiveSession],
    buckets: &[HourBucket],
    now: i64,
    seed: bool,
) -> Vec<Alert> {
    let mut alerts = Vec::new();
    let mut live = SpikeState::new();
    for provider in snapshot
        .providers
        .iter()
        .filter(|p| p.status == ProviderStatus::Connected)
    {
        let Some(pace) = pace(provider, buckets, now) else {
            continue;
        };
        let (limit, ideal) = (pace.limit, pace.ideal);
        for session in sessions_of(provider, sessions) {
            let rate = pace.rate(session.hour_tokens);
            if rate <= SPIKE_MULTIPLE * ideal {
                continue;
            }
            let key = format!("{}|{}", session.source, session.id);
            if !state.contains(&key) && !seed {
                let title = if session.title.trim().is_empty() {
                    "Untitled session"
                } else {
                    session.title.as_str()
                };
                let place = if session.project.is_empty() {
                    String::new()
                } else {
                    format!(" in {}", session.project)
                };
                alerts.push(Alert {
                    kind: AlertKind::SessionSpike,
                    title: format!("{} burn spike: {title}", provider.name),
                    body: format!(
                        "This session{place} burns about {rate:.1}% of the {} per hour, {:.1}× the pace that lasts to the reset. Pause or finish it.",
                        limit_name(&provider.name, &limit.label),
                        rate / ideal,
                    ),
                });
            }
            live.insert(key);
        }
    }
    *state = live;
    alerts
}

/// What the feed alerts remember, in its own file so the feed thread never
/// races [`process`] over `alerts-state.json`.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct FeedState {
    /// The first feed only records what is already announced.
    seeded: bool,
    /// Event keys in the last feed, announced or recorded.
    seen: BTreeSet<String>,
    /// Upcoming resets already reminded, "product|unix time".
    reminded: BTreeSet<String>,
}

/// Feed alerts: a new announcement (once per event, only if recent) and an
/// announced reset coming within the lead time (once per reset, also on the
/// first feed, as the expiry reminder). A stale feed (the last fetch failed)
/// runs no condition: an old copy has no news and may miss a cancellation.
pub(crate) fn feed_alerts(
    state: &mut FeedState,
    feed: &Feed,
    fresh: bool,
    settings: &AlertSettings,
    now: i64,
) -> Vec<Alert> {
    if !fresh {
        return Vec::new();
    }
    let mut alerts = Vec::new();
    let lead = i64::from(settings.feed_lead_mins.clamp(5, 24 * 60)) * 60;
    let mut seen = BTreeSet::new();
    for product in &feed.products {
        for event in &product.events {
            let key = event.key(&product.id);
            let recent = event
                .at()
                .is_some_and(|at| at <= now + 3_600 && now - at <= ANNOUNCE_MAX_AGE_SECS);
            if state.seeded && recent && !state.seen.contains(&key) {
                let what = if event.banked {
                    "banked reset"
                } else {
                    "limit reset"
                };
                let mut body: String = event.summary.chars().take(SUMMARY_CHARS).collect();
                if event.summary.chars().count() > SUMMARY_CHARS {
                    body.push('…');
                }
                if body.is_empty() {
                    body = format!("Announced {}.", event.date);
                }
                alerts.push(Alert {
                    kind: AlertKind::FeedAnnouncement,
                    title: format!("{} {what} announced", product.name),
                    body,
                });
            }
            seen.insert(key);
        }
        if let Some(at) = product
            .scheduled_for
            .filter(|at| *at > now && at - now <= lead)
        {
            if state.reminded.insert(format!("{}|{at}", product.id)) {
                alerts.push(Alert {
                    kind: AlertKind::FeedUpcoming,
                    title: format!("{} reset in {}", product.name, span(at - now)),
                    body: "Announced by the vendor. Usage until then still counts.".into(),
                });
            }
        }
    }
    state.seen = seen;
    state.seeded = true;
    state.reminded.retain(|k| {
        k.rsplit('|')
            .next()
            .and_then(|t| t.parse::<i64>().ok())
            .is_some_and(|at| at > now)
    });
    alerts.retain(|a| {
        settings.enabled
            && match a.kind {
                AlertKind::FeedAnnouncement => settings.feed_announcements,
                _ => settings.feed_upcoming,
            }
    });
    alerts
}

/// "Codex weekly limit", "Claude current session limit".
fn limit_name(provider: &str, label: &str) -> String {
    let label = label.to_lowercase();
    let suffix = if label.ends_with("limit") {
        ""
    } else {
        " limit"
    };
    format!("{provider} {label}{suffix}")
}

fn reset_text(resets_in: &str) -> &str {
    match resets_in.trim() {
        "" | "n/a" => "an unknown time",
        text => text,
    }
}

fn span(secs: i64) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3_600, secs % 3_600 / 60);
    match (d, h) {
        (0, 0) => format!("{}m", m.max(1)),
        (0, _) => format!("{h}h {m}m"),
        _ => format!("{d}d {h}h"),
    }
}

// ---- thin side: files, OS notifications -----------------------------------

fn settings_path() -> Option<PathBuf> {
    crate::providers::paths::config().map(|d| d.join("tokai").join("alerts.json"))
}

fn state_path() -> Option<PathBuf> {
    crate::providers::paths::tokai_cache().map(|d| d.join("alerts-state.json"))
}

fn feed_state_path() -> Option<PathBuf> {
    crate::providers::paths::tokai_cache().map(|d| d.join("alerts-feed-state.json"))
}

fn read_json<T: serde::de::DeserializeOwned + Default>(path: Option<PathBuf>) -> T {
    path.and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(path: Option<PathBuf>, value: &T) -> Result<(), String> {
    let path = path.ok_or("no folder for Tokai's files")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

pub(crate) fn load_settings() -> AlertSettings {
    read_json::<AlertSettings>(settings_path()).sanitized()
}

pub(crate) fn save_settings(settings: AlertSettings) -> Result<AlertSettings, String> {
    let settings = settings.sanitized();
    let path = settings_path().ok_or("no folder for Tokai's files")?;
    write_private(&path, &settings)?;
    Ok(settings)
}

/// Writes through a temporary file in the same folder, then renames it. On
/// Unix the file is mode 0600 from the start: it can hold a bot token.
fn write_private<T: Serialize>(path: &std::path::Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    crate::providers::paths::write_private(path, &bytes)
}

pub(crate) fn notify(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}

static SEEDED: AtomicBool = AtomicBool::new(false);
static BUSY: Mutex<()> = Mutex::new(());
/// Spiking sessions already announced; `None` until the first check seeds it.
/// Kept in memory only: a restart seeds again rather than repeating alerts.
static SPIKES: Mutex<Option<SpikeState>> = Mutex::new(None);
static FEED_BUSY: Mutex<()> = Mutex::new(());

/// Called with every complete snapshot. Partial ones (providers still pending)
/// are ignored so a half-loaded refresh never looks like a reset.
pub(crate) fn process(app: &AppHandle, snapshot: &UsageSnapshot) {
    if !snapshot.pending.is_empty() {
        return;
    }
    let _guard = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut state: AlertState = read_json(state_path());
    let seed = !SEEDED.load(Ordering::SeqCst);
    let settings = load_settings();
    let alerts = evaluate(&mut state, snapshot, &settings, now, seed);
    if !settings.enabled {
        state.pending.clear();
    }
    // A launch with every tool failing seeds nothing; wait for one that reads.
    if snapshot
        .providers
        .iter()
        .any(|p| p.status == ProviderStatus::Connected)
    {
        SEEDED.store(true, Ordering::SeqCst);
    }
    crate::push::send(&settings, alerts.clone());
    deliver(&mut state, alerts, |title, body| notify(app, title, body));
    if let Err(err) = write_json(state_path(), &state) {
        log!("[tokai] alert state not saved: {err}");
    }
    check_spikes(app, snapshot, &settings);
    check_feed(app, &settings, now);
}

/// Sends earlier refused alerts and then `alerts` through `send`. `evaluate`
/// already marked them fired, so a refused one stays in `state.pending` and is
/// tried again on the next refresh, [`MAX_TRIES`] times in all.
fn deliver(
    state: &mut AlertState,
    alerts: Vec<Alert>,
    mut send: impl FnMut(&str, &str) -> Result<(), String>,
) {
    let queue = std::mem::take(&mut state.pending)
        .into_iter()
        .chain(alerts.into_iter().map(|a| PendingAlert {
            title: a.title,
            body: a.body,
            tries: 0,
        }));
    for mut alert in queue {
        if let Err(err) = send(&alert.title, &alert.body) {
            log!("[tokai] notification failed: {err}");
            alert.tries += 1;
            if alert.tries < MAX_TRIES {
                state.pending.push(alert);
            }
        }
    }
}

/// Reads the public reset feed on its own thread (an 8-second timeout must
/// not hold up the snapshot), only while one of its switches is on. A check
/// still running makes this refresh skip its own.
fn check_feed(app: &AppHandle, settings: &AlertSettings, now: i64) {
    if !(settings.enabled && (settings.feed_announcements || settings.feed_upcoming)) {
        return;
    }
    let (app, settings) = (app.clone(), settings.clone());
    std::thread::spawn(move || {
        let Ok(_guard) = FEED_BUSY.try_lock() else {
            return;
        };
        let Some((feed, fresh)) = reset_feed::current(now) else {
            return;
        };
        let mut state: FeedState = read_json(feed_state_path());
        let alerts = feed_alerts(&mut state, &feed, fresh, &settings, now);
        if let Err(err) = write_json(feed_state_path(), &state) {
            log!("[tokai] feed alert state not saved: {err}");
        }
        crate::push::send_new(&settings, alerts.clone());
        for alert in alerts {
            if let Err(err) = notify(&app, &alert.title, &alert.body) {
                log!("[tokai] notification failed: {err}");
            }
        }
    });
}

/// Runs [`spikes`] on its own thread: the history read can take seconds on a
/// first scan. A check still running makes this refresh skip its own.
fn check_spikes(app: &AppHandle, snapshot: &UsageSnapshot, settings: &AlertSettings) {
    if !(settings.enabled && settings.session_spike) {
        // Off: forget, so switching on later seeds again instead of guessing.
        *SPIKES.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return;
    }
    let (app, snapshot, settings) = (app.clone(), snapshot.clone(), settings.clone());
    std::thread::spawn(move || {
        let Ok(mut spikes_state) = SPIKES.try_lock() else {
            return;
        };
        let sessions = crate::providers::history::sessions::collect().sessions;
        // Eight days cover any weekly window.
        let history = crate::providers::history::collect(8);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let seed = spikes_state.is_none();
        let state = spikes_state.get_or_insert_with(SpikeState::new);
        let alerts = spikes(state, &snapshot, &sessions, &history.buckets, now, seed);
        crate::push::send_new(&settings, alerts.clone());
        for alert in alerts {
            if let Err(err) = notify(&app, &alert.title, &alert.body) {
                log!("[tokai] notification failed: {err}");
            }
        }
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::providers::{
        AccountInfo, AccountMode, AccountPocket, Confidence, IndividualTier, PanelKpis, PlanMode,
        ProviderUsage, ResetGrant, UsageLimit,
    };

    pub(crate) const NOW: i64 = 1_800_000_000;

    fn limit(label: &str, used: u32, resets_at: i64) -> UsageLimit {
        UsageLimit {
            label: label.into(),
            used_percent: used,
            resets_in: "3d 4h".into(),
            detail: None,
            resets_at: Some(resets_at),
            window_secs: None,
        }
    }

    fn grant(title: &str, expires_at: i64) -> ResetGrant {
        ResetGrant {
            title: title.into(),
            granted_at: Some(NOW - 1000),
            expires_at,
            count: 1,
        }
    }

    fn snap(limits: Vec<UsageLimit>, resets: Vec<ResetGrant>) -> UsageSnapshot {
        let provider = ProviderUsage {
            id: "codex".into(),
            name: "Codex".into(),
            symbol: "Cx".into(),
            plan: "Pro".into(),
            account_type: String::new(),
            has_api: false,
            source: "codex".into(),
            limits,
            confidence: Confidence::High,
            note: String::new(),
            hero_label: None,
            info: vec![],
            fetched_at: None,
            status: ProviderStatus::Connected,
            resets,
        };
        UsageSnapshot {
            pending: vec![],
            updated_at: String::new(),
            account: AccountInfo {
                mode: AccountMode::Unknown,
                tier: IndividualTier::Unknown,
                plan_label: String::new(),
                plan_mode: PlanMode::Unknown,
                plan_mode_note: String::new(),
                pockets: Vec::<AccountPocket>::new(),
            },
            claude_accounts: vec![],
            kpis: PanelKpis {
                primary_label: String::new(),
                primary_used_percent: 0,
                primary_resets_in: String::new(),
                session_used_percent: None,
                session_resets_in: None,
                weekly_used_percent: 0,
                weekly_resets_in: String::new(),
                extra_used_percent: None,
                extra_detail: None,
                api_used_percent: None,
                api_detail: None,
                resets_in: String::new(),
                reset_detail: String::new(),
                burn_rate_label: String::new(),
                burn_rate_detail: String::new(),
                daily_used_percent: 0,
            },
            models: vec![],
            providers: vec![provider],
            sources: vec![],
            trend: vec![],
            heatmap: vec![],
            confidence: Confidence::High,
            confidence_note: String::new(),
            trend_delta_label: String::new(),
        }
    }

    fn on() -> AlertSettings {
        AlertSettings {
            enabled: true,
            ..AlertSettings::default()
        }
    }

    fn weekly(used: u32) -> UsageSnapshot {
        snap(vec![limit("Weekly limit", used, NOW + 3 * 86_400)], vec![])
    }

    #[test]
    fn crossing_the_threshold_alerts_once_per_window() {
        let mut st = AlertState::default();
        assert!(evaluate(&mut st, &weekly(50), &on(), NOW, false).is_empty());
        let a = evaluate(&mut st, &weekly(82), &on(), NOW, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].title, "Codex weekly limit at 82%");
        assert_eq!(a[0].body, "Resets in 3d 4h.");
        assert!(evaluate(&mut st, &weekly(85), &on(), NOW, false).is_empty());
        let a = evaluate(&mut st, &weekly(100), &on(), NOW, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].title, "Codex weekly limit reached (100%)");
        assert!(evaluate(&mut st, &weekly(100), &on(), NOW, false).is_empty());
    }

    #[test]
    fn jumping_past_both_thresholds_sends_one_alert() {
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(10), &on(), NOW, false);
        let a = evaluate(&mut st, &weekly(100), &on(), NOW, false);
        assert_eq!(a.len(), 1);
        assert!(a[0].title.contains("reached"));
    }

    #[test]
    fn restart_does_not_repeat_an_alert() {
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(50), &on(), NOW, false);
        assert_eq!(evaluate(&mut st, &weekly(90), &on(), NOW, false).len(), 1);
        // The state is saved and reloaded; the next launch seeds on its first snapshot.
        let mut reloaded: AlertState =
            serde_json::from_str(&serde_json::to_string(&st).unwrap()).unwrap();
        assert!(evaluate(&mut reloaded, &weekly(90), &on(), NOW + 300, true).is_empty());
        assert!(evaluate(&mut reloaded, &weekly(91), &on(), NOW + 600, false).is_empty());
    }

    #[test]
    fn startup_seeds_without_a_burst_and_later_crossings_still_alert() {
        let mut st = AlertState::default();
        let busy = snap(
            vec![
                limit("Weekly limit", 95, NOW + 86_400),
                limit("5-hour limit", 85, NOW + 3_600),
            ],
            vec![grant("Full reset", NOW + 10 * 86_400)],
        );
        assert!(evaluate(&mut st, &busy, &on(), NOW, true).is_empty());
        assert!(evaluate(&mut st, &busy, &on(), NOW + 60, false).is_empty());
        let hit = snap(
            vec![
                limit("Weekly limit", 100, NOW + 86_400),
                limit("5-hour limit", 85, NOW + 3_600),
            ],
            vec![grant("Full reset", NOW + 10 * 86_400)],
        );
        assert_eq!(evaluate(&mut st, &hit, &on(), NOW + 120, false).len(), 1);
    }

    #[test]
    fn alerts_off_tracks_state_so_switching_on_stays_quiet() {
        let mut st = AlertState::default();
        let off = AlertSettings::default();
        assert!(evaluate(&mut st, &weekly(90), &off, NOW, false).is_empty());
        assert!(evaluate(&mut st, &weekly(90), &on(), NOW + 60, false).is_empty());
    }

    #[test]
    fn each_toggle_and_threshold_is_honored() {
        let mut st = AlertState::default();
        let settings = AlertSettings {
            limit_alerts: false,
            ..on()
        };
        assert!(evaluate(&mut st, &weekly(99), &settings, NOW, false).is_empty());
        let mut st = AlertState::default();
        let settings = AlertSettings {
            threshold_percent: 60,
            ..on()
        };
        assert!(evaluate(&mut st, &weekly(55), &settings, NOW, false).is_empty());
        assert_eq!(
            evaluate(&mut st, &weekly(61), &settings, NOW, false).len(),
            1
        );
    }

    #[test]
    fn a_high_window_that_resets_alerts_and_rearms() {
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(90), &on(), NOW, false);
        let later = NOW + 4 * 86_400;
        let fresh = snap(vec![limit("Weekly limit", 0, later + 7 * 86_400)], vec![]);
        let a = evaluate(&mut st, &fresh, &on(), later, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::WindowReset);
        assert_eq!(a[0].title, "Codex weekly limit reset — 0% used");
        // Same window again: nothing. Crossing in the new window alerts again.
        assert!(evaluate(&mut st, &fresh, &on(), later + 60, false).is_empty());
        let next = snap(vec![limit("Weekly limit", 81, later + 7 * 86_400)], vec![]);
        assert_eq!(evaluate(&mut st, &next, &on(), later + 120, false).len(), 1);
    }

    #[test]
    fn a_low_window_that_resets_stays_quiet_and_jitter_is_not_a_reset() {
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(30), &on(), NOW, false);
        let fresh = snap(vec![limit("Weekly limit", 0, NOW + 10 * 86_400)], vec![]);
        assert!(evaluate(&mut st, &fresh, &on(), NOW + 86_400, false).is_empty());

        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(90), &on(), NOW, false);
        let jitter = snap(
            vec![limit("Weekly limit", 90, NOW + 3 * 86_400 + 30)],
            vec![],
        );
        assert!(evaluate(&mut st, &jitter, &on(), NOW + 60, false).is_empty());
    }

    #[test]
    fn a_stale_lower_reading_in_the_same_window_is_not_a_reset() {
        // Live 85%, then an older log fallback reads 74% for the same window.
        let mut st = AlertState::default();
        assert!(evaluate(&mut st, &weekly(79), &on(), NOW, false).is_empty());
        assert_eq!(
            evaluate(&mut st, &weekly(85), &on(), NOW + 60, false).len(),
            1
        );
        assert!(evaluate(&mut st, &weekly(74), &on(), NOW + 120, false).is_empty());
        assert!(evaluate(&mut st, &weekly(85), &on(), NOW + 180, false).is_empty());
        // An undated window still treats a big drop as a reset.
        let undated = |used| {
            snap(
                vec![UsageLimit {
                    resets_at: None,
                    ..limit("Daily", used, 0)
                }],
                vec![],
            )
        };
        let mut st = AlertState::default();
        evaluate(&mut st, &undated(90), &on(), NOW, false);
        let a = evaluate(&mut st, &undated(5), &on(), NOW + 60, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::WindowReset);
    }

    #[test]
    fn a_failed_notification_is_retried_on_the_next_refresh() {
        let mut st = AlertState::default();
        let mut sent = Vec::new();
        evaluate(&mut st, &weekly(50), &on(), NOW, false);
        let a = evaluate(&mut st, &weekly(85), &on(), NOW + 60, false);
        deliver(&mut st, a, |_, _| Err("notification daemon down".into()));
        let a = evaluate(&mut st, &weekly(85), &on(), NOW + 120, false);
        deliver(&mut st, a, |t, _| {
            sent.push(t.to_string());
            Ok(())
        });
        assert_eq!(sent, vec!["Codex weekly limit at 85%"]);
        // Delivered: nothing more to send.
        let a = evaluate(&mut st, &weekly(85), &on(), NOW + 180, false);
        deliver(&mut st, a, |t, _| {
            sent.push(t.to_string());
            Ok(())
        });
        assert_eq!(sent.len(), 1);
        // A notifier that keeps failing gives up after a few refreshes.
        let mut st = AlertState::default();
        evaluate(&mut st, &weekly(50), &on(), NOW, false);
        let mut tries = 0;
        for i in 1..10 {
            let a = evaluate(&mut st, &weekly(85), &on(), NOW + i * 60, false);
            deliver(&mut st, a, |_, _| {
                tries += 1;
                Err("down".into())
            });
        }
        assert_eq!(tries, MAX_TRIES);
    }

    #[test]
    fn a_new_banked_reset_alerts_once() {
        let mut st = AlertState::default();
        let none = snap(vec![], vec![]);
        evaluate(&mut st, &none, &on(), NOW, false);
        let one = snap(vec![], vec![grant("Full reset", NOW + 9 * 86_400)]);
        let a = evaluate(&mut st, &one, &on(), NOW, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].title, "Codex limit reset available");
        assert_eq!(a[0].body, "Full reset — expires in 9d 0h.");
        assert!(evaluate(&mut st, &one, &on(), NOW + 60, false).is_empty());
    }

    #[test]
    fn a_banked_reset_reminds_once_inside_the_lead_time() {
        let mut st = AlertState::default();
        let expires = NOW + 3 * 86_400;
        let s = snap(vec![], vec![grant("Full reset", expires)]);
        evaluate(&mut st, &s, &on(), NOW, false);
        // 2 days left, lead 24h: quiet.
        assert!(evaluate(&mut st, &s, &on(), expires - 2 * 86_400, false).is_empty());
        let a = evaluate(&mut st, &s, &on(), expires - 3_600 * 5, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::BankedExpiry);
        assert_eq!(a[0].body, "Full reset — expires in 5h 0m.");
        assert!(evaluate(&mut st, &s, &on(), expires - 3_600, false).is_empty());
        // After expiry and a day, it is forgotten.
        evaluate(
            &mut st,
            &snap(vec![], vec![]),
            &on(),
            expires + 2 * 86_400,
            false,
        );
        assert!(st.grants.is_empty());
    }

    #[test]
    fn startup_still_sends_the_one_expiry_reminder() {
        let mut st = AlertState::default();
        let s = snap(vec![], vec![grant("Full reset", NOW + 3_600 * 6)]);
        let a = evaluate(&mut st, &s, &on(), NOW, true);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::BankedExpiry);
        assert!(evaluate(&mut st, &s, &on(), NOW + 60, false).is_empty());
    }

    #[test]
    fn reminders_wait_while_alerts_are_off() {
        let mut st = AlertState::default();
        let s = snap(vec![], vec![grant("Full reset", NOW + 3_600 * 6)]);
        assert!(evaluate(&mut st, &s, &AlertSettings::default(), NOW, false).is_empty());
        assert_eq!(evaluate(&mut st, &s, &on(), NOW + 60, false).len(), 1);
    }

    #[test]
    fn providers_that_are_not_connected_are_ignored() {
        let mut st = AlertState::default();
        let mut s = weekly(95);
        s.providers[0].status = ProviderStatus::Error;
        assert!(evaluate(&mut st, &s, &on(), NOW, false).is_empty());
        assert!(st.limits.is_empty());
    }

    #[test]
    fn settings_are_clamped() {
        let s = AlertSettings {
            threshold_percent: 500,
            expiry_lead_mins: 0,
            ..AlertSettings::default()
        }
        .sanitized();
        assert_eq!((s.threshold_percent, s.expiry_lead_mins), (99, 1));
    }

    // ---- burn spikes -------------------------------------------------------

    const HALF_WEEK: i64 = 302_400;

    /// Codex weekly at `used`%, half the week gone, 1M tokens measured this week.
    pub(crate) fn spike_snap(used: u32) -> UsageSnapshot {
        snap(
            vec![UsageLimit {
                window_secs: Some(2 * HALF_WEEK),
                ..limit("Weekly limit", used, NOW + HALF_WEEK)
            }],
            vec![],
        )
    }

    pub(crate) fn week_tokens(source: &str, tokens: u64) -> Vec<HourBucket> {
        vec![HourBucket {
            source: source.into(),
            model: "m".into(),
            hour: NOW - 10 * 3_600,
            output: tokens,
            cache_read: 9_999_999,
            ..HourBucket::default()
        }]
    }

    pub(crate) fn session(source: &str, id: &str, hour_tokens: u64) -> ActiveSession {
        ActiveSession {
            source: source.into(),
            account: String::new(),
            id: id.into(),
            title: format!("Session {id}"),
            project: "storefront".into(),
            model: "m".into(),
            started_at: NOW - 3_600,
            last_at: NOW,
            hour_tokens,
            context_tokens: 0,
            leaks: Default::default(),
            agents: Default::default(),
        }
    }

    #[test]
    fn a_session_above_twice_the_pace_alerts_once_until_it_calms_down() {
        // 50% used with 84 h left: the sustainable pace is ~0.6%/h. With 1M
        // tokens per 50%, 100k tokens in the last hour is 5%/h (8.4x), 10k is
        // 0.5%/h (under pace), so only the first session spikes.
        let mut st = SpikeState::new();
        let bk = week_tokens("codex", 1_000_000);
        let busy = vec![
            session("codex", "a", 100_000),
            session("codex", "b", 10_000),
        ];
        let a = spikes(&mut st, &spike_snap(50), &busy, &bk, NOW, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::SessionSpike);
        assert_eq!(a[0].title, "Codex burn spike: Session a");
        assert!(a[0].body.contains("in storefront"), "{}", a[0].body);
        assert!(
            a[0].body
                .contains("5.0% of the Codex weekly limit per hour"),
            "{}",
            a[0].body
        );
        assert!(a[0].body.contains("8.4×"), "{}", a[0].body);
        // Still spiking: no repeat.
        assert!(spikes(&mut st, &spike_snap(50), &busy, &bk, NOW + 60, false).is_empty());
        // Calms down, then spikes again: a new alert.
        let calm = vec![session("codex", "a", 10_000)];
        assert!(spikes(&mut st, &spike_snap(50), &calm, &bk, NOW + 120, false).is_empty());
        assert_eq!(
            spikes(&mut st, &spike_snap(50), &busy, &bk, NOW + 180, false).len(),
            1
        );
    }

    #[test]
    fn the_pace_boundary_is_exactly_twice() {
        // Ideal 50/84 %/h; 2x is reached at 1M * 2 * (50/84) / 50 = 23,809.5 tokens.
        let bk = week_tokens("codex", 1_000_000);
        let mut st = SpikeState::new();
        let under = vec![session("codex", "a", 23_809)];
        assert!(spikes(&mut st, &spike_snap(50), &under, &bk, NOW, false).is_empty());
        let over = vec![session("codex", "a", 23_810)];
        assert_eq!(
            spikes(&mut st, &spike_snap(50), &over, &bk, NOW, false).len(),
            1
        );
    }

    #[test]
    fn the_first_check_seeds_without_alerting() {
        let mut st = SpikeState::new();
        let bk = week_tokens("codex", 1_000_000);
        let busy = vec![session("codex", "a", 100_000)];
        assert!(spikes(&mut st, &spike_snap(50), &busy, &bk, NOW, true).is_empty());
        assert!(spikes(&mut st, &spike_snap(50), &busy, &bk, NOW + 60, false).is_empty());
        let more = vec![
            session("codex", "a", 100_000),
            session("codex", "c", 90_000),
        ];
        let a = spikes(&mut st, &spike_snap(50), &more, &bk, NOW + 120, false);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].title, "Codex burn spike: Session c");
    }

    #[test]
    fn spikes_need_a_live_weekly_limit_and_measured_tokens() {
        let busy = vec![session("codex", "a", 100_000)];
        let bk = week_tokens("codex", 1_000_000);
        let quiet =
            |snapshot: UsageSnapshot, buckets: &[HourBucket], sessions: &[ActiveSession]| {
                spikes(
                    &mut SpikeState::new(),
                    &snapshot,
                    sessions,
                    buckets,
                    NOW,
                    false,
                )
                .is_empty()
            };
        // Another tool's session or tokens do not count.
        assert!(quiet(
            spike_snap(50),
            &bk,
            &[session("claude", "a", 900_000)]
        ));
        assert!(quiet(
            spike_snap(50),
            &week_tokens("claude", 1_000_000),
            &busy
        ));
        // Nothing measured, nothing used, or the limit already spent.
        assert!(quiet(spike_snap(50), &[], &busy));
        assert!(quiet(spike_snap(0), &bk, &busy));
        assert!(quiet(spike_snap(100), &bk, &busy));
        // Tokens from before the window began do not calibrate it.
        let old = vec![HourBucket {
            hour: NOW - HALF_WEEK - 7_200,
            ..week_tokens("codex", 1_000_000).remove(0)
        }];
        assert!(quiet(spike_snap(50), &old, &busy));
        // A 5-hour window alone is not a weekly limit.
        let five_hour = snap(
            vec![UsageLimit {
                window_secs: Some(18_000),
                ..limit("5-hour limit", 50, NOW + 9_000)
            }],
            vec![],
        );
        assert!(quiet(five_hour, &bk, &busy));
        // A provider that is not connected is ignored.
        let mut offline = spike_snap(50);
        offline.providers[0].status = ProviderStatus::Error;
        assert!(quiet(offline, &bk, &busy));
    }

    #[test]
    fn weekly_of_matches_the_live_gauge() {
        use crate::pace::weekly_of;
        let week = |label: &str, used| UsageLimit {
            window_secs: Some(2 * HALF_WEEK),
            ..limit(label, used, NOW + HALF_WEEK)
        };
        let month = UsageLimit {
            window_secs: Some(30 * 86_400),
            ..limit("Monthly", 10, NOW + 86_400)
        };
        // "Weekly…" wins over a busier per-model week.
        let s = snap(
            vec![week("Fable weekly", 90), week("Weekly · all models", 40)],
            vec![],
        );
        assert_eq!(
            weekly_of(&s.providers[0]).unwrap().label,
            "Weekly · all models"
        );
        // Only group weeks (Antigravity): the most used one.
        let s = snap(
            vec![week("Gemini weekly", 20), week("Claude and GPT weekly", 60)],
            vec![],
        );
        assert_eq!(
            weekly_of(&s.providers[0]).unwrap().label,
            "Claude and GPT weekly"
        );
        // A monthly plan's side weeks are not its limit (Cursor).
        let s = snap(vec![month, week("Grok Bot weekly", 60)], vec![]);
        assert!(weekly_of(&s.providers[0]).is_none());
    }

    #[test]
    fn spike_alerts_are_off_by_default_and_old_settings_still_load() {
        assert!(!AlertSettings::default().session_spike);
        let old: AlertSettings =
            serde_json::from_str(r#"{"enabled":true,"thresholdPercent":70}"#).unwrap();
        assert!(old.enabled && !old.session_spike && old.threshold_percent == 70);
    }

    // ---- public reset feed -------------------------------------------------

    use crate::providers::reset_feed::{Event, Product};

    fn feed_on() -> AlertSettings {
        AlertSettings {
            feed_announcements: true,
            feed_upcoming: true,
            ..on()
        }
    }

    fn event(at: i64, banked: bool, summary: &str) -> Event {
        Event {
            date: "2026-12-08".into(),
            time: Some(at),
            banked,
            summary: summary.into(),
        }
    }

    fn feed(events: Vec<Event>, scheduled_for: Option<i64>) -> Feed {
        Feed {
            products: vec![Product {
                id: "claude".into(),
                name: "Claude".into(),
                events,
                scheduled_for,
            }],
        }
    }

    #[test]
    fn the_first_feed_records_and_a_later_announcement_alerts_once() {
        let mut st = FeedState::default();
        let old = event(NOW - 3_600, false, "Old news");
        assert!(feed_alerts(
            &mut st,
            &feed(vec![old.clone()], None),
            true,
            &feed_on(),
            NOW
        )
        .is_empty());
        let new = event(NOW - 60, false, "One free full reset for everyone.");
        let both = feed(vec![new, old], None);
        let a = feed_alerts(&mut st, &both, true, &feed_on(), NOW + 300);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::FeedAnnouncement);
        assert_eq!(a[0].title, "Claude limit reset announced");
        assert_eq!(a[0].body, "One free full reset for everyone.");
        assert!(feed_alerts(&mut st, &both, true, &feed_on(), NOW + 600).is_empty());
        // A banked credit says so; an empty summary falls back to the day.
        let banked = event(NOW, true, "");
        let a = feed_alerts(
            &mut st,
            &feed(vec![banked], None),
            true,
            &feed_on(),
            NOW + 900,
        );
        assert_eq!(a[0].title, "Claude banked reset announced");
        assert_eq!(a[0].body, "Announced 2026-12-08.");
    }

    #[test]
    fn old_announcements_and_stale_feeds_stay_quiet() {
        let mut st = FeedState::default();
        feed_alerts(&mut st, &feed(vec![], None), true, &feed_on(), NOW);
        // Seen for the first time, but four days old: history, not news.
        let archive = event(NOW - 4 * 86_400, false, "Archive");
        assert!(feed_alerts(&mut st, &feed(vec![archive], None), true, &feed_on(), NOW).is_empty());
        // A stale copy runs nothing and changes nothing.
        let new = event(NOW, false, "New");
        assert!(feed_alerts(
            &mut st,
            &feed(vec![new.clone()], None),
            false,
            &feed_on(),
            NOW
        )
        .is_empty());
        assert_eq!(
            feed_alerts(&mut st, &feed(vec![new], None), true, &feed_on(), NOW).len(),
            1
        );
    }

    #[test]
    fn a_long_summary_is_cut() {
        let mut st = FeedState::default();
        feed_alerts(&mut st, &feed(vec![], None), true, &feed_on(), NOW);
        let long = "é".repeat(400);
        let a = feed_alerts(
            &mut st,
            &feed(vec![event(NOW, false, &long)], None),
            true,
            &feed_on(),
            NOW,
        );
        assert_eq!(a[0].body.chars().count(), SUMMARY_CHARS + 1);
        assert!(a[0].body.ends_with('…'));
    }

    #[test]
    fn an_announced_reset_inside_the_lead_reminds_once_even_on_the_first_feed() {
        let mut st = FeedState::default();
        let at = NOW + 45 * 60;
        // Two hours away with a one-hour lead: not yet.
        assert!(feed_alerts(
            &mut st,
            &feed(vec![], Some(at)),
            true,
            &feed_on(),
            at - 7_200
        )
        .is_empty());
        let a = feed_alerts(&mut st, &feed(vec![], Some(at)), true, &feed_on(), NOW);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].kind, AlertKind::FeedUpcoming);
        assert_eq!(a[0].title, "Claude reset in 45m");
        assert!(
            feed_alerts(&mut st, &feed(vec![], Some(at)), true, &feed_on(), NOW + 60).is_empty()
        );
        // Past: forgotten. A new time for the same product reminds again.
        feed_alerts(&mut st, &feed(vec![], None), true, &feed_on(), at + 60);
        assert!(st.reminded.is_empty());
        let later = at + 86_400;
        assert_eq!(
            feed_alerts(
                &mut st,
                &feed(vec![], Some(later)),
                true,
                &feed_on(),
                later - 600
            )
            .len(),
            1
        );
    }

    #[test]
    fn feed_switches_are_honored_and_off_by_default() {
        let d = AlertSettings::default();
        assert!(!d.feed_announcements && !d.feed_upcoming && d.feed_lead_mins == 60);
        let at = NOW + 600;
        let run = |settings: AlertSettings| {
            let mut st = FeedState::default();
            feed_alerts(&mut st, &feed(vec![], None), true, &settings, NOW - 60);
            feed_alerts(
                &mut st,
                &feed(vec![event(NOW, false, "x")], Some(at)),
                true,
                &settings,
                NOW,
            )
            .iter()
            .map(|a| a.kind)
            .collect::<Vec<_>>()
        };
        assert_eq!(
            run(feed_on()),
            vec![AlertKind::FeedAnnouncement, AlertKind::FeedUpcoming]
        );
        assert_eq!(
            run(AlertSettings {
                feed_upcoming: false,
                ..feed_on()
            }),
            vec![AlertKind::FeedAnnouncement]
        );
        assert_eq!(
            run(AlertSettings {
                feed_announcements: false,
                ..feed_on()
            }),
            vec![AlertKind::FeedUpcoming]
        );
        assert!(run(AlertSettings {
            enabled: false,
            ..feed_on()
        })
        .is_empty());
        // The lead is clamped to 5 minutes .. 1 day.
        let s = AlertSettings {
            feed_lead_mins: 0,
            ..feed_on()
        }
        .sanitized();
        assert_eq!(s.feed_lead_mins, 5);
        let s = AlertSettings {
            feed_lead_mins: 99_999,
            ..feed_on()
        }
        .sanitized();
        assert_eq!(s.feed_lead_mins, 1_440);
    }

    #[test]
    fn settings_are_written_private_and_old_files_still_load() {
        let dir = std::env::temp_dir().join(format!("tokai-alerts-{}", std::process::id()));
        let path = dir.join("alerts.json");
        let secret = AlertSettings {
            // Made up, and built at run time: no token-shaped literal in the source.
            telegram_bot_token: format!("{}:{}", 123_456_789, "x".repeat(35)),
            ..AlertSettings::default()
        };
        // A world-readable file from before is tightened too.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "{}").unwrap();
        write_private(&path, &secret).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let back: AlertSettings = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(back, secret);
        std::fs::remove_dir_all(&dir).unwrap();
        // A file written before the phone channels existed keeps working.
        let old: AlertSettings = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert!(old.enabled && !old.ntfy_enabled && !old.telegram_enabled);
        assert_eq!(old.ntfy_server, "https://ntfy.sh");
        // Pasted values lose stray spaces; an empty server falls back to ntfy.sh.
        let s = AlertSettings {
            ntfy_server: " ".into(),
            telegram_chat_id: " -1001234567 ".into(),
            ..AlertSettings::default()
        }
        .sanitized();
        assert_eq!(
            (s.ntfy_server.as_str(), s.telegram_chat_id.as_str()),
            ("https://ntfy.sh", "-1001234567")
        );
    }
}
