//! One severity scale for every status colour, and the thresholds that pick it.

use gpui::Hsla;

use super::{ThemeColors, tokens};

/// How much attention something asks for. [`ThemeColors::level`] gives its colours.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// The default text colour: nothing to report.
    #[default]
    Neutral,
    Accent,
    Success,
    Warning,
    Error,
    /// Present but switched off or out of play.
    Muted,
}

/// A level's foreground, its soft fill and its border.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelColors {
    pub fg: Hsla,
    pub bg: Hsla,
    pub border: Hsla,
}

/// A value-to-level rule as data: `base` below the steps, the last step
/// reached (`>=`) above them, and [`Level::Warning`] past `max`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub base: Level,
    pub steps: &'static [(f32, Level)],
    pub max: f32,
}

impl Thresholds {
    /// A usage percentage: quiet until it nears full.
    pub const USAGE: Self = Self {
        base: Level::Neutral,
        steps: &[(70., Level::Warning), (90., Level::Error)],
        max: f32::INFINITY,
    };

    /// A temperature in degrees Celsius.
    pub const TEMPERATURE: Self = Self {
        base: Level::Neutral,
        steps: &[(70., Level::Warning), (85., Level::Error)],
        max: f32::INFINITY,
    };

    /// A meter's fill, as a fraction of its length.
    pub const METER: Self = Self {
        base: Level::Success,
        steps: &[
            (0.5, Level::Accent),
            // Strictly above 0.8, as the old rule was.
            (0.8_f32.next_up(), Level::Error),
        ],
        max: 1.,
    };
}

impl Level {
    /// The level `value` earns under `thresholds`.
    pub fn from_ratio(value: f32, thresholds: &Thresholds) -> Self {
        if value > thresholds.max {
            return Self::Warning;
        }
        thresholds
            .steps
            .iter()
            .rev()
            .find(|(edge, _)| value >= *edge)
            .map_or(thresholds.base, |(_, level)| *level)
    }
}

impl ThemeColors {
    /// The one map from a [`Level`] to its colours.
    pub fn level(&self, level: Level) -> LevelColors {
        let status = &self.status;
        let state = &tokens().state;
        let soft = |fg: Hsla| {
            (
                fg,
                fg.alpha(state.status_background_alpha),
                fg.alpha(state.status_border_alpha),
            )
        };
        let (fg, bg, border) = match level {
            Level::Neutral => soft(self.text),
            Level::Accent => soft(self.accent),
            Level::Muted => soft(self.text_muted),
            Level::Success => (
                status.success,
                status.success_background,
                status.success_border,
            ),
            Level::Warning => (
                status.warning,
                status.warning_background,
                status.warning_border,
            ),
            Level::Error => (status.error, status.error_background, status.error_border),
        };
        LevelColors { fg, bg, border }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_pick_the_level() {
        let usage = |v| Level::from_ratio(v, &Thresholds::USAGE);
        assert_eq!(
            [usage(69.), usage(70.), usage(89.), usage(90.)],
            [Level::Neutral, Level::Warning, Level::Warning, Level::Error]
        );
        let temp = |v| Level::from_ratio(v, &Thresholds::TEMPERATURE);
        assert_eq!(
            [temp(69.), temp(70.), temp(85.), temp(120.)],
            [Level::Neutral, Level::Warning, Level::Error, Level::Error]
        );
        let meter = |v| Level::from_ratio(v, &Thresholds::METER);
        assert_eq!(
            [meter(0.49), meter(0.5), meter(0.8), meter(0.81), meter(1.2)],
            [
                Level::Success,
                Level::Accent,
                Level::Accent,
                Level::Error,
                Level::Warning
            ]
        );
    }
}
