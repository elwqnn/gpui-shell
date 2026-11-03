//! Tray module configuration.

use serde::{Deserialize, Serialize};

/// Tray module configuration.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrayConfig {
    /// Size in px of each tray icon. Unset, tray icons are as big as the
    /// bar's other icons.
    pub icon_size: Option<f32>,
}

impl TrayConfig {
    pub const ICON_SIZE: f32 = 15.0;
}
