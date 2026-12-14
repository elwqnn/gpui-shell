//! Level ramps: a value (volume, charge, signal) mapped onto an icon, so the
//! bar, the control center and the OSD agree on what "low" looks like.

use services::{BatteryData, PowerProfile};
use ui::IconName;

/// Wi-Fi icon for a signal strength (0-100).
pub fn wifi_signal_icon(strength: u8) -> IconName {
    match strength {
        0..=25 => IconName::WifiZero,
        26..=50 => IconName::WifiLow,
        51..=75 => IconName::WifiHigh,
        _ => IconName::Wifi,
    }
}

/// Volume icon for a level (0-100) and mute state.
pub fn volume_icon(level: u8, muted: bool) -> IconName {
    if muted {
        IconName::VolumeOff
    } else {
        match level {
            0 => IconName::VolumeLow,
            1..=50 => IconName::VolumeMedium,
            _ => IconName::Volume,
        }
    }
}

/// Brightness icon for a level (0-100).
pub fn brightness_icon(level: u8) -> IconName {
    match level {
        0..=25 => IconName::SunDim,
        26..=50 => IconName::SunMedium,
        _ => IconName::Sun,
    }
}

/// Battery icon for a charge percentage and charging state.
pub fn battery_icon(percentage: u8, charging: bool) -> IconName {
    if charging {
        IconName::BatteryCharging
    } else if percentage >= 90 {
        IconName::BatteryFull
    } else if percentage >= 60 {
        IconName::BatteryMedium
    } else if percentage >= 20 {
        IconName::BatteryLow
    } else {
        IconName::BatteryWarning
    }
}

/// Battery icon for a UPower reading, or an empty battery when the machine
/// has none.
pub fn battery_data_icon(battery: Option<&BatteryData>) -> IconName {
    match battery {
        Some(b) => battery_icon(b.percentage, b.is_charging()),
        None => IconName::Battery,
    }
}

/// Icon for a power profile.
pub fn power_profile_icon(profile: PowerProfile) -> IconName {
    match profile {
        PowerProfile::Performance => IconName::Zap,
        PowerProfile::PowerSaver => IconName::Moon,
        PowerProfile::Balanced | PowerProfile::Unknown => IconName::Gauge,
    }
}

/// The battery badge for a power profile; none for the default one.
pub fn power_profile_badge(profile: PowerProfile) -> Option<IconName> {
    match profile {
        PowerProfile::PowerSaver => Some(IconName::Leaf),
        PowerProfile::Performance => Some(IconName::Zap),
        PowerProfile::Balanced | PowerProfile::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_icon_thresholds() {
        let at = [0, 25, 26, 50, 51, 100].map(brightness_icon);
        assert_eq!(
            at,
            [
                IconName::SunDim,
                IconName::SunDim,
                IconName::SunMedium,
                IconName::SunMedium,
                IconName::Sun,
                IconName::Sun,
            ]
        );
    }

    /// Each ramp has to actually change icon across its range - one that
    /// returns the same icon everywhere is a constant, not a ramp.
    #[test]
    fn the_level_ramps_are_not_constants() {
        let volume = [0, 25, 100].map(|l| volume_icon(l, false));
        let brightness = [0, 40, 100].map(brightness_icon);
        let wifi = [0, 40, 60, 100].map(wifi_signal_icon);

        for ramp in [&volume[..], &brightness[..], &wifi[..]] {
            let mut seen = ramp.to_vec();
            seen.dedup();
            assert_eq!(seen.len(), ramp.len(), "ramp repeats an icon: {ramp:?}");
        }

        let battery = [0, 30, 70, 100].map(|p| battery_icon(p, false));
        let mut seen = battery.to_vec();
        seen.dedup();
        assert_eq!(
            seen.len(),
            battery.len(),
            "battery ramp repeats: {battery:?}"
        );

        assert_eq!(volume_icon(80, true), IconName::VolumeOff);
        assert_eq!(battery_icon(80, true), IconName::BatteryCharging);
    }
}
