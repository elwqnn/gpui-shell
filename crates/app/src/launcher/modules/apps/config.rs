//! Apps module configuration.

use serde::{Deserialize, Serialize};

/// Apps module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsConfig {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
}

impl Default for AppsConfig {
    fn default() -> Self {
        Self {
            prefix: "@".into(),
            aliases: Vec::new(),
        }
    }
}
