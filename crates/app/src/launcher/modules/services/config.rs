//! Configuration for services status module.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServicesConfig {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
}

impl Default for ServicesConfig {
    fn default() -> Self {
        Self {
            prefix: ";svc".into(),
            aliases: vec![";s".into()],
        }
    }
}
