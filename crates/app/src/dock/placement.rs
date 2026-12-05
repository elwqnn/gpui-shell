use gpui::{App, Bounds, Size, Window, layer_shell::Anchor, point, px};
use ui::patterns::dock::{MENU_WIDTH, menu_height};
use ui::patterns::frame::frame_hole;
use ui::patterns::surface_gap;

use crate::windows::ShellWindows;

use super::config::DockGeometry;

pub(super) fn dock_context_menu_size(rows: usize) -> Size<gpui::Pixels> {
    Size::new(px(MENU_WIDTH), px(menu_height(rows)))
}

pub(super) struct DockPanelPlacement {
    pub(super) anchor: Anchor,
    pub(super) margin: (f32, f32, f32, f32),
}

/// `anchor` is in the dock window: the item's centre along the dock, the
/// chrome's far side across it. `display_bounds` is the area the dock was
/// laid out in; `usable_bounds` the area the menu will be, which a reserved
/// dock is outside of.
pub(super) fn dock_panel_placement_from_dock_click(
    geometry: DockGeometry,
    anchor: gpui::Point<gpui::Pixels>,
    dock_size: Size<gpui::Pixels>,
    menu_size: Size<gpui::Pixels>,
    display_bounds: Bounds<gpui::Pixels>,
    usable_bounds: Bounds<gpui::Pixels>,
) -> DockPanelPlacement {
    let display_width: f32 = display_bounds.size.width.into();
    let display_height: f32 = display_bounds.size.height.into();
    let dock_width: f32 = dock_size.width.into();
    let dock_height: f32 = dock_size.height.into();
    let menu_width: f32 = menu_size.width.into();
    let menu_height: f32 = menu_size.height.into();

    let usable_left: f32 = (usable_bounds.origin.x - display_bounds.origin.x).into();
    let usable_top: f32 = (usable_bounds.origin.y - display_bounds.origin.y).into();
    let usable_right: f32 =
        (usable_bounds.origin.x + usable_bounds.size.width - display_bounds.origin.x).into();
    let usable_bottom: f32 =
        (usable_bounds.origin.y + usable_bounds.size.height - display_bounds.origin.y).into();

    let min_x = usable_left;
    let max_x = (usable_right - menu_width).max(min_x);
    let min_y = usable_top;
    let max_y = (usable_bottom - menu_height).max(min_y);

    let dock_position = geometry.position;
    let inset = geometry.gap;
    let (dock_x, dock_y) = match dock_position {
        crate::bar::config::BarPosition::Top => (geometry.along(display_width, dock_width), inset),
        crate::bar::config::BarPosition::Bottom => (
            geometry.along(display_width, dock_width),
            display_height - dock_height - inset,
        ),
        crate::bar::config::BarPosition::Left => {
            (inset, geometry.along(display_height, dock_height))
        }
        crate::bar::config::BarPosition::Right => (
            display_width - dock_width - inset,
            geometry.along(display_height, dock_height),
        ),
    };

    let anchor_x: f32 = dock_x + f32::from(anchor.x);
    let anchor_y: f32 = dock_y + f32::from(anchor.y);
    let gap = f32::from(surface_gap());

    // The menu is a layer surface the compositor keeps out of every
    // exclusive zone, the dock's own included, so its margins count from
    // the usable area's edges, not the display's.
    if dock_position == crate::bar::config::BarPosition::Bottom {
        let origin_x = anchor_x - menu_width / 2.0;
        let bottom = usable_bottom - anchor_y + gap;
        let max_bottom = (usable_bottom - usable_top - menu_height).max(0.0);
        return DockPanelPlacement {
            anchor: Anchor::BOTTOM | Anchor::LEFT,
            margin: (
                0.0,
                0.0,
                clamp_dock_menu_origin(bottom, 0.0, max_bottom),
                clamp_dock_menu_origin(origin_x, min_x, max_x) - usable_left,
            ),
        };
    }

    let (origin_x, origin_y) = match dock_position {
        crate::bar::config::BarPosition::Top => (anchor_x - menu_width / 2.0, anchor_y + gap),
        crate::bar::config::BarPosition::Bottom => unreachable!("handled above"),
        crate::bar::config::BarPosition::Left => (anchor_x + gap, anchor_y - menu_height / 2.0),
        crate::bar::config::BarPosition::Right => {
            (anchor_x - gap - menu_width, anchor_y - menu_height / 2.0)
        }
    };

    DockPanelPlacement {
        anchor: Anchor::TOP | Anchor::LEFT,
        margin: (
            clamp_dock_menu_origin(origin_y, min_y, max_y) - usable_top,
            0.0,
            0.0,
            clamp_dock_menu_origin(origin_x, min_x, max_x) - usable_left,
        ),
    }
}

pub(super) fn dock_panel_placement_from_event(
    geometry: DockGeometry,
    anchor: gpui::Point<gpui::Pixels>,
    window: &Window,
    cx: &App,
    dock_size: Size<gpui::Pixels>,
    menu_size: Size<gpui::Pixels>,
) -> DockPanelPlacement {
    let display = ShellWindows::display(cx, window)
        .map(|display| display.bounds())
        .unwrap_or_else(|| Bounds::new(point(px(0.0), px(0.0)), window.viewport_size()));
    // The dock is laid out inside the bar's and the frame's zones; the menu
    // inside the dock's own as well, when it reserves its space.
    let around_dock = frame_hole(display, ShellWindows::reserved_edges(cx, false));
    let usable = frame_hole(display, ShellWindows::reserved_edges(cx, true));

    dock_panel_placement_from_dock_click(
        geometry,
        anchor,
        dock_size,
        menu_size,
        around_dock,
        usable,
    )
}

fn clamp_dock_menu_origin(value: f32, min: f32, max: f32) -> f32 {
    value.clamp(min, max)
}
