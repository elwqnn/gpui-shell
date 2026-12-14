//! Display formats shared by every surface, so a value reads the same everywhere.
//! Services hand out raw numbers and durations; only this module turns them into text.

use std::time::{Duration, SystemTime};

/// A whole percent with no space: `4%`.
pub fn percent<T: Into<f64>>(value: T) -> String {
    format!("{:.0}%", value.into())
}

/// A transfer rate: KB/s under 1000, then MB/s with one decimal under 10.
pub fn rate<T: Into<f64>>(kb_per_sec: T) -> String {
    let kb = kb_per_sec.into();
    if kb < 1000. {
        return format!("{kb:.0} KB/s");
    }
    let mb = kb / 1000.;
    // One decimal would round 9.96 up to "10.0".
    if mb < 9.95 {
        format!("{mb:.1} MB/s")
    } else {
        format!("{mb:.0} MB/s")
    }
}

/// A size in base 1024 with one decimal: `512 B`, `1.0 KB`, `3.5 GB`.
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 3] = ["KB", "MB", "GB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64 / 1024.;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A span of minutes: `5m`, or `1h 5m` past an hour.
pub fn duration(span: Duration) -> String {
    let minutes = span.as_secs() / 60;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

/// A time of day: `09:05`.
pub fn clock(hour: u32, minute: u32) -> String {
    format!("{hour:02}:{minute:02}")
}

/// A track position from microseconds: `1:05`, or `1:02:05` past an hour.
pub fn track_time(us: i64) -> String {
    let total = (us / 1_000_000).max(0);
    let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Time since `time`, short: `now`, `5 m`, `3 h`, `2 d`.
pub fn relative(time: SystemTime) -> String {
    match age(time) {
        Some((n, unit)) => format!("{n} {unit}"),
        None => "now".to_string(),
    }
}

/// Time since `time` as a phrase: `just now`, `5 m ago`.
pub fn relative_ago(time: SystemTime) -> String {
    match age(time) {
        Some((n, unit)) => format!("{n} {unit} ago"),
        None => "just now".to_string(),
    }
}

/// Whole units since `time`, or `None` under a minute (and for the future).
fn age(time: SystemTime) -> Option<(u64, &'static str)> {
    let secs = SystemTime::now()
        .duration_since(time)
        .unwrap_or_default()
        .as_secs();
    match secs {
        0..60 => None,
        60..3600 => Some((secs / 60, "m")),
        3600..86400 => Some((secs / 3600, "h")),
        _ => Some((secs / 86400, "d")),
    }
}

/// `1 window`, `3 windows`.
pub fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// `text` cut to `chars` characters with an ellipsis; shorter text unchanged.
pub fn truncate(text: &str, chars: usize) -> String {
    match text.char_indices().nth(chars) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

/// A yes/no fact.
pub fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percents_have_no_space() {
        assert_eq!(percent(4), "4%");
        assert_eq!(percent(51.6_f32), "52%");
        assert_eq!(percent(100u8), "100%");
    }

    #[test]
    fn rates_switch_to_mb_at_1000_kb() {
        assert_eq!(rate(0), "0 KB/s");
        assert_eq!(rate(999), "999 KB/s");
        assert_eq!(rate(1000), "1.0 MB/s");
        assert_eq!(rate(1581), "1.6 MB/s");
        assert_eq!(rate(9960), "10 MB/s");
        assert_eq!(rate(12_400), "12 MB/s");
    }

    #[test]
    fn bytes_step_units_at_1024() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1024), "1.0 KB");
        assert_eq!(bytes(1024 * 1024 - 1), "1024.0 KB");
        assert_eq!(bytes(1024 * 1024), "1.0 MB");
        assert_eq!(bytes(3 << 30), "3.0 GB");
        assert_eq!(bytes(2 << 40), "2048.0 GB");
    }

    #[test]
    fn durations_show_hours_only_when_needed() {
        assert_eq!(duration(Duration::ZERO), "0m");
        assert_eq!(duration(Duration::from_secs(59 * 60 + 59)), "59m");
        assert_eq!(duration(Duration::from_secs(3600)), "1h 0m");
        assert_eq!(duration(Duration::from_secs(3900)), "1h 5m");
    }

    #[test]
    fn clocks_pad_both_fields() {
        assert_eq!(clock(9, 5), "09:05");
        assert_eq!(clock(23, 59), "23:59");
    }

    #[test]
    fn track_times_show_hours_only_when_needed() {
        assert_eq!(track_time(65_000_000), "1:05");
        assert_eq!(track_time(3_725_000_000), "1:02:05");
        assert_eq!(track_time(-5), "0:00");
    }

    #[test]
    fn relative_times_step_at_unit_boundaries() {
        let ago = |secs| SystemTime::now() - Duration::from_secs(secs);
        assert_eq!(relative(SystemTime::now()), "now");
        assert_eq!(relative(SystemTime::now() + Duration::from_secs(60)), "now");
        assert_eq!(relative(ago(60)), "1 m");
        assert_eq!(relative(ago(3600)), "1 h");
        assert_eq!(relative(ago(86_400)), "1 d");
        assert_eq!(relative_ago(SystemTime::now()), "just now");
        assert_eq!(relative_ago(ago(120)), "2 m ago");
    }

    #[test]
    fn words_and_cuts() {
        assert_eq!(plural(1, "window"), "1 window");
        assert_eq!(truncate("ação", 2), "aç…");
        assert_eq!(truncate("abc", 3), "abc");
    }
}
