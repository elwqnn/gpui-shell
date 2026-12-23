use gpui::{App, IntoElement, Pixels, RenderOnce, Window, div, prelude::*, px};

use super::{CardButton, edge_radius, glyph, line};
use crate::patterns::bar::BarInk;
use crate::patterns::bar::parts::workspace_glyph;
use crate::{ActiveTheme, IconName, Level, TextRole, h_flex, v_flex};

const GAP: Pixels = px(1.);
const GLYPH: Pixels = px(30.);
const GLYPH_EMPTY: Pixels = px(16.);
const NUMBER_X: Pixels = px(8.);
const NUMBER_Y: Pixels = px(5.);
const COLUMNS: usize = 5;

/// The cells of a [`WorkspacesCard`].
pub const WORKSPACE_CELLS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceState {
    Active,
    Urgent,
    Windows,
    Empty,
}

pub struct WorkspaceCell {
    pub number: i32,
    pub state: WorkspaceState,
    /// `None` when there is no such workspace to go to.
    pub button: Option<CardButton>,
}

/// The first ten workspaces. Each one is a press.
#[derive(IntoElement)]
#[must_use = "WorkspacesCard does nothing unless rendered"]
pub struct WorkspacesCard {
    /// [`WORKSPACE_CELLS`] of them.
    pub cells: Vec<WorkspaceCell>,
}

impl RenderOnce for WorkspacesCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ink = BarInk::from_theme(cx.theme());
        let palette = &cx.theme().palette;
        let radius = edge_radius();
        let mut cells = self.cells.into_iter().enumerate().map(|(ix, cell)| {
            let (plate, color, side) = match cell.state {
                WorkspaceState::Active => (Some(ink.accent), palette.base00, GLYPH),
                WorkspaceState::Urgent => (Some(palette.base01), ink.level(Level::Error), GLYPH),
                WorkspaceState::Windows => {
                    (Some(palette.base01), ink.workspace(cell.number), GLYPH)
                }
                WorkspaceState::Empty => (None, palette.base03, GLYPH_EMPTY),
            };
            let number = match cell.state {
                WorkspaceState::Active => palette.base00,
                _ => palette.base04,
            };
            let corner = |el: gpui::Div| match ix {
                0 => el.rounded_tl(radius),
                4 => el.rounded_tr(radius),
                5 => el.rounded_bl(radius),
                9 => el.rounded_br(radius),
                _ => el,
            };
            let icon: IconName = workspace_glyph(cell.number);
            corner(h_flex())
                .debug_selector(|| format!("workspace-{}", cell.number))
                .relative()
                .flex_1()
                .h_full()
                .justify_center()
                .when_some(plate, |el, plate| el.bg(plate))
                .child(glyph(icon, side, color))
                .child(
                    line(cell.number.to_string(), TextRole::ValueXs, number)
                        .absolute()
                        .left(NUMBER_X)
                        .top(NUMBER_Y),
                )
                .children(cell.button.map(|button| {
                    let mut button = button.at_edge().size_full();
                    let mut corners = corner(div());
                    button.style().corner_radii = corners.style().corner_radii.clone();
                    div().absolute().inset_0().child(button)
                }))
        });
        let mut row = || {
            h_flex()
                .flex_1()
                .w_full()
                .gap(GAP)
                .children(cells.by_ref().take(COLUMNS))
        };
        v_flex().size_full().gap(GAP).child(row()).child(row())
    }
}
