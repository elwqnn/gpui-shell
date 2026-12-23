//! Clock module configuration.

use serde::{Deserialize, Serialize};

/// Clock module configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockConfig {
    /// A double space splits the muted date from the time.
    pub format_horizontal: String,
    /// One line per `\n`.
    pub format_vertical: String,
    /// In the calendar.
    pub week_starts_on_sunday: bool,
}

impl Default for ClockConfig {
    fn default() -> Self {
        Self {
            format_horizontal: "%a %d %b  %H:%M".into(),
            format_vertical: "%H\n%M".into(),
            week_starts_on_sunday: false,
        }
    }
}
