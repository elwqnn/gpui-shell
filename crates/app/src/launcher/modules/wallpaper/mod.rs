pub mod config;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gpui::{App, AppContext, Context, Global, SharedString};
use services::WallpaperCommand;
use ui::{ActiveTheme, Base16Palette, ChipStyle, IconName, WallpaperPalettes};

use self::config::WallpaperConfig;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::modules::theme::apply_palette;
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, watch};

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp"];

pub fn descriptor(config: &WallpaperConfig) -> ModuleDescriptor {
    let config = config.clone();
    ModuleDescriptor::new(
        ModuleMeta {
            id: "wallpaper",
            prefix: config.prefix.clone().into(),
            name: "Wallpaper",
            icon: IconName::GlyphEllipse,
            description: "Browse and set wallpapers",
            default: false,
            in_help: true,
        },
        move |cx| WallpaperModule::new(&config, cx),
    )
}

/// The theme generated from the last applied wallpaper. A global, so it
/// outlives the launcher window.
#[derive(Default)]
pub(crate) struct GeneratedTheme {
    state: Generation,
    /// Bumped per wallpaper, so a slower earlier run can't land last.
    id: u64,
}

#[derive(Default)]
enum Generation {
    #[default]
    Idle,
    Running(SharedString),
    Ready(SharedString, Box<WallpaperPalettes>),
    Failed(SharedString),
}

impl Global for GeneratedTheme {}

/// The wallpaper the last generated theme came from, with both its palettes.
pub(crate) fn generated_palettes(cx: &App) -> Option<(SharedString, WallpaperPalettes)> {
    match &cx.try_global::<GeneratedTheme>()?.state {
        Generation::Ready(name, palettes) => Some((name.clone(), **palettes)),
        _ => None,
    }
}

const GENERATED_PREFIX: &str = "Wallpaper: ";

/// The theme name `apply_palette` gets for a wallpaper's palette.
pub(crate) fn generated_theme_name(wallpaper: &str) -> String {
    format!("{GENERATED_PREFIX}{wallpaper}")
}

/// The wallpaper a theme name made by [`generated_theme_name`] came from.
pub(crate) fn wallpaper_of_theme_name(name: &str) -> Option<&str> {
    name.strip_prefix(GENERATED_PREFIX)
}

struct WallpaperEntry {
    path: PathBuf,
    name: String,
    extension: String,
    /// Part of the thumbnail key, so a file overwritten in place re-renders.
    mtime: Option<SystemTime>,
    dimensions: Option<(u32, u32)>,
}

pub struct WallpaperModule {
    directory: PathBuf,
    entries: Vec<WallpaperEntry>,
    current: Option<PathBuf>,
    scanning: bool,
    matugen: bool,
    matugen_scheme: String,
}

impl WallpaperModule {
    fn new(config: &WallpaperConfig, cx: &mut Context<Self>) -> Self {
        let directory = expand_tilde(&config.directory);
        let scan_dir = directory.clone();
        cx.spawn(async move |this, cx| {
            let entries = cx
                .background_spawn(async move { scan_wallpapers(&scan_dir) })
                .await;
            this.update(cx, |this, cx| {
                this.entries = entries;
                this.scanning = false;
                cx.notify();
            })
            .ok();
        })
        .detach();

        cx.default_global::<GeneratedTheme>();
        cx.observe_global::<GeneratedTheme>(|_, cx| cx.notify())
            .detach();
        let wallpaper = AppState::wallpaper(cx);
        let current = wallpaper.get().current;
        watch(cx, wallpaper.subscribe(), |this, data, cx| {
            this.current = data.current;
            cx.notify();
        });

        Self {
            directory,
            entries: Vec::new(),
            current,
            scanning: true,
            matugen: config.matugen,
            matugen_scheme: config.matugen_scheme.clone(),
        }
    }

    fn generation(&self, cx: &App) -> String {
        if !self.matugen {
            return "off".into();
        }
        match &cx.global::<GeneratedTheme>().state {
            Generation::Idle => "none yet".into(),
            Generation::Running(name) => format!("generating from {name}"),
            Generation::Ready(name, _) => format!("from {name}"),
            Generation::Failed(err) => err.to_string(),
        }
    }

    fn actions(&self, entry: &WallpaperEntry, cx: &Context<Self>) -> ActionPanel {
        let (path, name) = (entry.path.clone(), SharedString::from(entry.name.clone()));
        let (theme_path, theme_name) = (path.clone(), name.clone());
        let location = entry.path.to_string_lossy().to_string();
        let mut panel = ActionPanel::new()
            .action(
                Action::listener("Set Wallpaper", cx, move |this, _, cx| {
                    AppState::wallpaper(cx).dispatch(WallpaperCommand::SetWallpaper(path.clone()));
                    if this.matugen {
                        generate_theme(
                            path.clone(),
                            name.clone(),
                            this.matugen_scheme.clone(),
                            false,
                            cx,
                        );
                    }
                    Outcome::Stay
                })
                .icon(IconName::Image),
            )
            .action(
                Action::open(location.clone())
                    .title("Open in Viewer")
                    .icon(IconName::ExternalLink),
            );
        if self.matugen {
            panel = panel.action(
                Action::listener("Theme from Wallpaper", cx, move |this, _, cx| {
                    generate_theme(
                        theme_path.clone(),
                        theme_name.clone(),
                        this.matugen_scheme.clone(),
                        true,
                        cx,
                    );
                    Outcome::Stay
                })
                .icon(IconName::Palette),
            );
        }
        panel.action(
            Action::copy(location)
                .title("Copy Path")
                .shortcut("ctrl-shift-c"),
        )
    }

    fn inspector(&self, ix: usize, lead: Lead, actions: &ActionPanel, cx: &App) -> Inspector {
        let Some(entry) = self.entries.get(ix) else {
            return Inspector::new("");
        };
        let monitors = AppState::compositor(cx).get().monitors;
        let screens = match monitors.len() {
            0 => "every screen".to_string(),
            _ => monitors
                .iter()
                .map(|monitor| monitor.name.clone())
                .collect::<Vec<_>>()
                .join(", "),
        };
        let current = self.current.as_deref() == Some(entry.path.as_path());
        let file_name = file_name(&entry.path);
        let mut inspector = Inspector::new(file_name)
            .hero(Hero::Image(lead))
            .subtitle(if current {
                format!("Set on {screens}")
            } else {
                "Not set".to_string()
            })
            .fact(
                "Size",
                entry
                    .dimensions
                    .map_or_else(|| "unknown".into(), |(w, h)| format!("{w} × {h}")),
            )
            .fact("Format", entry.extension.clone())
            .fact("Theme", self.generation(cx))
            .fact("Folder", tilde(&self.directory));
        if current {
            inspector = inspector.tag("current", ChipStyle::Accent);
        }
        let row = |ix: usize| {
            actions.get(ix).map(|action| {
                let mut row = RelatedRow::new(action.title.clone()).action(action.clone());
                if let Some(icon) = action.icon {
                    row = row.lead(icon);
                }
                if let Some(keys) = action.keys(ix) {
                    row = row.meta(Meta::text(keys));
                }
                row
            })
        };
        // Set, then the theme, then the viewer, as the design reads.
        inspector
            .related(Related::new("Actions").rows([row(0), row(2), row(1)].into_iter().flatten()))
    }
}

fn generate_theme(path: PathBuf, name: SharedString, scheme: String, apply: bool, cx: &mut App) {
    let global = cx.global_mut::<GeneratedTheme>();
    global.id += 1;
    global.state = Generation::Running(name.clone());
    let id = global.id;

    cx.spawn(async move |cx| {
        let result = cx
            .background_spawn(async move { Base16Palette::generate_from_wallpaper(&path, &scheme) })
            .await;
        cx.update(|cx| {
            if cx.global::<GeneratedTheme>().id != id {
                return;
            }
            let state = match result {
                Ok(palettes) => {
                    if apply {
                        let palette = if cx.theme().appearance.is_dark() {
                            palettes.dark
                        } else {
                            palettes.light
                        };
                        apply_palette(generated_theme_name(&name).into(), palette, cx);
                    }
                    Generation::Ready(name, Box::new(palettes))
                }
                Err(err) => {
                    tracing::warn!("Failed to generate matugen theme: {err}");
                    Generation::Failed(err.to_string().into())
                }
            };
            cx.global_mut::<GeneratedTheme>().state = state;
        });
    })
    .detach();
}

impl LauncherPage for WallpaperModule {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let dir = tilde(&self.directory);
        let empty = if self.scanning {
            EmptyView::new(format!("Scanning {dir}…"))
        } else {
            EmptyView::new(format!("No images in {dir}"))
        };
        let owner = cx.entity_id();
        let page = cx.weak_entity();
        let items = self.entries.iter().enumerate().map(|(ix, entry)| {
            let lead = Lead::Thumbnail {
                path: entry.path.clone(),
                mtime: entry.mtime,
                owner,
            };
            let actions = self.actions(entry, cx);
            let current = self.current.as_deref() == Some(entry.path.as_path());
            Item::new(
                entry.path.to_string_lossy().to_string(),
                file_name(&entry.path),
            )
            .keywords(entry.extension.clone())
            .icon(lead.clone())
            .meta(if current {
                Meta::text("current").accent()
            } else {
                Meta::default()
            })
            .inspect({
                let (page, actions) = (page.clone(), actions.clone());
                move |cx| {
                    page.upgrade().map_or_else(
                        || Inspector::new(""),
                        |page| page.read(cx).inspector(ix, lead.clone(), &actions, cx),
                    )
                }
            })
            .actions(actions)
        });
        List::new()
            .grid(true)
            .placeholder("Filter wallpapers…")
            .unit("image")
            .loading(self.scanning)
            .empty(empty)
            .section(Section::new("Wallpapers").items(items))
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Ok(home) = std::env::var("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(path)
}

fn tilde(path: &Path) -> String {
    let shown = path.to_string_lossy().to_string();
    match std::env::var("HOME") {
        Ok(home) if shown.starts_with(&home) => format!("~{}", &shown[home.len()..]),
        _ => shown,
    }
}

fn scan_wallpapers(dir: &Path) -> Vec<WallpaperEntry> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        tracing::warn!("Could not read wallpaper directory: {}", dir.display());
        return Vec::new();
    };

    let mut entries: Vec<WallpaperEntry> = read_dir
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?.to_lowercase();
            if !path.is_file() || !IMAGE_EXTENSIONS.contains(&extension.as_str()) {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_string();
            let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            let dimensions = image::image_dimensions(&path).ok();
            Some(WallpaperEntry {
                path,
                name,
                extension: extension.to_uppercase(),
                mtime,
                dimensions,
            })
        })
        .collect();

    entries.sort_by_cached_key(|entry| entry.name.to_lowercase());
    entries
}
