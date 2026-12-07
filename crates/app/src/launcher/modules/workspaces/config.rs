//! Workspaces module configuration.

use serde::{Deserialize, Serialize};

/// Workspaces module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspacesConfig {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
}

impl Default for WorkspacesConfig {
    fn default() -> Self {
        Self {
            prefix: ";win".into(),
            aliases: vec![";ws".into()],
        }
    }
}
