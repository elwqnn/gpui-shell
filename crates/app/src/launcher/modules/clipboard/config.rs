//! Clipboard module configuration.

use serde::{Deserialize, Serialize};

/// Clipboard module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardConfig {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            prefix: ";clip".into(),
            aliases: vec![";c".into()],
        }
    }
}
