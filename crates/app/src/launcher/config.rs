use serde::{Deserialize, Serialize};

use super::modules::{
    apps::config::AppsConfig, calculator::config::CalculatorConfig,
    clipboard::config::ClipboardConfig, config::config::ConfigEditorConfig,
    mpris::config::MprisConfig, services::config::ServicesConfig, shell::config::ShellConfig,
    sysinfo::config::SysInfoConfig, theme::config::ThemesConfig,
    wallpaper::config::WallpaperConfig, web::config::WebConfig,
    workspaces::config::WorkspacesConfig,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub width: f32,
    pub height: f32,
    pub margin_top: f32,
    pub margin_right: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    /// Opacity of the launcher surface, from 0.0 to 1.0. Unset, it follows
    /// `opacity` in `theme.toml`.
    pub opacity: Option<f32>,
    /// Per-module settings, `[launcher.modules.<id>]`.
    #[serde(alias = "views")]
    pub modules: ModulesConfig,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            width: ui::dimension(|s| s.launcher_width).as_f32(),
            height: ui::dimension(|s| s.launcher_height).as_f32(),
            margin_top: 100.0,
            margin_right: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            opacity: None,
            modules: ModulesConfig::default(),
        }
    }
}

/// Configuration for launcher modules.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ModulesConfig {
    pub apps: AppsConfig,
    pub shell: ShellConfig,
    pub web: WebConfig,
    pub workspaces: WorkspacesConfig,
    pub wallpaper: WallpaperConfig,
    pub themes: ThemesConfig,
    pub services: ServicesConfig,
    pub sysinfo: SysInfoConfig,
    pub mpris: MprisConfig,
    pub calculator: CalculatorConfig,
    pub clipboard: ClipboardConfig,
    pub config: ConfigEditorConfig,
    #[serde(default, skip_serializing, deserialize_with = "removed_help")]
    pub help: Option<()>,
}

fn removed_help<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<()>, D::Error> {
    crate::config::removed_key(d, "launcher.modules.help")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removed_help_section_still_parses() {
        let config: LauncherConfig =
            toml::from_str("[modules.help]\nprefix = \"?\"\n\n[modules.apps]\nprefix = \"@\"\n")
                .expect("parses");
        assert!(config.modules.help.is_none());
        assert_eq!(config.modules.apps.prefix, "@");
    }
}
