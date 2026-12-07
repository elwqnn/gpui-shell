//! Configuration for the media (MPRIS) module.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MprisConfig {
    /// Command prefix that opens the media module.
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
}

impl Default for MprisConfig {
    fn default() -> Self {
        Self {
            prefix: ";media".into(),
            aliases: vec![";m".into()],
        }
    }
}
