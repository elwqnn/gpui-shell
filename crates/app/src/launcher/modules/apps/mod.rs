//! Applications module for searching and launching desktop applications.

pub mod config;

use std::collections::HashMap;
use std::time::SystemTime;

use gpui::{App, AppContext, Context};
use services::{Application, CompositorCommand, Window as CompositorWindow};
use ui::IconName;

use self::config::AppsConfig;
use crate::config::State;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section, age, age_ago,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphQuatrefoil;
pub const RECENT: usize = 5;
const TRY: usize = 2;

pub fn descriptor(config: &AppsConfig) -> ModuleDescriptor {
    ModuleDescriptor::new(
        ModuleMeta {
            id: "apps",
            prefix: config.prefix.clone().into(),
            aliases: config.aliases.clone(),
            name: "Applications",
            icon: GLYPH,
            description: "Search and launch applications",
        },
        AppsModule::new,
    )
    .preview(preview)
}

pub struct AppsModule;

impl AppsModule {
    fn new(cx: &mut Context<Self>) -> Self {
        watch_windows(cx);
        Self
    }
}

fn watch_windows<V: 'static>(cx: &mut Context<V>) {
    let compositor = AppState::compositor(cx).subscribe();
    watch(cx, compositor, |_, _, cx| cx.notify());
}

impl LauncherPage for AppsModule {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        List::new()
            .placeholder("Search applications…")
            .unit("app")
            .section(all(cx))
    }

    fn search(&mut self, _query: &str, cx: &mut Context<Self>) -> Option<Section> {
        Some(all(cx))
    }
}

fn all(cx: &App) -> Section {
    let launched = launch_times(cx);
    let apps = AppState::applications(cx).all();
    Section::new("Applications").items(
        apps.iter()
            .map(|app| item(app, launched.get(desktop_id(app).as_str()).copied())),
    )
}

fn item(app: &Application, launched: Option<SystemTime>) -> Item {
    let shown = app.clone();
    let item = Item::new(id(app), app.name.clone())
        .icon(lead(app))
        .meta(launched.map_or_else(Meta::default, |at| Meta::text(age(at))))
        .actions(actions(app))
        .inspect(move |cx| inspector(&shown, cx, false));
    match &app.description {
        Some(description) => item.subtitle(description.clone()),
        None => item,
    }
}

/// The RECENT rows of the home: no description, as the design draws them.
pub fn recent_items(count: usize, cx: &App) -> Vec<Item> {
    let launched = launch_times(cx);
    recent(count, cx)
        .iter()
        .map(|app| {
            let mut item = item(app, launched.get(desktop_id(app).as_str()).copied());
            item.subtitle = None;
            item
        })
        .collect()
}

fn recent(count: usize, cx: &App) -> Vec<Application> {
    let apps = AppState::applications(cx).all();
    State::launches(cx)
        .iter()
        .filter_map(|launch| apps.iter().find(|app| desktop_id(app) == launch.id()))
        .take(count)
        .cloned()
        .collect()
}

/// The most recent launch of each desktop file id.
fn launch_times(cx: &App) -> HashMap<&str, SystemTime> {
    let mut times = HashMap::new();
    for launch in State::launches(cx) {
        times.entry(launch.id()).or_insert_with(|| launch.time());
    }
    times
}

fn preview(meta: &ModuleMeta, cx: &App) -> Inspector {
    let recent = recent(RECENT, cx);
    let mut inspector = meta
        .inspector()
        .fact(
            "Installed",
            format!("{} apps", AppState::applications(cx).all().len()),
        )
        .fact("In search", "first group")
        .fact("Recent", format!("{} apps", recent.len()));
    if recent.is_empty() {
        return inspector;
    }
    inspector = inspector.hero(Hero::Strip(recent.iter().map(lead).collect()));
    let tries = recent.iter().take(TRY).map(|app| {
        let word: String = app
            .name
            .to_lowercase()
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .take(4)
            .collect();
        let query = format!("{} {word}", meta.prefix);
        RelatedRow::new(query.clone())
            .lead(Lead::glyph(GLYPH))
            .meta(Meta::text(app.name.clone()))
            .action(Action::new("Search", move |_, _| {
                Outcome::SetQuery(query.clone())
            }))
    });
    inspector.related(Related::new("Try").rows(tries))
}

fn id(app: &Application) -> String {
    app.desktop_file.to_string_lossy().to_string()
}

fn desktop_id(app: &Application) -> String {
    app.desktop_file
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn launched(app: &Application, cx: &App) -> Option<SystemTime> {
    let id = desktop_id(app);
    State::launches(cx)
        .iter()
        .find(|launch| launch.id() == id)
        .map(|launch| launch.time())
}

fn open(app: &Application) -> Action {
    let launch = app.clone();
    Action::new("Open", move |_, cx| {
        launch.launch();
        State::record_launch(&desktop_id(&launch), cx);
        Outcome::Close
    })
    .icon(IconName::ExternalLink)
}

fn lead(app: &Application) -> Lead {
    match &app.icon_path {
        Some(path) => Lead::Image(path.clone().into()),
        None => Lead::glyph(GLYPH),
    }
}

fn command(app: &Application) -> String {
    app.exec
        .split_whitespace()
        .filter(|part| !part.starts_with('%'))
        .collect::<Vec<_>>()
        .join(" ")
}

fn windows_of<'a>(app: &Application, windows: &'a [CompositorWindow]) -> Vec<&'a CompositorWindow> {
    let apps = std::slice::from_ref(app);
    windows
        .iter()
        .filter(|window| services::applications::match_app_id(apps, &window.app_id).is_some())
        .collect()
}

fn window_row(app: &Application, window: &CompositorWindow) -> RelatedRow {
    let id = window.id.clone();
    RelatedRow::new(window.title.clone())
        .lead(lead(app))
        .meta(Meta::text(format!("ws {}", window.workspace_id)))
        .action(focus_window(id))
}

fn focus_window(id: String) -> Action {
    Action::new("Focus Window", move |_, cx| {
        AppState::compositor(cx).dispatch(CompositorCommand::FocusWindow(id.clone()));
        Outcome::Close
    })
    .icon(IconName::Maximize)
}

fn similar_row(app: &Application, cx: &App) -> RelatedRow {
    RelatedRow::new(app.name.clone())
        .lead(lead(app))
        .meta(launched(app, cx).map_or_else(Meta::default, |at| Meta::text(age(at))))
        .action(open(app))
}

fn inspector(app: &Application, cx: &App, all: bool) -> Inspector {
    let windows = AppState::compositor(cx).get().windows;
    let open = windows_of(app, &windows);
    let file = app
        .desktop_file
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let location = app
        .desktop_file
        .parent()
        .map(|dir| dir.to_string_lossy().to_string())
        .unwrap_or_default();
    let categories = if app.categories.is_empty() {
        "none".to_string()
    } else {
        app.categories.join(", ")
    };
    let mut inspector = Inspector::new(app.name.clone())
        .hero(Hero::App(lead(app)))
        .fact("Command", command(app))
        .fact("Desktop file", file);
    if all {
        inspector = inspector
            .fact("Categories", categories)
            .fact("Location", location);
    }
    inspector = inspector
        .fact(
            "Launched",
            launched(app, cx).map_or_else(|| "never".to_string(), age_ago),
        )
        .fact("Windows", format!("{} open", open.len()));
    if let Some(description) = &app.description {
        inspector = inspector.subtitle(description.clone());
    }
    if !all && !open.is_empty() {
        inspector = inspector.related(
            Related::new("Windows").rows(open.iter().map(|window| window_row(app, window))),
        );
    }
    if let Some(category) = app.categories.first() {
        let similar: Vec<RelatedRow> = AppState::applications(cx)
            .all()
            .iter()
            .filter(|other| other.desktop_file != app.desktop_file)
            .filter(|other| other.categories.first() == Some(category))
            .take(3)
            .map(|other| similar_row(other, cx))
            .collect();
        if !similar.is_empty() {
            inspector = inspector.related(Related::new("Similar").rows(similar));
        }
    }
    inspector
}

fn actions(app: &Application) -> ActionPanel {
    let shown = app.clone();
    base_actions(app)
        .action(
            Action::new("Show Details", move |_, cx| {
                let app = shown.clone();
                Outcome::push(cx.new(|cx| AppPage::new(app, cx)))
            })
            .icon(IconName::Info)
            .shortcut("ctrl-i"),
        )
        .section("Copy", copy_actions(app))
}

fn base_actions(app: &Application) -> ActionPanel {
    ActionPanel::new().action(open(app))
}

fn copy_actions(app: &Application) -> [Action; 2] {
    [
        Action::copy(command(app))
            .title("Copy Command")
            .shortcut("ctrl-shift-c"),
        Action::copy(app.desktop_file.to_string_lossy().to_string())
            .title("Copy Desktop File Path"),
    ]
}

pub struct AppPage {
    app: Application,
}

impl AppPage {
    fn new(app: Application, cx: &mut Context<Self>) -> Self {
        watch_windows(cx);
        Self { app }
    }
}

impl LauncherPage for AppPage {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let app = &self.app;
        let windows = AppState::compositor(cx).get().windows;
        let inspector = inspector(app, cx, true);
        let actions: Vec<Action> = base_actions(app)
            .iter()
            .cloned()
            .chain(copy_actions(app))
            .collect();
        let action_items = actions.iter().enumerate().map(|(ix, action)| {
            let mut panel = ActionPanel::new().action(action.clone());
            for (other, rest) in actions.iter().enumerate() {
                if other != ix {
                    panel = panel.action(rest.clone());
                }
            }
            let keys = action.menu_keys(ix);
            Item::new(format!("action:{ix}"), action.title.clone())
                .icon(action.icon.map(Lead::from).unwrap_or_default())
                .meta(keys.map(Meta::text).unwrap_or_default())
                .actions(panel)
                .inspector(inspector.clone())
        });
        let window_items = windows_of(app, &windows).into_iter().map(|window| {
            Item::new(format!("window:{}", window.id), window.title.clone())
                .icon(lead(app))
                .meta(Meta::text(format!("ws {}", window.workspace_id)))
                .action(focus_window(window.id.clone()))
                .inspector(inspector.clone())
        });
        List::new()
            .placeholder("Search…")
            .unit("item")
            .section(Section::new("Actions").items(action_items))
            .section(Section::new("Windows").items(window_items))
    }
}
