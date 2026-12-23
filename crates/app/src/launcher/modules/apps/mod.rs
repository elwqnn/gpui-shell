//! Applications module for searching and launching desktop applications.

use std::collections::HashMap;
use std::time::SystemTime;

use gpui::{App, AppContext, Context};
use services::{Application, CompositorCommand, Target, Window as CompositorWindow};
use ui::{IconName, format};

use crate::config::State;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::matcher::USED_BONUS;
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, ModuleMeta, Page, Search};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphQuatrefoil;
pub const RECENT: usize = 5;
const TRY: usize = 2;

impl Module for AppsModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "apps",
        name: "Applications",
        icon: GLYPH,
        description: "Search and launch applications",
        prefix: "@",
        aliases: &[],
        fallback: false,
        search: Some(Search {
            position: 0,
            rows: 5,
        }),
        build: |_, cx| Page::new(cx.new(AppsModule::new)),
        preview: Some(preview),
        keys: |c| c.apps.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.apps, |c| &mut c.apps),
    };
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
    Section::new("Applications").items(apps.iter().map(|app| {
        let (at, bonus) = launched.get(app.desktop_id().as_str()).copied().unzip();
        item(app, at).bonus(bonus.unwrap_or_default())
    }))
}

fn item(app: &Application, launched: Option<SystemTime>) -> Item {
    let shown = app.clone();
    let item = Item::recent(id(app), app.name.clone(), app_lead(app, GLYPH), launched)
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
            let at = launched.get(app.desktop_id().as_str()).map(|(at, _)| *at);
            let mut item = item(app, at);
            item.subtitle = None;
            item
        })
        .collect()
}

fn recent(count: usize, cx: &App) -> Vec<Application> {
    let apps = AppState::applications(cx).all();
    State::launches(cx)
        .iter()
        .filter_map(|launch| apps.iter().find(|app| app.desktop_id() == launch.id()))
        .take(count)
        .cloned()
        .collect()
}

/// The most recent launch of each desktop file id, and its rank bonus: the
/// last app gets all of it, any other used app at least 1.
fn launch_times(cx: &App) -> HashMap<&str, (SystemTime, u32)> {
    let mut times = HashMap::new();
    for (launch, place) in State::launches(cx).iter().zip(0..) {
        let bonus = USED_BONUS.saturating_sub(place).max(1);
        times
            .entry(launch.id())
            .or_insert_with(|| (launch.time(), bonus));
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
    inspector = inspector.hero(Hero::Strip(
        recent.iter().map(|app| app_lead(app, GLYPH)).collect(),
    ));
    let tries = recent.iter().take(TRY).map(|app| {
        let word: String = app
            .name
            .to_lowercase()
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .take(4)
            .collect();
        RelatedRow::new(format!("{} {word}", meta.prefix))
            .lead(Lead::glyph(GLYPH))
            .meta(Meta::text(app.name.clone()))
            .action(Action::new("Search", move |_, _| {
                Outcome::open::<AppsModule>(word.clone())
            }))
    });
    inspector.related(Related::new("Try").rows(tries))
}

fn id(app: &Application) -> String {
    app.desktop_file.to_string_lossy().to_string()
}

fn launched(app: &Application, cx: &App) -> Option<SystemTime> {
    let id = app.desktop_id();
    State::launches(cx)
        .iter()
        .find(|launch| launch.id() == id)
        .map(|launch| launch.time())
}

fn open(app: &Application) -> Action {
    let target = Target::Desktop(app.desktop_file.clone());
    Action::new("Open", move |_, cx| {
        crate::state::launch(target.clone(), cx);
        Outcome::Close
    })
    .icon(IconName::ExternalLink)
}

/// The app's icon, else `glyph`.
pub(crate) fn app_lead(app: &Application, glyph: IconName) -> Lead {
    match &app.icon_path {
        Some(path) => Lead::Image(path.clone().into()),
        None => Lead::glyph(glyph),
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
    RelatedRow::new(window.title.clone())
        .lead(app_lead(app, GLYPH))
        .meta(Meta::text(format!("ws {}", window.workspace_id)))
        .action(focus_window(window))
}

pub(crate) fn focus_window(window: &CompositorWindow) -> Action {
    let window = window.clone();
    Action::new("Focus Window", move |_, cx| {
        crate::state::focus_or_launch(Some(&window), None, cx);
        Outcome::Close
    })
    .icon(IconName::Maximize)
}

/// The actions of a window's row: focus it, or close it and stay.
pub(crate) fn window_actions(window: &CompositorWindow) -> ActionPanel {
    let id = window.id.clone();
    ActionPanel::new().action(focus_window(window)).action(
        Action::new("Close Window", move |_, cx| {
            AppState::compositor(cx).dispatch(CompositorCommand::CloseWindow(id.clone()));
            Outcome::Stay
        })
        .icon(IconName::Close),
    )
}

fn similar_row(app: &Application, cx: &App) -> RelatedRow {
    RelatedRow::new(app.name.clone())
        .lead(app_lead(app, GLYPH))
        .meta(Meta::since(launched(app, cx)))
        .action(open(app))
}

fn inspector(app: &Application, cx: &App, all: bool) -> Inspector {
    let windows = AppState::compositor(cx).get().windows;
    let open = windows_of(app, &windows);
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
        .hero(Hero::App(app_lead(app, GLYPH)))
        .fact("Command", command(app))
        .fact("Desktop file", app.desktop_id());
    if all {
        inspector = inspector
            .fact("Categories", categories)
            .fact("Location", location);
    }
    inspector = inspector
        .fact(
            "Launched",
            launched(app, cx).map_or_else(|| "never".to_string(), format::relative_ago),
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
                .icon(app_lead(app, GLYPH))
                .meta(Meta::text(format!("ws {}", window.workspace_id)))
                .actions(window_actions(window))
                .inspector(inspector.clone())
        });
        List::new()
            .placeholder("Search…")
            .unit("item")
            .section(Section::new("Actions").items(action_items))
            .section(Section::new("Windows").items(window_items))
    }
}
