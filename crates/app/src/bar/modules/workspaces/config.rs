//! Workspaces module configuration.

use serde::{Deserialize, Serialize};

/// Workspaces module configuration. Workspaces show glyphs, so the old
/// label keys are read and ignored.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspacesConfig {
    #[serde(skip_serializing, deserialize_with = "removed_icons")]
    pub show_icons: Option<()>,
    #[serde(skip_serializing, deserialize_with = "removed_numbers")]
    pub show_numbers: Option<()>,
}

fn removed_icons<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<()>, D::Error> {
    crate::config::removed_key(d, "bar.modules.workspaces.show_icons")
}

fn removed_numbers<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<()>, D::Error> {
    crate::config::removed_key(d, "bar.modules.workspaces.show_numbers")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removed_label_keys_still_parse() {
        let config: WorkspacesConfig =
            toml::from_str("show_icons = true\nshow_numbers = false\n").expect("parses");
        assert_eq!(config, WorkspacesConfig::default());
    }
}
