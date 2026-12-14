//! OSD module configuration.

use serde::{Deserialize, Serialize};

/// OSD screen position.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
pub enum OsdPosition {
    Top,
    Bottom,
    Left,
    #[default]
    Right,
}

/// OSD configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OsdConfig {
    pub position: OsdPosition,
    /// Deprecated: `[tokens.surface] osd` in theme.toml.
    #[serde(skip_serializing)]
    pub opacity: Option<f32>,
}

impl Default for OsdConfig {
    fn default() -> Self {
        Self {
            position: OsdPosition::Right,
            opacity: None,
        }
    }
}
