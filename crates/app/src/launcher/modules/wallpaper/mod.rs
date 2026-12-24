mod config;
pub use config::WallpaperConfig;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gpui::{App, AppContext, Context, Global, SharedString};
use services::{Latest, ManagedService, ServiceStatus, WallpaperCommand, WallpaperData, files};
use ui::{ActiveTheme, Base16Palette, IconName, Level, WallpaperPalettes};

use crate::config::ActiveConfig;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows_in,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::modules::theme::apply_palette;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page};
use crate::state::{AppState, Watched, watch};
use crate::status::Status;

pub(crate) const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp"];

/// Levels of folders searched below the wallpaper folder.
const SCAN_DEPTH: usize = 4;

impl Module for WallpaperModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "wallpaper",
        name: "Wallpaper",
        icon: IconName::GlyphEllipse,
        description: "Browse and set wallpapers",
        prefix: ";wall",
        aliases: &[";wp"],
        fallback: false,
        search: None,
        build: |_, cx| Page::new(cx.new(WallpaperModule::new)),
        preview: None,
        keys: |c| (&c.wallpaper.prefix, &c.wallpaper.aliases),
        settings: |d| Field::nested(d.id, d.name, |c| &c.wallpaper, |c| &mut c.wallpaper),
    };
}

/// The theme generated from the last applied wallpaper. A global, so it
/// outlives the launcher window.
#[derive(Default)]
pub(crate) struct GeneratedTheme {
    state: Generation,
    /// Renewed per wallpaper, so a slower earlier run can't land last.
    latest: Latest,
}

#[derive(Default)]
pub(crate) enum Generation {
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
    wallpaper: Watched<WallpaperData>,
    status: ServiceStatus,
    scanning: bool,
    matugen: bool,
    matugen_scheme: String,
}

impl WallpaperModule {
    fn new(cx: &mut Context<Self>) -> Self {
        let config = cx.config().launcher.modules.wallpaper.clone();
        let directory = ui::expand_home(&config.directory);
        let scan_dir = directory.clone();
        Content::load_once(
            cx,
            async move { scan_wallpapers(&scan_dir) },
            |this, entries, cx| {
                this.entries = entries;
                this.scanning = false;
                cx.notify();
            },
        );

        let service = AppState::wallpaper(cx);
        let (status, status_signal) = (service.status(), service.status_signal());
        watch(cx, status_signal, |this, status, cx| {
            this.status = status;
            cx.notify();
        });

        cx.default_global::<GeneratedTheme>();
        cx.observe_global::<GeneratedTheme>(|_, cx| cx.notify())
            .detach();

        Self {
            directory,
            entries: Vec::new(),
            wallpaper: Watched::new(cx, AppState::wallpaper, |this| &mut this.wallpaper),
            status,
            scanning: true,
            matugen: config.matugen,
            matugen_scheme: config.matugen_scheme.clone(),
        }
    }

    /// Why no wallpaper can be set, if so.
    fn problem(&self) -> Option<SharedString> {
        match &self.status {
            ServiceStatus::Error(message) => Some(
                message
                    .clone()
                    .map_or_else(|| "The wallpaper service failed".into(), SharedString::from),
            ),
            ServiceStatus::Stopped | ServiceStatus::Unavailable => {
                Some("The wallpaper service is off".into())
            }
            ServiceStatus::Active | ServiceStatus::Initializing => None,
        }
    }

    /// The folders between the wallpaper folder and the image.
    fn subfolder(&self, entry: &WallpaperEntry) -> String {
        entry
            .path
            .strip_prefix(&self.directory)
            .ok()
            .and_then(Path::parent)
            .map(|folder| folder.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    fn generation(&self, cx: &App) -> SharedString {
        if !self.matugen {
            return "off".into();
        }
        cx.global::<GeneratedTheme>().state.label()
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
        let current = self.wallpaper.current.as_deref() == Some(entry.path.as_path());
        let file_name = file_name(&entry.path);
        let mut inspector = Inspector::new(file_name)
            .hero(Hero::Image(lead))
            .subtitle(match (current, self.problem()) {
                (true, _) => format!("Set on {screens}").into(),
                (false, Some(problem)) => problem,
                (false, None) => "Not set".into(),
            })
            .fact(
                "Size",
                entry
                    .dimensions
                    .map_or_else(|| "unknown".into(), |(w, h)| format!("{w} × {h}")),
            )
            .fact("Format", entry.extension.clone())
            .fact("Theme", self.generation(cx))
            .fact("Folder", entry.path.parent().map(tilde).unwrap_or_default());
        if current {
            inspector = inspector.tag("current", Level::Accent);
        } else if self.problem().is_some() {
            inspector = inspector.tag(self.status.label(), self.status.level());
        }
        // Set, then the theme, then the viewer, as the design reads.
        inspector.related(action_rows_in(actions, [0, 2, 1]))
    }
}

/// One blocking matugen run. `--dry-run` skips the user's templates, hooks and
/// wallpaper setter; the null stdin stops it prompting for a color.
fn run_matugen(path: &Path, scheme: &str) -> anyhow::Result<WallpaperPalettes> {
    let path = path.to_string_lossy();
    let args = [
        "image",
        &path,
        "--dry-run",
        "--type",
        scheme,
        "--base16-backend",
        "wal",
        "--source-color-index",
        "0",
        "--json",
        "hex",
    ];
    let output = services::process::output("matugen", &args).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => anyhow::anyhow!("matugen is not installed"),
        _ => anyhow::anyhow!("Failed to run matugen: {e}"),
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        anyhow::bail!("Matugen failed: {first}");
    }
    Base16Palette::from_matugen_json(&output.stdout)
}

fn generate_theme(path: PathBuf, name: SharedString, scheme: String, apply: bool, cx: &mut App) {
    let global = cx.global_mut::<GeneratedTheme>();
    global.state = Generation::Running(name.clone());
    let latest = global.latest.clone();

    let work = cx.background_spawn(async move { run_matugen(&path, &scheme) });
    crate::task::spawn_latest(cx, &latest, work, move |result, cx| {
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
            let current = self.wallpaper.current.as_deref() == Some(entry.path.as_path());
            Item::new(
                entry.path.to_string_lossy().to_string(),
                file_name(&entry.path),
            )
            .keywords(format!("{} {}", entry.extension, self.subfolder(entry)))
            .icon(lead.clone())
            .meta(Meta::chosen(current, "current"))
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

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// `path` for display, with `~` for the home folder.
pub(crate) fn tilde(path: &Path) -> String {
    let home = files::home();
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => files::shown(Path::new("~").join(rest)),
        None => files::shown(path),
    }
}

/// Every image in `dir` and in its folders, by name.
fn scan_wallpapers(dir: &Path) -> Vec<WallpaperEntry> {
    let mut entries = Vec::new();
    scan_folder(dir, SCAN_DEPTH, &mut HashSet::new(), &mut entries);
    entries.sort_by_cached_key(|entry| entry.name.to_lowercase());
    entries
}

/// `visited` holds the real path of each folder: a symlink can lead to one twice.
fn scan_folder(
    dir: &Path,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
    entries: &mut Vec<WallpaperEntry>,
) {
    if let Ok(real) = dir.canonicalize()
        && !visited.insert(real)
    {
        return;
    }
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        tracing::warn!("Could not read wallpaper directory: {}", dir.display());
        return;
    };
    for path in read_dir.flatten().map(|entry| entry.path()) {
        if !path.is_dir() {
            entries.extend(wallpaper_entry(path));
        } else if depth > 0 && !file_name(&path).starts_with('.') {
            scan_folder(&path, depth - 1, visited, entries);
        }
    }
}

fn wallpaper_entry(path: PathBuf) -> Option<WallpaperEntry> {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scan_finds_nested_images_down_to_its_depth() {
        let root = std::env::temp_dir().join(format!("gpuishell-walls-{}", std::process::id()));
        let deepest = (0..SCAN_DEPTH).fold(root.clone(), |dir, n| dir.join(n.to_string()));
        let too_deep = deepest.join("deeper");
        let hidden = root.join(".git");
        for (dir, file) in [
            (&root, "b.png"),
            (&root, "notes.txt"),
            (&deepest, "A.JPG"),
            (&too_deep, "c.png"),
            (&hidden, "d.png"),
        ] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(file), []).unwrap();
        }
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();

        let found: Vec<_> = scan_wallpapers(&root)
            .into_iter()
            .map(|entry| entry.path)
            .collect();

        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, [deepest.join("A.JPG"), root.join("b.png")]);
    }
}
