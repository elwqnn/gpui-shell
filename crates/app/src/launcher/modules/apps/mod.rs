//! Applications module for searching and launching desktop applications.

pub mod config;

use gpui::{App, AppContext, Context};
use services::{Application, CompositorCommand, Window as CompositorWindow};
use ui::IconName;

use self::config::AppsConfig;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphQuatrefoil;

pub fn descriptor(config: &AppsConfig) -> ModuleDescriptor {
    ModuleDescriptor::new(
        ModuleMeta {
            id: "apps",
            prefix: config.prefix.clone().into(),
            name: "Applications",
            icon: GLYPH,
            description: "Search and launch applications",
            default: true,
            in_help: true,
        },
        AppsModule::new,
    )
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
        let apps = AppState::applications(cx).all();
        List::new()
            .placeholder("Search applications…")
            .unit("app")
            .section(Section::new("Applications").items(apps.iter().map(|app| {
                let shown = app.clone();
                let item = Item::new(id(app), app.name.clone())
                    .icon(lead(app))
                    .actions(actions(app))
                    .inspect(move |cx| inspector(&shown, cx, false));
                match &app.description {
                    Some(description) => item.subtitle(description.clone()),
                    None => item,
                }
            })))
    }
}

fn id(app: &Application) -> String {
    app.desktop_file.to_string_lossy().to_string()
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

fn similar_row(app: &Application) -> RelatedRow {
    let launch = app.clone();
    RelatedRow::new(app.name.clone()).lead(lead(app)).action(
        Action::new("Open", move |_, _| {
            launch.launch();
            Outcome::Close
        })
        .icon(IconName::ExternalLink),
    )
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
        .fact("Desktop file", file)
        .fact("Categories", categories);
    if all {
        inspector = inspector.fact("Location", location);
    }
    inspector = inspector.fact("Windows", format!("{} open", open.len()));
    if all {
        inspector = inspector.fact(
            "Class",
            app.startup_wm_class
                .clone()
                .unwrap_or_else(|| "none".into()),
        );
    }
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
            .map(similar_row)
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
    let launch = app.clone();
    ActionPanel::new().action(
        Action::new("Open", move |_, _| {
            launch.launch();
            Outcome::Close
        })
        .icon(IconName::ExternalLink),
    )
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
