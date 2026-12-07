//! Tray module configuration.

use serde::{Deserialize, Serialize};

/// Tray module configuration.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrayConfig {
    /// Deprecated: `[tokens.size] tray_icon` in theme.toml.
    #[serde(skip_serializing)]
    pub icon_size: Option<f32>,
}
