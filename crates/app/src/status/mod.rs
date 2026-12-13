//! Domain states from `services` mapped onto `ui::Level`, once.

use services::{BatteryLevel, Urgency};
use ui::Level;

/// Charging shows in the icon, never in the colour.
pub fn battery(level: BatteryLevel) -> Level {
    match level {
        BatteryLevel::Critical => Level::Error,
        BatteryLevel::Low => Level::Warning,
        BatteryLevel::Normal => Level::Neutral,
    }
}

pub fn urgency(urgency: Urgency) -> Level {
    match urgency {
        Urgency::Low => Level::Muted,
        Urgency::Normal => Level::Neutral,
        Urgency::Critical => Level::Error,
    }
}
