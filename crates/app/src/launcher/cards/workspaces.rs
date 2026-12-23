use gpui::{AnyElement, App, Context, prelude::*};
use services::{CompositorBackend, CompositorState};
use ui::IconName;
use ui::patterns::cards::{
    self, CardButton, CardFace, WORKSPACE_CELLS, WorkspaceCell, WorkspaceState,
};

use super::{Card, CardDescriptor};
use crate::launcher::action::Action;
use crate::launcher::modules::workspaces::switch_action;
use crate::state::{AppState, Watched};

pub struct WorkspacesCard {
    compositor: Watched<CompositorState>,
}

impl Card for WorkspacesCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "workspaces",
        name: "Workspaces",
        icon: IconName::GlyphPills,
        description: "The first ten workspaces, to go to one",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            compositor: Watched::new(cx, AppState::compositor, |this| &mut this.compositor),
        }
    }

    fn actions(&self, cx: &App) -> Vec<Action> {
        self.cells(cx)
            .filter_map(|cell| {
                Some(switch_action(
                    format!("Workspace {}", cell.number),
                    cell.id?,
                ))
            })
            .collect()
    }

    fn draw(&self, _: CardFace, buttons: Vec<CardButton>, cx: &App) -> AnyElement {
        let mut buttons = buttons.into_iter();
        let cells = self.cells(cx).map(|cell| WorkspaceCell {
            number: cell.number,
            state: cell.state,
            button: cell.id.and_then(|_| buttons.next()),
        });
        cards::WorkspacesCard {
            cells: cells.collect(),
        }
        .into_any_element()
    }
}

impl WorkspacesCard {
    fn cells(&self, cx: &App) -> impl Iterator<Item = Cell> {
        // Only Hyprland makes a workspace when it goes to one.
        let creates = AppState::compositor(cx).backend() == CompositorBackend::Hyprland;
        (1..=WORKSPACE_CELLS as i32).map(move |number| cell(&self.compositor, creates, number))
    }
}

#[derive(Debug, PartialEq)]
struct Cell {
    number: i32,
    state: WorkspaceState,
    /// The workspace to go to.
    id: Option<i32>,
}

/// Niri and Mango count the workspaces of each monitor from 1, so the focused
/// monitor comes first there. The numbers of Hyprland are for all monitors.
fn cell(compositor: &CompositorState, creates: bool, number: i32) -> Cell {
    let focused = compositor.focused_monitor.as_deref();
    let workspace = compositor
        .regular_workspaces()
        .into_iter()
        .find(|ws| ws.index == number && (creates || Some(ws.monitor.as_str()) == focused));
    let id = workspace.map(|ws| ws.id);
    let state = match workspace {
        Some(ws) if compositor.active_workspace_id() == Some(ws.id) => WorkspaceState::Active,
        Some(ws) if compositor.has_urgent(ws.id) => WorkspaceState::Urgent,
        Some(ws) if ws.windows > 0 => WorkspaceState::Windows,
        _ => WorkspaceState::Empty,
    };
    Cell {
        number,
        state,
        id: id.or(creates.then_some(number)),
    }
}

#[cfg(test)]
mod tests {
    use services::{Monitor, Window, Workspace};

    use super::*;

    #[test]
    fn each_number_finds_its_workspace() {
        let workspace = |id, index, monitor: &str, windows| Workspace {
            id,
            index,
            monitor: monitor.into(),
            windows,
            ..Default::default()
        };
        let monitor = |name: &str, active_workspace_id| Monitor {
            name: name.into(),
            active_workspace_id,
            ..Default::default()
        };
        let state = CompositorState {
            workspaces: vec![
                workspace(1, 1, "a", 1),
                workspace(2, 2, "b", 0),
                workspace(3, 3, "b", 1),
                workspace(104, 1, "b", 2),
            ],
            monitors: vec![monitor("a", 1), monitor("b", 2)],
            focused_monitor: Some("b".into()),
            windows: vec![Window {
                workspace_id: 3,
                is_urgent: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        use WorkspaceState::{Active, Empty, Urgent, Windows};
        for (creates, number, state_of, id) in [
            (true, 1, Windows, Some(1)),
            (true, 2, Active, Some(2)),
            (true, 3, Urgent, Some(3)),
            (true, 4, Empty, Some(4)),
            (false, 1, Windows, Some(104)),
            (false, 4, Empty, None),
        ] {
            let expected = Cell {
                number,
                state: state_of,
                id,
            };
            assert_eq!(cell(&state, creates, number), expected);
        }
        // A service that is off.
        let cell = cell(&CompositorState::default(), true, 1);
        assert_eq!(cell.state, Empty);
    }
}
