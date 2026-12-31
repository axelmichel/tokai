//! Small time helpers shared by provider adapters.

use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn format_resets_in(iso: &str) -> String {
    let Some(target) = parse_iso_to_unix(iso) else {
        return iso.to_string();
    };
    format_resets_in_unix(target)
}

/// `target_ms` is a unix timestamp in milliseconds, the shape Cursor's billing cycle uses.
pub(super) fn format_resets_in_unix_ms(target_ms: i64) -> String {
    format_resets_in_unix(target_ms / 1000)
}

pub(super) fn format_resets_in_unix(target_secs: i64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    countdown(target_secs - now)
}

/// "5d 17h", "2h 52m", "14m", "45s", "now" for the seconds left; the panel's `countdownText`
/// writes the same text as it ticks between reads.
fn countdown(delta: i64) -> String {
    if delta <= 0 {
        return "now".into();
    }
    // The last minute counts seconds, as the panel's ticking countdown does (#96).
    if delta < 60 {
        return format!("{delta}s");
    }
    let days = delta / 86_400;
    let hours = (delta % 86_400) / 3_600;
    let mins = (delta % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

pub(super) fn parse_iso_to_unix(iso: &str) -> Option<i64> {
    parse_iso_to_unix_ms(iso).map(|ms| ms.div_euclid(1000))
}

/// Unix milliseconds: the fraction of a second kept to the millisecond.
pub(super) fn parse_iso_to_unix_ms(iso: &str) -> Option<i64> {
    let trimmed = iso.trim().trim_end_matches('Z');
    let (date, rest) = trimmed.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;

    // "12:00:00.5+05:30": the wall time, then an optional numeric offset.
    let (time, offset_secs) = match rest.find(['+', '-']) {
        Some(at) => {
            let sign = if rest[at..].starts_with('-') { -1 } else { 1 };
            // "+05:30", "+0530" or "+05".
            let digits: String = rest[at + 1..].chars().filter(|c| *c != ':').collect();
            if digits.len() != 2 && digits.len() != 4 {
                return None;
            }
            let h: i64 = digits[..2].parse().ok()?;
            let m: i64 = digits
                .get(2..)
                .filter(|d| !d.is_empty())
                .unwrap_or("0")
                .parse()
                .ok()?;
            (&rest[..at], sign * (h * 3_600 + m * 60))
        }
        None => (rest, 0),
    };
    let mut time_parts = time.split(':');
    let hour: i64 = time_parts.next()?.parse().ok()?;
    let minute: i64 = time_parts.next()?.parse().ok()?;
    let second_str = time_parts.next().unwrap_or("0");
    let (whole, fraction) = second_str.split_once('.').unwrap_or((second_str, ""));
    let second: i64 = whole.parse().ok()?;
    // ".5" is 500 ms, ".123456" is 123 ms.
    let millis = fraction
        .chars()
        .chain(std::iter::repeat('0'))
        .take(3)
        .try_fold(0, |acc, c| Some(acc * 10 + i64::from(c.to_digit(10)?)))?;

    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + hour * 3_600 + minute * 60 + second - offset_secs) * 1000 + millis)
}

pub(super) fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn format_system_now() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| format!("{}Z", d.as_secs()))
        .unwrap_or_else(|_| "0Z".into())
}

#[cfg(test)]
mod tests {
    use super::{countdown, parse_iso_to_unix};

    #[test]
    fn milliseconds_are_kept_and_seconds_still_floor() {
        use super::parse_iso_to_unix_ms;
        let ms = parse_iso_to_unix_ms("2026-12-07T17:00:01.25Z").unwrap();
        assert_eq!(ms % 1000, 250);
        assert_eq!(
            parse_iso_to_unix_ms("2026-12-07T17:00:01.123456Z").unwrap() % 1000,
            123
        );
        assert_eq!(
            parse_iso_to_unix_ms("2026-12-07T17:00:01Z").unwrap(),
            ms - 250
        );
        assert_eq!(
            parse_iso_to_unix("2026-12-07T17:00:01.999Z"),
            Some((ms - 250) / 1000)
        );
        assert_eq!(
            parse_iso_to_unix_ms("2026-12-07T22:30:01.500+05:30"),
            Some(ms + 250),
            "an offset still applies"
        );
        assert_eq!(parse_iso_to_unix_ms("2026-12-07T17:00:01.x5Z"), None);
    }

    #[test]
    fn countdown_counts_seconds_in_the_last_minute() {
        assert_eq!(countdown(0), "now");
        assert_eq!(countdown(-5), "now");
        assert_eq!(countdown(1), "1s");
        assert_eq!(countdown(59), "59s");
        assert_eq!(countdown(60), "1m");
        assert_eq!(countdown(14 * 60 + 59), "14m");
        assert_eq!(countdown(2 * 3_600 + 52 * 60), "2h 52m");
        assert_eq!(countdown(5 * 86_400 + 17 * 3_600), "5d 17h");
    }

    #[test]
    fn iso_offsets_are_applied() {
        let utc = parse_iso_to_unix("2026-12-07T06:30:00Z").unwrap();
        assert_eq!(parse_iso_to_unix("2026-12-07T06:30:00+00:00"), Some(utc));
        assert_eq!(parse_iso_to_unix("2026-12-07T12:00:00+05:30"), Some(utc));
        assert_eq!(parse_iso_to_unix("2026-12-06T22:30:00-08:00"), Some(utc));
        assert_eq!(
            parse_iso_to_unix("2026-12-07T12:00:00.959678+05:30"),
            Some(utc)
        );
        assert_eq!(parse_iso_to_unix("2026-12-07T06:30:00.001Z"), Some(utc));
        assert_eq!(parse_iso_to_unix("2026-12-07T06:30:00"), Some(utc));
        assert_eq!(parse_iso_to_unix("2026-12-07T12:00:00+0530"), Some(utc));
        assert_eq!(parse_iso_to_unix("2026-12-07T11:30:00+05"), Some(utc));
    }
}
