//! Shell module configuration.

use serde::{Deserialize, Serialize};

/// Shell module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellConfig {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
    pub terminal: String,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            prefix: "$".into(),
            aliases: Vec::new(),
            terminal: String::new(),
        }
    }
}
