//! What the alerts say, in the chosen language (`crate::text`). When they are
//! sent is decided in the parent module; its tests check the English.

use crate::text::{decimal, is_english, label, t};

/// "Codex weekly limit", "Claude current session limit"; in other languages the
/// panel's name for it, "Codex · Limite semanal".
pub(super) fn limit_name(provider: &str, name: &str) -> String {
    let limit = if is_english() {
        let name = name.to_lowercase();
        let suffix = if name.ends_with("limit") {
            ""
        } else {
            " limit"
        };
        format!("{name}{suffix}")
    } else {
        label(name)
    };
    t("alert.limit", &[("tool", &provider), ("limit", &limit)])
}

/// The time to a reset, when the tool reports one.
fn known(resets_in: &str) -> Option<&str> {
    Some(resets_in.trim()).filter(|time| !matches!(*time, "" | "n/a"))
}

pub(super) fn resets_in(resets_in: &str) -> String {
    match known(resets_in) {
        Some(time) => t("alert.resetsIn", &[("time", &time)]),
        None => t("alert.resetsUnknown", &[]),
    }
}

pub(super) fn next_reset_in(resets_in: &str) -> String {
    match known(resets_in) {
        Some(time) => t("alert.nextResetIn", &[("time", &time)]),
        None => t("alert.nextResetUnknown", &[]),
    }
}

/// "Full reset — expires in 9d 0h."
pub(super) fn grant(title: &str, left: i64) -> String {
    let (reset, time) = (label(title), span(left));
    t("alert.grant", &[("reset", &reset), ("time", &time)])
}

/// A session's title in the spike alert, and how fast it burns.
pub(super) fn spike(provider: &str, session: &str) -> String {
    let untitled = t("agents.untitled", &[]);
    let session = if session.trim().is_empty() {
        &untitled
    } else {
        session
    };
    t("alert.spike", &[("tool", &provider), ("session", &session)])
}

pub(super) fn spike_body(project: &str, limit: &str, rate: f64, times: f64) -> String {
    let (rate, times) = (decimal(rate), decimal(times));
    if project.is_empty() {
        return t(
            "alert.spikeBody",
            &[("rate", &rate), ("limit", &limit), ("times", &times)],
        );
    }
    t(
        "alert.spikeBodyIn",
        &[
            ("project", &project),
            ("rate", &rate),
            ("limit", &limit),
            ("times", &times),
        ],
    )
}

pub(super) fn span(secs: i64) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3_600, secs % 3_600 / 60);
    match (d, h) {
        (0, 0) => format!("{}m", m.max(1)),
        (0, _) => format!("{h}h {m}m"),
        _ => format!("{d}d {h}h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alerts_speak_the_chosen_language() {
        assert_eq!(
            limit_name("Claude", "Current Session"),
            "Claude current session limit"
        );
        assert_eq!(resets_in("n/a"), "Resets in an unknown time.");
        crate::text::speak("pt-BR");
        let limit = limit_name("Codex", "Weekly limit");
        assert_eq!(limit, "Codex · Limite semanal");
        assert_eq!(
            t("alert.limitAt", &[("limit", &limit), ("percent", &82)]),
            "Codex · Limite semanal em 82%"
        );
        assert_eq!(resets_in("3d 4h"), "Reinicia em 3d 4h.");
        assert_eq!(
            grant("Full reset", 9 * 86_400),
            "Reset completo: expira em 9d 0h."
        );
        assert_eq!(
            spike_body("", &limit, 3.06, 2.5),
            "Esta sessão consome cerca de 3,1% por hora (Codex · Limite semanal), 2,5× o ritmo que dura até o reset. Pause ou termine a sessão."
        );
    }
}
