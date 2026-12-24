use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::cards::EXTENSIONS;
use super::modules::{
    apps::AppsModule, calculator::CalculatorModule, capture::CaptureModule,
    clipboard::ClipboardModule, commands::CommandsModule, config::ConfigModule, emoji::EmojiModule,
    files::FilesConfig, mpris::MprisModule, pass::PassModule, services::ServicesModule,
    shell::ShellConfig, sysinfo::SysInfoModule, theme::ThemeModule, wallpaper::WallpaperConfig,
    web::WebConfig, workspaces::WorkspacesModule,
};
use super::page::Module;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub margin_top: f32,
    pub margin_right: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    /// Per-module settings, `[launcher.modules.<id>]`.
    #[serde(alias = "views")]
    pub modules: ModulesConfig,
    pub cards: CardsConfig,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            margin_top: 100.0,
            margin_right: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            modules: ModulesConfig::default(),
            cards: CardsConfig::default(),
        }
    }
}

/// The cards of the home, `[launcher.cards]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CardsConfig {
    /// From left to right: an id of [`super::cards::REGISTRY`], `ext:<folder>`
    /// or [`super::cards::EXTENSIONS`].
    pub show: Vec<String>,
    pub weather_city: String,
    pub commits_folder: String,
}

impl Default for CardsConfig {
    fn default() -> Self {
        let show = ["clock", "now-playing", "notifications", EXTENSIONS];
        Self {
            show: show.map(String::from).to_vec(),
            weather_city: String::new(),
            commits_folder: String::new(),
        }
    }
}

/// Configuration for launcher modules, one field per
/// [`super::modules::REGISTRY`] id.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ModulesConfig {
    pub apps: ModuleKeys<AppsModule>,
    pub shell: ShellConfig,
    pub web: WebConfig,
    pub files: FilesConfig,
    pub workspaces: ModuleKeys<WorkspacesModule>,
    pub wallpaper: WallpaperConfig,
    pub themes: ModuleKeys<ThemeModule>,
    pub services: ModuleKeys<ServicesModule>,
    pub sysinfo: ModuleKeys<SysInfoModule>,
    pub mpris: ModuleKeys<MprisModule>,
    pub calculator: ModuleKeys<CalculatorModule>,
    pub clipboard: ModuleKeys<ClipboardModule>,
    pub pass: ModuleKeys<PassModule>,
    pub emoji: ModuleKeys<EmojiModule>,
    pub capture: ModuleKeys<CaptureModule>,
    pub commands: ModuleKeys<CommandsModule>,
    pub config: ModuleKeys<ConfigModule>,
    #[serde(default, skip_serializing, deserialize_with = "removed_help")]
    pub help: Option<()>,
}

/// A module's prefixes; unset keys take `M::DESCRIPTOR`'s. Modules with more
/// settings hold the two keys themselves: a flattened table loses the line of
/// a bad value in `--validate`.
#[derive(Serialize, Deserialize)]
#[serde(default, bound(serialize = "", deserialize = "M: Module"))]
pub struct ModuleKeys<M> {
    pub prefix: String,
    /// Other prefixes that reach the module; `[]` turns them off.
    pub aliases: Vec<String>,
    #[serde(skip)]
    module: PhantomData<fn() -> M>,
}

impl<M> ModuleKeys<M> {
    pub fn get(&self) -> (&str, &[String]) {
        (&self.prefix, &self.aliases)
    }
}

impl<M: Module> Default for ModuleKeys<M> {
    fn default() -> Self {
        Self {
            prefix: M::DESCRIPTOR.prefix.into(),
            aliases: M::DESCRIPTOR.default_aliases(),
            module: PhantomData,
        }
    }
}

impl<M> Clone for ModuleKeys<M> {
    fn clone(&self) -> Self {
        Self {
            prefix: self.prefix.clone(),
            aliases: self.aliases.clone(),
            module: PhantomData,
        }
    }
}

impl<M> std::fmt::Debug for ModuleKeys<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleKeys")
            .field("prefix", &self.prefix)
            .field("aliases", &self.aliases)
            .finish()
    }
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

    #[test]
    fn the_config_tables_are_the_registry_ids() {
        let defaults = ModulesConfig::default();
        let table = toml::Table::try_from(&defaults).expect("serializes");
        let mut keys: Vec<&str> = table.keys().map(String::as_str).collect();
        let mut ids: Vec<&str> = super::super::modules::REGISTRY
            .iter()
            .map(|d| d.id)
            .collect();
        keys.sort_unstable();
        ids.sort_unstable();
        assert_eq!(keys, ids);
        for d in &super::super::modules::REGISTRY {
            let (prefix, aliases) = (d.keys)(&defaults);
            assert_eq!(prefix, d.prefix, "{}", d.id);
            assert_eq!(aliases, d.aliases, "{}", d.id);
        }
    }

    #[test]
    fn old_prefixes_are_default_aliases() {
        let modules = ModulesConfig::default();
        assert_eq!(modules.workspaces.prefix, ";win");
        assert_eq!(modules.workspaces.aliases, [";ws"]);
        assert_eq!(modules.services.prefix, ";svc");
        assert_eq!(modules.services.aliases, [";s"]);
        assert_eq!(modules.themes.prefix, ";theme");
        assert_eq!(modules.themes.aliases, ["~"]);
        assert_eq!(modules.apps.prefix, "@");
        assert!(modules.apps.aliases.is_empty());
    }

    #[test]
    fn a_set_prefix_and_empty_aliases_are_kept() {
        let config: LauncherConfig = toml::from_str(
            "[modules.workspaces]\nprefix = \";ws\"\n\n[modules.clipboard]\naliases = []\n",
        )
        .expect("parses");
        assert_eq!(config.modules.workspaces.prefix, ";ws");
        assert_eq!(config.modules.workspaces.aliases, [";ws"]);
        assert_eq!(config.modules.clipboard.prefix, ";clip");
        assert!(config.modules.clipboard.aliases.is_empty());
    }
}
