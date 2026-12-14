mod appearance;
mod registry;

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use gpui::{App, AppContext, Context, Hsla, SharedString};
use services::{
    Latest, LocalSlot, THEME_PROVIDERS, ThemeProvider, ThemeRepository, load_stylix_scheme,
};
use ui::patterns::theme_thumbnail;
use ui::{ActiveTheme, Base16Palette, Color, IconName, Level, Theme, builtin_schemes};

use self::registry::RegistryPage;
use crate::config::{Config, one_line};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Facet, Facets, Hero, Inspector, Item, Lead, List, Meta, Related,
    RelatedRow, Section,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::modules::wallpaper::{
    GeneratedTheme, generated_palettes, generated_theme_name, wallpaper_of_theme_name,
};
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page};
use crate::state::AppState;
use crate::status::{RegistryState, Status};

impl Module for ThemeModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "themes",
        name: "Themes",
        icon: IconName::GlyphRings,
        description: "Browse and apply themes",
        prefix: ";theme",
        aliases: &["~"],
        fallback: false,
        search: None,
        build: |_, cx| Page::new(cx.new(ThemeModule::new)),
        preview: None,
        keys: |c| c.themes.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.themes, |c| &mut c.themes),
    };
}

/// Where a scheme comes from; also the order of the filter chips.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    BuiltIn,
    Registry,
    Wallpaper,
    Stylix,
}

impl Source {
    const ALL: [Source; 4] = [
        Source::BuiltIn,
        Source::Registry,
        Source::Wallpaper,
        Source::Stylix,
    ];

    fn label(self) -> &'static str {
        match self {
            Source::BuiltIn => "Built-in",
            Source::Registry => "Tinted",
            Source::Wallpaper => "Wallpaper",
            Source::Stylix => "Stylix",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Source::BuiltIn => IconName::Layers,
            Source::Registry => IconName::Globe,
            Source::Wallpaper => IconName::Image,
            Source::Stylix => IconName::Sparkles,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Source(Source),
}

impl Filter {
    fn value(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Source(source) => source.label(),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Source(source) => source.label(),
        }
    }

    fn from_value(value: &str) -> Self {
        Source::ALL
            .into_iter()
            .find(|source| source.label() == value)
            .map_or(Filter::All, Filter::Source)
    }

    fn accepts(self, source: Source) -> bool {
        match self {
            Filter::All => true,
            Filter::Source(wanted) => wanted == source,
        }
    }
}

/// One applicable palette.
#[derive(Clone)]
struct Entry {
    /// The name the theme gets when applied.
    name: SharedString,
    /// Author, variant or origin: whatever tells it apart from its neighbours.
    detail: SharedString,
    source: Source,
    palette: Base16Palette,
}

impl Entry {
    /// What the row shows; wallpaper themes drop their `Wallpaper:` prefix
    /// because the source already says it.
    fn title(&self) -> SharedString {
        match wallpaper_of_theme_name(&self.name) {
            Some(wallpaper) => wallpaper.to_string().into(),
            None => self.name.clone(),
        }
    }
}

/// A provider as of the last load.
#[derive(Clone)]
struct Registry {
    provider: &'static ThemeProvider,
    cached: bool,
    schemes: usize,
    updated: Option<SystemTime>,
}

/// What the background load hands back.
struct Loaded {
    entries: Vec<Entry>,
    registries: Vec<Registry>,
}

pub struct ThemeModule {
    /// Everything on disk: built-in, registry and stylix schemes.
    loaded: Vec<Entry>,
    /// `loaded` plus the palettes generated from the wallpaper; item ids
    /// index into this.
    entries: Vec<Entry>,
    registries: Vec<Registry>,
    filter: Filter,
    /// Providers being cloned or pulled right now.
    fetching: HashSet<&'static str>,
    /// Why the last fetch of a provider failed, by provider id.
    fetch_errors: HashMap<&'static str, SharedString>,
    /// The disk scan in flight; only the newest lands.
    scan: Latest,
}

impl ThemeModule {
    fn new(cx: &mut Context<Self>) -> Self {
        cx.default_global::<GeneratedTheme>();
        cx.observe_global::<GeneratedTheme>(|this, cx| this.rebuild(cx))
            .detach();

        let mut module = Self {
            loaded: builtin_entries(),
            entries: Vec::new(),
            registries: THEME_PROVIDERS
                .iter()
                .map(|provider| Registry {
                    provider,
                    cached: false,
                    schemes: 0,
                    updated: None,
                })
                .collect(),
            filter: Filter::All,
            fetching: HashSet::new(),
            fetch_errors: HashMap::new(),
            scan: Latest::new(),
        };
        module.rebuild(cx);
        module.reload(cx);
        module
    }

    /// Recombine the disk schemes with the wallpaper palettes.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.entries = self.loaded.clone();
        if let Some((wallpaper, palettes)) = generated_palettes(cx) {
            let name: SharedString = generated_theme_name(&wallpaper).into();
            for (variant, palette) in [("Dark", palettes.dark), ("Light", palettes.light)] {
                self.entries.push(Entry {
                    name: name.clone(),
                    detail: format!("Generated by matugen · {variant}").into(),
                    source: Source::Wallpaper,
                    palette,
                });
            }
        }
        cx.notify();
    }

    fn reload(&self, cx: &mut Context<Self>) {
        Content::load(cx, &self.scan, async { load() }, |this, loaded, cx| {
            this.loaded = loaded.entries;
            this.registries = loaded.registries;
            this.rebuild(cx);
        });
    }

    fn fetch(&mut self, provider: &'static ThemeProvider, cx: &mut Context<Self>) {
        if !self.fetching.insert(provider.id) {
            return;
        }
        self.fetch_errors.remove(provider.id);
        cx.notify();
        // `fetching` already refuses a second fetch of one provider.
        Content::load_once(
            cx,
            async move {
                match ThemeRepository::new(provider).fetch_and_cache() {
                    Ok(schemes) => {
                        tracing::info!("Fetched {} schemes from {}", schemes.len(), provider.name);
                        None
                    }
                    Err(err) => {
                        tracing::error!("Failed to fetch from {}: {err}", provider.name);
                        Some(first_line(&err.to_string()).to_string())
                    }
                }
            },
            move |this, error, cx| {
                this.fetching.remove(provider.id);
                if let Some(error) = error {
                    this.fetch_errors.insert(provider.id, error.into());
                }
                this.reload(cx);
            },
        );
    }

    fn count(&self, source: Source) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.source == source)
            .count()
    }

    /// The chips on offer: stylix only appears once a palette exists, the
    /// rest always, so their empty states can say how to fill them.
    fn filters(&self) -> Vec<Filter> {
        let mut filters = vec![Filter::All];
        filters.extend(
            Source::ALL
                .into_iter()
                .filter(|source| *source != Source::Stylix || self.count(*source) > 0)
                .map(Filter::Source),
        );
        filters
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        cx.notify();
    }

    /// Opens the registries page.
    fn registry_action(&self, cx: &Context<Self>) -> Action {
        let module = cx.weak_entity();
        Action::new("Manage Registries", move |_, cx| match module.upgrade() {
            Some(module) => Outcome::push(cx.new(|cx| RegistryPage::new(module, cx))),
            None => Outcome::Stay,
        })
        .icon(Source::Registry.icon())
    }

    /// Every registry at once, for the row that opens their page.
    fn registry_state(&self) -> RegistryState {
        RegistryState::new(
            !self.fetching.is_empty(),
            self.fetch_errors.values().next(),
            self.registries.iter().any(|registry| registry.cached),
        )
    }
}

fn load() -> Loaded {
    let mut entries = builtin_entries();
    let mut registries = Vec::new();

    for provider in THEME_PROVIDERS {
        let repo = ThemeRepository::new(provider);
        let before = entries.len();
        for b16 in repo.load_cached() {
            let Ok(palette) = hex_palette(&b16.palette) else {
                continue;
            };
            let detail = if b16.author.is_empty() {
                provider.repo.to_string()
            } else {
                b16.author
            };
            entries.push(Entry {
                name: b16.name.into(),
                detail: detail.into(),
                source: Source::Registry,
                palette,
            });
        }
        registries.push(Registry {
            provider,
            cached: repo.is_cached(),
            schemes: entries.len() - before,
            updated: repo.last_updated(),
        });
    }

    if let Some(b16) = load_stylix_scheme()
        && let Ok(palette) = hex_palette(&b16.palette)
    {
        let detail = if b16.author.is_empty() {
            "/etc/stylix".to_string()
        } else {
            format!("{} · /etc/stylix", b16.author)
        };
        entries.push(Entry {
            name: b16.name.into(),
            detail: detail.into(),
            source: Source::Stylix,
            palette,
        });
    }

    Loaded {
        entries,
        registries,
    }
}

fn builtin_entries() -> Vec<Entry> {
    builtin_schemes()
        .into_iter()
        .map(|scheme| Entry {
            name: scheme.name,
            detail: "Ships with the shell".into(),
            source: Source::BuiltIn,
            palette: scheme.palette,
        })
        .collect()
}

fn hex_palette(p: &services::Base16Palette) -> Result<Base16Palette, ()> {
    Base16Palette::from_hex(&[
        &p.base00, &p.base01, &p.base02, &p.base03, &p.base04, &p.base05, &p.base06, &p.base07,
        &p.base08, &p.base09, &p.base0a, &p.base0b, &p.base0c, &p.base0d, &p.base0e, &p.base0f,
    ])
    .map_err(drop)
}

/// Make `palette` the theme and save it to `theme.toml`, keeping the user's
/// font size, radius scale, opacity and token overrides.
pub(crate) fn apply_palette(name: SharedString, palette: Base16Palette, cx: &mut App) {
    let mut theme = cx.theme().clone();
    theme.set_palette(name, palette);
    apply_theme(theme, cx);
}

/// Save `theme` to `theme.toml` and install it; `false`, and a sticky
/// notification, when the file could not be written. Written in place, not
/// detached: one small file, and the next edit must start from this theme.
pub(crate) fn apply_theme(theme: Theme, cx: &mut App) -> bool {
    match Config::save_theme_value(&theme) {
        Ok(()) => {
            Theme::set(theme, cx);
            AppState::notification(cx).clear_local(LocalSlot::ThemeError);
            true
        }
        Err(err) => {
            tracing::warn!("Failed to write theme.toml: {err:#}");
            AppState::notification(cx).post_local(
                LocalSlot::ThemeError,
                "theme.toml was not written".into(),
                one_line(&err),
            );
            false
        }
    }
}

pub(crate) fn palette_is_active(palette: &Base16Palette, theme: &Theme) -> bool {
    let p = &theme.palette;
    [
        (palette.base00, p.base00),
        (palette.base05, p.base05),
        (palette.base08, p.base08),
        (palette.base0a, p.base0a),
        (palette.base0d, p.base0d),
    ]
    .into_iter()
    .all(|(a, b)| colors_match(a, b))
}

fn colors_match(a: Hsla, b: Hsla) -> bool {
    (a.h - b.h).abs() < 0.01 && (a.s - b.s).abs() < 0.01 && (a.l - b.l).abs() < 0.01
}

impl LauncherPage for ThemeModule {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let facets = Facets::new(self.filter.value(), cx, |this: &mut Self, value, _, cx| {
            this.set_filter(Filter::from_value(&value), cx);
        })
        .items(self.filters().into_iter().map(|filter| {
            let count = match filter {
                Filter::All => self.entries.len(),
                Filter::Source(source) => self.count(source),
            };
            Facet::new(filter.value(), filter.label(), count)
        }));

        let mut list = List::new()
            .grid(true)
            .placeholder("Filter themes…")
            .unit("theme")
            .facets(facets)
            .empty(self.empty_view())
            .inspector(self.empty_inspector(cx));
        let more = self.more(cx);
        for source in Source::ALL.into_iter().filter(|s| self.filter.accepts(*s)) {
            let items: Vec<Item> = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.source == source)
                .map(|(ix, entry)| self.item(ix, entry, &more, cx))
                .collect();
            if !items.is_empty() {
                list = list.section(Section::new(source.label()).items(items));
            }
        }
        list
    }
}

fn inspector(entry: &Entry, more: Related, cx: &App) -> Inspector {
    let theme = cx.theme();
    let palette = entry.palette;
    let variant = if palette.appearance().is_dark() {
        "dark"
    } else {
        "light"
    };
    let inspector = Inspector::new(entry.title())
        .hero(Hero::Theme(palette))
        .subtitle(format!("{} · {}", entry.source.label(), entry.detail))
        .fact("Source", entry.source.label().to_lowercase())
        .fact("Variant", variant)
        .fact("Colours", "16")
        .fact(
            "Font size",
            format!("{:.0} px", f32::from(theme.font_size())),
        )
        .related(more);
    if palette_is_active(&palette, theme) {
        inspector.tag("Active", Level::Accent)
    } else {
        inspector
    }
}

impl ThemeModule {
    fn item(&self, ix: usize, entry: &Entry, more: &Related, cx: &Context<Self>) -> Item {
        let actions = ActionPanel::new()
            .action(
                Action::listener("Apply", cx, move |this, _, cx| {
                    if let Some(entry) = this.entries.get(ix) {
                        apply_palette(entry.name.clone(), entry.palette, cx);
                    }
                    Outcome::Stay
                })
                .icon(IconName::Check),
            )
            .action(Action::copy(entry.name.clone()).title("Copy Name"))
            .action(self.registry_action(cx).shortcut("ctrl-o"));
        let active = palette_is_active(&entry.palette, cx.theme());
        let palette = entry.palette;
        let (shown, more) = (entry.clone(), more.clone());

        Item::new(ix.to_string(), entry.title())
            .keywords(format!("{} {}", entry.source.label(), entry.detail))
            .icon(Lead::picture(move |_, _| theme_thumbnail(&palette)))
            .meta(if active {
                Meta::text("Active").accent()
            } else {
                Meta::default()
            })
            .inspect(move |cx| inspector(&shown, more.clone(), cx))
            .actions(actions)
    }

    fn more(&self, cx: &Context<Self>) -> Related {
        let registries = self.registry_state();
        Related::new("More")
            .row(
                RelatedRow::new("Appearance")
                    .lead(IconName::Sliders)
                    .meta(Meta::text(appearance::summary(cx.theme())))
                    .action(
                        Action::new("Appearance", |_, cx| {
                            Outcome::push(cx.new(|_| appearance::AppearancePage))
                        })
                        .icon(IconName::Sliders),
                    ),
            )
            .row(
                RelatedRow::new("Registries")
                    .lead(IconName::Download)
                    .meta(Meta::text(registries.label()).dot(Color::Level(registries.level())))
                    .action(self.registry_action(cx)),
            )
    }

    fn empty_inspector(&self, cx: &Context<Self>) -> Inspector {
        let empty = self.empty_view();
        let mut inspector = Inspector::new(empty.title).related(self.more(cx));
        if let Some(description) = empty.description {
            inspector = inspector.subtitle(description);
        }
        inspector
    }

    fn empty_view(&self) -> EmptyView {
        let registry = self.registries.first();
        match self.filter {
            Filter::Source(Source::Registry) if registry.is_some_and(|r| !r.cached) => {
                EmptyView::new("No registry schemes yet")
                    .description("Download themes to fill this facet")
            }
            Filter::Source(Source::Wallpaper) if self.count(Source::Wallpaper) == 0 => {
                EmptyView::new("No wallpaper themes")
                    .description("Apply a wallpaper with matugen enabled to generate one")
            }
            _ => EmptyView::new("No themes match"),
        }
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or(text).trim()
}
