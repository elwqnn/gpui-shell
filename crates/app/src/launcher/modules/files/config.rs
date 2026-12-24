//! Files module configuration.

use serde::{Deserialize, Serialize};

use super::FilesModule;
use crate::launcher::page::Module;

/// Files module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesConfig {
    pub prefix: String,
    pub aliases: Vec<String>,
    pub show_hidden: bool,
    pub grid: bool,
}

impl Default for FilesConfig {
    fn default() -> Self {
        Self {
            prefix: FilesModule::DESCRIPTOR.prefix.into(),
            aliases: FilesModule::DESCRIPTOR.default_aliases(),
            show_hidden: false,
            grid: false,
        }
    }
}
