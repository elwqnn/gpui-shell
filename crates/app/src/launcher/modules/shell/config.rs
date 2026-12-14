//! Shell module configuration.

use serde::{Deserialize, Serialize};

use super::ShellModule;
use crate::launcher::page::Module;

/// Shell module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellConfig {
    pub prefix: String,
    pub aliases: Vec<String>,
    pub terminal: String,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            prefix: ShellModule::DESCRIPTOR.prefix.into(),
            aliases: ShellModule::DESCRIPTOR.default_aliases(),
            terminal: String::new(),
        }
    }
}
