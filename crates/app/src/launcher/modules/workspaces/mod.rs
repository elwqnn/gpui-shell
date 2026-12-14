use gpui::{App, AppContext, Context};
use services::{
    Application, CompositorCommand, CompositorState, Window as CompositorWindow, Workspace,
};
use ui::{IconName, Level, format};

use crate::config::ActiveConfig;
use crate::launcher::action::{Action, Outcome};
use crate::launcher::content::{
    Content, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::modules::apps;
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page, Search};
use crate::state::{AppState, Watched};

const GLYPH: IconName = IconName::GlyphPills;

impl Module for WorkspacesModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "workspaces",
        name: "Workspaces",
        icon: GLYPH,
        description: "Switch between workspaces",
        prefix: ";win",
        aliases: &[";ws"],
        fallback: false,
        search: Some(Search {
            position: 3,
            rows: 3,
        }),
        build: |_, cx| Page::new(cx.new(WorkspacesModule::new)),
        preview: None,
        keys: |c| c.workspaces.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.workspaces, |c| &mut c.workspaces),
    };
}

pub struct WorkspacesModule {
    compositor: Watched<CompositorState>,
}

impl WorkspacesModule {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            compositor: Watched::new(cx, AppState::compositor, |this| &mut this.compositor),
        }
    }
}

fn window_lead(window: &CompositorWindow, apps: &[Application]) -> (Lead, String) {
    match services::applications::match_app_id(apps, &window.app_id) {
        Some(app) => (apps::app_lead(app, GLYPH), app.name.clone()),
        None => (Lead::Icon(IconName::Maximize.into()), window.app_id.clone()),
    }
}

fn inspector(ws: &Workspace, title: &str, cx: &App) -> Inspector {
    let compositor = AppState::compositor(cx).get();
    let apps = AppState::applications(cx).all();
    let windows: Vec<&CompositorWindow> = compositor.windows_on(ws.id).collect();
    let leads: Vec<(Lead, String)> = windows
        .iter()
        .map(|window| window_lead(window, apps))
        .collect();
    let focused = compositor.active_workspace_id() == Some(ws.id);
    Inspector::new(title.to_string())
        .hero(Hero::Workspace {
            windows: windows
                .iter()
                .zip(&leads)
                .map(|(window, (lead, _))| (lead.clone(), window.title.clone().into()))
                .collect(),
            bar: cx.config().bar_spec(),
        })
        .subtitle(format!(
            "{} · {}",
            ws.monitor,
            format::plural(usize::from(ws.windows), "window")
        ))
        .fact("Monitor", ws.monitor.clone())
        .fact("Windows", ws.windows.to_string())
        .fact("Focused", format::yes_no(focused))
        .fact("ID", ws.id.to_string())
        .related(Related::new("Windows").rows(windows.iter().zip(&leads).map(
            |(window, (lead, app))| {
                RelatedRow::new(window.title.clone())
                    .lead(lead.clone())
                    .meta(Meta::text(app.clone()))
                    .action(apps::focus_window(window))
            },
        )))
}

fn item(ws: &Workspace, urgent: bool) -> Item {
    let title = if ws.name.is_empty() || ws.name == ws.id.to_string() {
        format!("Workspace {}", ws.id)
    } else {
        ws.name.clone()
    };
    let mut meta = Meta::text(format::plural(usize::from(ws.windows), "window"));
    if urgent {
        meta = meta.dot(Level::Accent);
    }
    let shown = (ws.clone(), title.clone());
    let id = ws.id;
    Item::new(ws.id.to_string(), title)
        .keywords(ws.monitor.clone())
        .icon(Lead::glyph(GLYPH))
        .meta(meta)
        .inspect(move |cx| inspector(&shown.0, &shown.1, cx))
        .action(
            Action::new("Switch", move |_, cx| {
                AppState::compositor(cx).dispatch(CompositorCommand::FocusWorkspace(id));
                Outcome::Close
            })
            .icon(IconName::ArrowRight),
        )
}

impl LauncherPage for WorkspacesModule {
    fn search(&mut self, _query: &str, _cx: &mut Context<Self>) -> Option<Section> {
        let compositor = &self.compositor;
        let items = compositor
            .workspaces
            .iter()
            .filter(|ws| !ws.is_special)
            .map(|ws| {
                let titles: Vec<&str> = compositor
                    .windows_on(ws.id)
                    .map(|window| window.title.as_str())
                    .collect();
                let item =
                    item(ws, compositor.has_urgent(ws.id)).meta(Meta::text(ws.monitor.clone()));
                if titles.is_empty() {
                    item
                } else {
                    item.subtitle(titles.join(" · "))
                }
            });
        Some(Section::new("Workspaces").items(items.collect::<Vec<_>>()))
    }

    fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
        let compositor = &self.compositor;
        let mut monitors: Vec<String> = Vec::new();
        for ws in compositor.workspaces.iter().filter(|ws| !ws.is_special) {
            if !monitors.contains(&ws.monitor) {
                monitors.push(ws.monitor.clone());
            }
        }

        let sections = monitors.into_iter().map(|monitor| {
            let items = compositor
                .workspaces
                .iter()
                .filter(|ws| !ws.is_special && ws.monitor == monitor)
                .map(|ws| item(ws, compositor.has_urgent(ws.id)));
            Section::new(monitor.clone()).items(items.collect::<Vec<_>>())
        });
        sections.fold(
            List::new()
                .placeholder("Filter workspaces…")
                .unit("workspace"),
            List::section,
        )
    }
}
