use gpui::{App, Bounds, Pixels, Point, Size, Window, layer_shell::Anchor, point, px};
use ui::patterns::BarEdge;
use ui::patterns::frame::frame_hole;
use ui::patterns::surface_gap;

use crate::windows::{Placement, ShellWindows, margins};

use super::config::DockGeometry;

/// `anchor` is relative to the dock: a layer surface does not know where it is on the display.
/// The menu hangs from the dock's edge, not from a click as bar panels do.
pub(super) fn dock_panel_placement(
    geometry: DockGeometry,
    anchor: Point<Pixels>,
    dock_size: Size<Pixels>,
    menu_size: Size<Pixels>,
    around_dock: Bounds<Pixels>,
    usable: Bounds<Pixels>,
) -> Placement {
    let at = geometry.place(around_dock, dock_size).origin + anchor;
    let gap = surface_gap();
    let (width, height) = (menu_size.width, menu_size.height);
    // Against a bottom dock the menu hangs from its bottom edge, so it keeps
    // that edge when it is taller than the usable area.
    let (side, origin) = match geometry.position {
        BarEdge::Bottom => (
            Anchor::BOTTOM,
            point(at.x - width / 2., at.y - gap - height),
        ),
        BarEdge::Top => (Anchor::TOP, point(at.x - width / 2., at.y + gap)),
        BarEdge::Left => (Anchor::TOP, point(at.x + gap, at.y - height / 2.)),
        BarEdge::Right => (Anchor::TOP, point(at.x - gap - width, at.y - height / 2.)),
    };
    let x_max = usable.right() - width;
    let y_max = usable.bottom() - height;
    let y_range = if side == Anchor::BOTTOM {
        (y_max.min(usable.top()), y_max)
    } else {
        (usable.top(), y_max.max(usable.top()))
    };
    let origin = point(
        origin.x.clamp(usable.left(), x_max.max(usable.left())),
        origin.y.clamp(y_range.0, y_range.1),
    );

    // The menu is a layer surface the compositor keeps out of every
    // exclusive zone, the dock's own included, so its margins count from
    // the usable area's edges, not the display's.
    let anchor = side | Anchor::LEFT;
    Placement {
        size: menu_size,
        anchor,
        margin: Some(margins(anchor, Bounds::new(origin, menu_size), usable)),
        exclusive_zone: None,
    }
}

pub(super) fn dock_panel_placement_from_event(
    geometry: DockGeometry,
    anchor: Point<Pixels>,
    window: &Window,
    cx: &App,
    dock_size: Size<Pixels>,
    menu_size: Size<Pixels>,
) -> Placement {
    let display = ShellWindows::display_bounds(cx, window)
        .unwrap_or_else(|| Bounds::new(point(px(0.0), px(0.0)), window.viewport_size()));
    // The dock is laid out inside the bar's and the frame's zones; the menu
    // inside the dock's own as well, when it reserves its space.
    let display_id = ShellWindows::display(cx, window).map(|display| display.id());
    let around_dock = frame_hole(display, ShellWindows::reserved_edges(display_id, cx, false));
    let usable = frame_hole(display, ShellWindows::reserved_edges(display_id, cx, true));

    dock_panel_placement(geometry, anchor, dock_size, menu_size, around_dock, usable)
}
