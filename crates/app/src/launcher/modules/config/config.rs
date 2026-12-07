//! Configuration for the config editor module.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigEditorConfig {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
}

impl Default for ConfigEditorConfig {
    fn default() -> Self {
        Self {
            prefix: ";cfg".into(),
            aliases: Vec::new(),
        }
    }
}
