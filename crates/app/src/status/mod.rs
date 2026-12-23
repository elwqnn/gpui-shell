//! How each domain state from `services` looks: its words, icon and level,
//! written once. Screens ask the state; none matches on it.

pub mod battery;
pub mod connection;
pub mod failure;
pub mod icons;
pub mod identity;
pub mod media;

use std::time::SystemTime;

use gpui::SharedString;
use services::{BatteryLevel, ChargeLimit, ServiceStatus, SessionSwitch, UPowerData, Urgency};
use ui::{IconName, Level, format};

use crate::launcher::content::{Fact, Meta};
use crate::launcher::modules::wallpaper::Generation;

pub trait Status {
    fn label(&self) -> SharedString;
    fn icon(&self) -> IconName;
    fn level(&self) -> Level;

    /// The state as a row's meta: its word beside its dot.
    fn meta(&self) -> Meta {
        Meta::text(self.label()).dot(self.level())
    }

    /// The state as the inspector's "Status" fact.
    fn fact(&self) -> Fact {
        Fact::new("Status", self.label()).dot(self.level())
    }
}

/// A queued command that acts on one object: its path and busy word.
pub trait Busy {
    fn busy(&self) -> Option<(&str, &'static str)>;
}

/// What the queue is doing to the object at `path` right now.
pub fn busy<C: Busy>(pending: &[C], path: &str) -> Option<SharedString> {
    pending.iter().rev().find_map(|command| {
        let (on, word) = command.busy()?;
        (on == path).then(|| word.into())
    })
}

/// Charging shows in the icon, never in the colour.
pub fn battery(level: BatteryLevel) -> Level {
    match level {
        BatteryLevel::Critical => Level::Error,
        BatteryLevel::Low => Level::Warning,
        BatteryLevel::Normal => Level::Neutral,
    }
}

/// What the battery does and for how long: "1h 5m remaining".
pub fn battery_state(upower: &UPowerData) -> Option<String> {
    let battery = upower.battery.as_ref()?;
    let charging = battery.is_charging();
    let time = if charging {
        battery.time_to_full
    } else {
        // On mains, a trickle rate gives hundreds of hours. A weak charger gives a real time.
        battery
            .time_to_empty
            .filter(|time| upower.on_battery != Some(false) || time.as_secs() < 24 * 60 * 60)
    };
    // UPower reports 0 s when it has no estimate.
    let time = time.filter(|time| !time.is_zero()).map(format::duration);
    Some(match time {
        Some(time) if charging => format!("{time} to full"),
        Some(time) => format!("{time} remaining"),
        None if charging => "Charging".into(),
        None if battery.is_full() => "Fully charged".into(),
        // Charging paused, e.g. held at the charge limit.
        None if upower.on_battery == Some(false) => "Plugged in".into(),
        None => "On battery".into(),
    })
}

/// The [`battery_state`], and the charge limit when it is on.
pub fn battery_text(upower: &UPowerData) -> Option<String> {
    let text = battery_state(upower)?;
    Some(match upower.charge_limit {
        Some(ChargeLimit {
            enabled: true,
            end_threshold: Some(end),
        }) => format!("{text} · limit {}", format::percent(end)),
        _ => text,
    })
}

/// The charge and [`battery_text`], for a tooltip.
pub fn battery_line(upower: &UPowerData) -> Option<String> {
    let charge = format::percent(upower.battery.as_ref()?.percentage);
    Some(format!("{charge} · {}", battery_text(upower)?))
}

pub fn urgency(urgency: Urgency) -> Level {
    match urgency {
        Urgency::Low => Level::Muted,
        Urgency::Normal => Level::Neutral,
        Urgency::Critical => Level::Error,
    }
}

/// The night light or keep awake: why it went off comes before "Off".
pub fn session_switch(switch: &SessionSwitch) -> SharedString {
    match &switch.error {
        Some(error) => error.clone().into(),
        None => if switch.on { "On" } else { "Off" }.into(),
    }
}

impl Status for ServiceStatus {
    fn label(&self) -> SharedString {
        match self {
            Self::Active => "Active",
            Self::Initializing => "Starting",
            Self::Error(_) => "Error",
            Self::Stopped => "Stopped",
            Self::Unavailable => "Unavailable",
        }
        .into()
    }

    fn icon(&self) -> IconName {
        match self {
            Self::Active => IconName::CheckCircle,
            Self::Initializing => IconName::LoaderCircle,
            Self::Error(_) => IconName::XCircle,
            Self::Stopped => IconName::Play,
            Self::Unavailable => IconName::CircleAlert,
        }
    }

    fn level(&self) -> Level {
        match self {
            Self::Active => Level::Success,
            Self::Initializing => Level::Accent,
            Self::Error(_) => Level::Error,
            Self::Stopped | Self::Unavailable => Level::Muted,
        }
    }
}

/// A theme registry, or all of them at once.
pub enum RegistryState {
    NotDownloaded,
    Downloaded,
    Failed(SharedString),
    Cloning,
    Updating,
}

impl RegistryState {
    pub fn new(fetching: bool, error: Option<&SharedString>, cached: bool) -> Self {
        match (fetching, error, cached) {
            (true, _, true) => Self::Updating,
            (true, _, false) => Self::Cloning,
            (false, Some(error), _) => Self::Failed(error.clone()),
            (false, None, true) => Self::Downloaded,
            (false, None, false) => Self::NotDownloaded,
        }
    }

    /// The line under the label on the registries page.
    pub fn detail(&self, repo: &str, schemes: usize, updated: Option<SystemTime>) -> SharedString {
        match self {
            Self::Updating => "Pulling the latest schemes".into(),
            Self::Cloning => format!("Cloning {repo}").into(),
            Self::Failed(error) => error.clone(),
            Self::Downloaded => match updated {
                Some(updated) => {
                    format!(
                        "{schemes} schemes · updated {}",
                        format::relative_ago(updated)
                    )
                }
                None => format!("{schemes} schemes"),
            }
            .into(),
            Self::NotDownloaded => format!("Not downloaded · {repo}").into(),
        }
    }
}

impl Status for RegistryState {
    fn label(&self) -> SharedString {
        match self {
            Self::Updating => "Updating…",
            Self::Cloning => "Cloning…",
            Self::Failed(_) => "Failed",
            Self::Downloaded => "Downloaded",
            Self::NotDownloaded => "Not downloaded",
        }
        .into()
    }

    fn icon(&self) -> IconName {
        match self {
            Self::Updating | Self::Cloning => IconName::Refresh,
            Self::Failed(_) => IconName::CircleAlert,
            Self::Downloaded => IconName::Globe,
            Self::NotDownloaded => IconName::Download,
        }
    }

    fn level(&self) -> Level {
        match self {
            Self::Failed(_) => Level::Error,
            Self::Downloaded => Level::Success,
            Self::Updating | Self::Cloning | Self::NotDownloaded => Level::Muted,
        }
    }
}

impl Status for Generation {
    fn label(&self) -> SharedString {
        match self {
            Self::Idle => "none yet".into(),
            Self::Running(name) => format!("generating from {name}").into(),
            Self::Ready(name, _) => format!("from {name}").into(),
            Self::Failed(error) => error.clone(),
        }
    }

    fn icon(&self) -> IconName {
        match self {
            Self::Idle => IconName::Palette,
            Self::Running(_) => IconName::LoaderCircle,
            Self::Ready(..) => IconName::CheckCircle,
            Self::Failed(_) => IconName::CircleAlert,
        }
    }

    fn level(&self) -> Level {
        match self {
            Self::Idle => Level::Muted,
            Self::Running(_) => Level::Accent,
            Self::Ready(..) => Level::Success,
            Self::Failed(_) => Level::Error,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use services::{BatteryData, BatteryState};

    use super::*;

    #[test]
    fn the_battery_text_gives_the_time_or_the_state() {
        use BatteryState::{Charging, Discharging, FullyCharged};

        let text = |state, minutes: u64, on_battery, limit: Option<u8>| {
            let time = Some(Duration::from_secs(minutes * 60));
            let upower = UPowerData {
                battery: Some(BatteryData {
                    percentage: 80,
                    state,
                    time_to_empty: time,
                    time_to_full: time,
                    ..Default::default()
                }),
                on_battery: Some(on_battery),
                charge_limit: limit.map(|end| ChargeLimit {
                    enabled: true,
                    end_threshold: Some(end),
                }),
                ..Default::default()
            };
            battery_line(&upower).unwrap()
        };
        for (text, expected) in [
            (text(Discharging, 65, true, None), "80% · 1h 5m remaining"),
            (text(Discharging, 0, true, None), "80% · On battery"),
            (text(Discharging, 65, false, None), "80% · 1h 5m remaining"),
            (text(Discharging, 14_374, false, None), "80% · Plugged in"),
            (text(Charging, 20, false, None), "80% · 20m to full"),
            (text(Charging, 0, false, None), "80% · Charging"),
            (text(FullyCharged, 0, false, None), "80% · Fully charged"),
            (
                text(Discharging, 0, false, Some(80)),
                "80% · Plugged in · limit 80%",
            ),
        ] {
            assert_eq!(text, expected);
        }
        assert_eq!(battery_line(&UPowerData::default()), None);
    }
}
