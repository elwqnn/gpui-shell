//! Control Center configuration.

use serde::{Deserialize, Serialize};

/// Power action commands for the Control Center.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PowerActionsConfig {
    pub lock: String,
    pub sleep: String,
    pub logout: String,
    pub reboot: String,
    pub poweroff: String,
}

impl Default for PowerActionsConfig {
    fn default() -> Self {
        Self {
            lock: "loginctl lock-session".to_string(),
            sleep: "systemctl suspend".to_string(),
            logout: "loginctl terminate-session \"$XDG_SESSION_ID\"".to_string(),
            reboot: "systemctl reboot".to_string(),
            poweroff: "systemctl poweroff".to_string(),
        }
    }
}

/// Control Center configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlCenterConfig {
    /// Colour temperature of the night light, in kelvin.
    pub night_light_temperature: u16,
    pub power_actions: PowerActionsConfig,
}

impl Default for ControlCenterConfig {
    fn default() -> Self {
        Self {
            night_light_temperature: 4500,
            power_actions: PowerActionsConfig::default(),
        }
    }
}
