//! Wallpaper module configuration.

use serde::{Deserialize, Serialize};

/// Wallpaper module configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperConfig {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
    pub directory: String,
    #[serde(default, skip_serializing, deserialize_with = "removed_columns")]
    pub columns: Option<()>,
    /// Generate dark and light themes from an applied wallpaper with
    /// matugen, offered in the Themes module. Never applied on its own.
    pub matugen: bool,
    /// matugen `--type`, e.g. `scheme-tonal-spot`, `scheme-content`.
    pub matugen_scheme: String,
}

impl Default for WallpaperConfig {
    fn default() -> Self {
        Self {
            prefix: ";wall".into(),
            aliases: vec![";wp".into()],
            directory: "~/Pictures/Wallpapers".into(),
            columns: None,
            matugen: true,
            matugen_scheme: "scheme-tonal-spot".into(),
        }
    }
}

fn removed_columns<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<()>, D::Error> {
    crate::config::removed_key(d, "launcher.modules.wallpaper.columns")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removed_columns_key_still_parses() {
        let config: WallpaperConfig =
            toml::from_str("prefix = \";wp\"\ncolumns = 3\n").expect("parses");
        assert_eq!(config.prefix, ";wp");
        assert!(config.columns.is_none());
    }
}
