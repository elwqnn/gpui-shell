//! Helpers shared by the media surfaces: cover loading and track progress.

use std::path::PathBuf;

use gpui::{ImageSource, IntoElement, div, prelude::*};

use crate::{Color, Label, LabelCommon, ProgressBar, Spacing, TextRole, h_flex};

/// `http(s)` sources are fetched through the app's HTTP client; anything
/// else is a path, with `~/` expanded.
pub fn image_source(source: &str) -> ImageSource {
    if source.starts_with("http://") || source.starts_with("https://") {
        return source.to_string().into();
    }
    match (source.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest).into(),
        _ => PathBuf::from(source).into(),
    }
}

/// `1:05`, or `1:02:05` past an hour.
pub fn format_track_time(us: i64) -> String {
    let total = (us / 1_000_000).max(0);
    let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Elapsed time, the track and the total, as media cards show under a title.
pub fn track_progress(position_us: i64, duration_us: i64) -> impl IntoElement {
    let duration = duration_us.max(1);
    let time = |us| {
        Label::new(format_track_time(us))
            .role(TextRole::DataSm)
            .color(Color::Muted)
    };
    h_flex()
        .w_full()
        .gap(Spacing::Medium.pixels())
        .child(time(position_us))
        .child(div().flex_1().child(ProgressBar::new(
            position_us.clamp(0, duration) as f32,
            duration as f32,
        )))
        .child(time(duration_us))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_times_show_hours_only_when_needed() {
        assert_eq!(format_track_time(65_000_000), "1:05");
        assert_eq!(format_track_time(3_725_000_000), "1:02:05");
        assert_eq!(format_track_time(-5), "0:00");
    }
}
