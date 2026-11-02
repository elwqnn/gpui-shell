//! Workspaces module: the workspaces of each monitor, a preview of the
//! selected one and its windows.

pub mod config;

use gpui::Context;
use services::{Application, CompositorCommand, Window as CompositorWindow};
use ui::{Color, IconName};

use self::config::WorkspacesConfig;
use crate::launcher::action::{Action, Outcome};
use crate::launcher::content::{
    Content, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphPills;

pub fn descriptor(config: &WorkspacesConfig) -> ModuleDescriptor {
    ModuleDescriptor::new(
        ModuleMeta {
            id: "workspaces",
            prefix: config.prefix.clone().into(),
            name: "Workspaces",
            icon: GLYPH,
            description: "Switch between workspaces",
            default: false,
            in_help: true,
        },
        WorkspacesModule::new,
    )
}

pub struct WorkspacesModule;

impl WorkspacesModule {
    fn new(cx: &mut Context<Self>) -> Self {
        let compositor = AppState::compositor(cx).subscribe();
        watch(cx, compositor, |_, _, cx| cx.notify());
        Self
    }
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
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

impl LauncherPage for WorkspacesModule {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let compositor = AppState::compositor(cx).get();
        let apps = AppState::applications(cx).all();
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
                .map(|ws| {
                    let title = if ws.name.is_empty() || ws.name == ws.id.to_string() {
                        format!("Workspace {}", ws.id)
                    } else {
                        ws.name.clone()
                    };
                    let windows: Vec<&CompositorWindow> = compositor
                        .windows
                        .iter()
                        .filter(|window| window.workspace_id == ws.id)
                        .collect();
                    let focused = compositor.active_workspace_id == Some(ws.id);
                    let leads: Vec<(Lead, String)> = windows
                        .iter()
                        .map(|window| window_lead(window, apps))
                        .collect();
                    let count = plural(usize::from(ws.windows), "window");
                    let mut meta = Meta::text(count.clone());
                    if ws.has_urgent {
                        meta = meta.dot(Color::Accent);
                    }
                    let inspector = Inspector::new(title.clone())
                        .hero(Hero::Workspace {
                            windows: windows
                                .iter()
                                .zip(&leads)
                                .map(|(window, (lead, _))| {
                                    (lead.clone(), window.title.clone().into())
                                })
                                .collect(),
                        })
                        .subtitle(format!("{} · {count}", ws.monitor))
                        .fact("Monitor", ws.monitor.clone())
                        .fact("Windows", ws.windows.to_string())
                        .fact("Focused", if focused { "yes" } else { "no" })
                        .fact("ID", ws.id.to_string())
                        .related(Related::new("Windows").rows(windows.iter().zip(&leads).map(
                            |(window, (lead, app))| {
                                let id = window.id.clone();
                                RelatedRow::new(window.title.clone())
                                    .lead(lead.clone())
                                    .meta(Meta::text(app.clone()))
                                    .action(
                                        Action::new("Focus Window", move |_, cx| {
                                            AppState::compositor(cx).dispatch(
                                                CompositorCommand::FocusWindow(id.clone()),
                                            );
                                            Outcome::Close
                                        })
                                        .icon(IconName::Maximize),
                                    )
                            },
                        )));
                    let id = ws.id;
                    Item::new(ws.id.to_string(), title)
                        .keywords(ws.monitor.clone())
                        .icon(Lead::glyph(GLYPH))
                        .meta(meta)
                        .inspector(inspector)
                        .action(
                            Action::new("Switch", move |_, cx| {
                                AppState::compositor(cx)
                                    .dispatch(CompositorCommand::FocusWorkspace(id));
                                Outcome::Close
                            })
                            .icon(IconName::ArrowRight),
                        )
                });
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
