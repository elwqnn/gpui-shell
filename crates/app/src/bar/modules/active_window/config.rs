//! Active window module configuration.

use serde::{Deserialize, Serialize};

/// Active window module configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActiveWindowConfig {
    /// Characters kept before a word-boundary cut; 0 leaves the cut to the island width.
    pub max_length: usize,
    pub show_app_icon: bool,
}

impl Default for ActiveWindowConfig {
    fn default() -> Self {
        Self {
            max_length: 0,
            show_app_icon: true,
        }
    }
}
