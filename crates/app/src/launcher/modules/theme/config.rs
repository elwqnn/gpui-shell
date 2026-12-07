//! Theme module configuration.

use serde::{Deserialize, Serialize};

/// Themes module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemesConfig {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
}

impl Default for ThemesConfig {
    fn default() -> Self {
        Self {
            prefix: ";theme".into(),
            aliases: vec!["~".into()],
        }
    }
}
