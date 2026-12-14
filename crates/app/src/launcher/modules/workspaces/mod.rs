pub mod config;

use gpui::{App, Context};
use services::{
    Application, CompositorCommand, CompositorState, Window as CompositorWindow, Workspace,
};
use ui::{Color, IconName, format};

use self::config::WorkspacesConfig;
use crate::launcher::action::{Action, Outcome};
use crate::launcher::content::{
    Content, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, Watched};

const GLYPH: IconName = IconName::GlyphPills;

pub fn descriptor(config: &WorkspacesConfig) -> ModuleDescriptor {
    ModuleDescriptor::new(
        ModuleMeta {
            id: "workspaces",
            prefix: config.prefix.clone().into(),
            aliases: config.aliases.clone(),
            name: "Workspaces",
            icon: GLYPH,
            description: "Switch between workspaces",
        },
        WorkspacesModule::new,
    )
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
        Some(app) => (
            app.icon_path
                .clone()
                .map_or_else(|| Lead::glyph(GLYPH), |path| Lead::Image(path.into())),
            app.name.clone(),
        ),
        None => (Lead::Icon(IconName::Maximize.into()), window.app_id.clone()),
    }
}

fn inspector(ws: &Workspace, title: &str, cx: &App) -> Inspector {
    let compositor = AppState::compositor(cx).get();
    let apps = AppState::applications(cx).all();
    let windows: Vec<&CompositorWindow> = compositor
        .windows
        .iter()
        .filter(|window| window.workspace_id == ws.id)
        .collect();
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
                let id = window.id.clone();
                RelatedRow::new(window.title.clone())
                    .lead(lead.clone())
                    .meta(Meta::text(app.clone()))
                    .action(
                        Action::new("Focus Window", move |_, cx| {
                            AppState::compositor(cx)
                                .dispatch(CompositorCommand::FocusWindow(id.clone()));
                            Outcome::Close
                        })
                        .icon(IconName::Maximize),
                    )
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
        meta = meta.dot(Color::Accent);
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
                    .windows
                    .iter()
                    .filter(|window| window.workspace_id == ws.id)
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
