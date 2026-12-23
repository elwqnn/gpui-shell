//! Warns once at the low and once at the critical battery level.

use futures_signals::signal::SignalExt;
use futures_util::StreamExt;
use gpui::App;
use services::{BatteryData, BatteryLevel, BatteryState, LocalSlot};
use ui::format;

use crate::state::AppState;

/// The level to have warned about after `battery` changed, given the last one.
/// Only a charge takes it back, so a charge that wavers warns once.
fn warning(warned: BatteryLevel, battery: &BatteryData) -> BatteryLevel {
    if battery.is_charging() || battery.is_full() {
        return BatteryLevel::Normal;
    }
    if battery.state != BatteryState::Discharging {
        return warned;
    }
    match (warned, battery.level()) {
        (_, BatteryLevel::Normal) | (BatteryLevel::Critical, _) => warned,
        (_, level) => level,
    }
}

fn body(battery: &BatteryData) -> String {
    let left = format!("{} left", format::percent(battery.percentage));
    match battery.time_to_empty {
        Some(time) => format!("{left}, about {}", format::duration(time)),
        None => left,
    }
}

pub fn init(cx: &mut App) {
    let mut updates = AppState::upower(cx).subscribe().to_stream();
    cx.spawn(async move |cx| {
        let mut warned = BatteryLevel::Normal;
        while let Some(data) = updates.next().await {
            let Some(battery) = data.battery else {
                continue;
            };
            let level = warning(warned, &battery);
            if std::mem::replace(&mut warned, level) == level {
                continue;
            }
            cx.update(|cx| {
                let notifications = AppState::notification(cx);
                let summary = match level {
                    BatteryLevel::Normal => {
                        return notifications.clear_local(LocalSlot::Battery);
                    }
                    BatteryLevel::Low => "Battery low",
                    BatteryLevel::Critical => "Battery critical",
                };
                notifications.post_local(LocalSlot::Battery, summary.into(), body(&battery));
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn each_level_warns_once_until_the_battery_charges() {
        use BatteryLevel::{Critical, Low, Normal};
        use BatteryState::{Charging, Discharging, Unknown};

        let mut warned = Normal;
        let mut changes = Vec::new();
        for (state, percentage) in [
            (Charging, 4),
            (Discharging, 21),
            (Discharging, 20),
            (Discharging, 21),
            (Discharging, 19),
            (Unknown, 19),
            (Discharging, 5),
            (Discharging, 6),
            (Discharging, 4),
            (Charging, 4),
            (Charging, 5),
            (Discharging, 5),
        ] {
            let battery = BatteryData {
                percentage,
                state,
                ..Default::default()
            };
            let level = warning(warned, &battery);
            if level != warned {
                changes.push((percentage, level));
            }
            warned = level;
        }
        assert_eq!(
            changes,
            [(20, Low), (5, Critical), (4, Normal), (5, Critical)]
        );
    }

    #[test]
    fn the_body_gives_the_time_left_when_it_is_known() {
        let battery = BatteryData {
            percentage: 18,
            ..Default::default()
        };
        assert_eq!(body(&battery), "18% left");
        let timed = BatteryData {
            time_to_empty: Some(Duration::from_secs(35 * 60)),
            ..battery
        };
        assert_eq!(body(&timed), "18% left, about 35m");
    }
}
