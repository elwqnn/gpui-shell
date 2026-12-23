use gpui::{App, AppContext, Context, SharedString};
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
        description: "Switch between windows and workspaces",
        prefix: ";win",
        aliases: &[";ws"],
        fallback: false,
        search: Some(Search {
            position: 3,
            rows: 5,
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

    fn windows(&self, cx: &App) -> Vec<Item> {
        let apps = AppState::applications(cx).all();
        by_focus(&self.compositor.windows)
            .into_iter()
            .map(|window| window_item(window, apps))
            .collect()
    }
}

/// The last focused window first, the ones that never had focus last.
fn by_focus(windows: &[CompositorWindow]) -> Vec<&CompositorWindow> {
    let mut windows: Vec<_> = windows.iter().collect();
    windows.sort_by_key(|window| window.focus_order.unwrap_or(u32::MAX));
    windows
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
    Item::new(ws.id.to_string(), title)
        .keywords(ws.monitor.clone())
        .icon(Lead::glyph(GLYPH))
        .meta(meta)
        .inspect(move |cx| inspector(&shown.0, &shown.1, cx))
        .action(switch_action("Switch", ws.id))
}

pub(crate) fn switch_action(title: impl Into<SharedString>, id: i32) -> Action {
    Action::new(title, move |_, cx| {
        AppState::compositor(cx).dispatch(CompositorCommand::FocusWorkspace(id));
        Outcome::Close
    })
    .icon(IconName::ArrowRight)
}

fn window_item(window: &CompositorWindow, apps: &[Application]) -> Item {
    let (lead, app) = window_lead(window, apps);
    let item = apps::window_item(window, &app, lead);
    if window.title.is_empty() {
        item
    } else {
        item.subtitle(app)
    }
}

impl LauncherPage for WorkspacesModule {
    fn search(&mut self, _query: &str, cx: &mut Context<Self>) -> Option<Section> {
        let compositor = &self.compositor;
        let workspaces = compositor
            .workspaces
            .iter()
            .filter(|ws| !ws.is_special)
            .map(|ws| item(ws, compositor.has_urgent(ws.id)).meta(Meta::text(ws.monitor.clone())));
        Some(
            Section::new("Windows and workspaces")
                .items(self.windows(cx))
                .items(workspaces),
        )
    }

    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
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
                .placeholder("Filter windows and workspaces…")
                .unit("item")
                .section(Section::new("Windows").items(self.windows(cx))),
            List::section,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_row_focuses_then_closes() {
        let window = CompositorWindow {
            id: "0x1".into(),
            app_id: "ghostty".into(),
            title: "invoice draft".into(),
            workspace_id: 2,
            ..Default::default()
        };
        let item = window_item(&window, &[]);
        assert_eq!(item.title.as_ref(), "invoice draft");
        assert_eq!(item.subtitle.as_deref(), Some("ghostty"));
        let titles: Vec<_> = item.actions.iter().map(|a| a.title.to_string()).collect();
        assert_eq!(titles, ["Focus Window", "Close Window"]);

        let untitled = window_item(
            &CompositorWindow {
                title: String::new(),
                ..window
            },
            &[],
        );
        assert_eq!(untitled.title.as_ref(), "ghostty");
        assert_eq!(untitled.subtitle, None);
    }

    #[test]
    fn windows_go_by_focus_order() {
        let windows =
            [("a", None), ("b", Some(2)), ("c", None), ("d", Some(0))].map(|(id, focus_order)| {
                CompositorWindow {
                    id: id.into(),
                    focus_order,
                    ..Default::default()
                }
            });
        let ids: Vec<_> = by_focus(&windows).iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["d", "b", "a", "c"]);
    }
}
