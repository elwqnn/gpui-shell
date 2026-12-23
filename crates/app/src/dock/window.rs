use gpui::{App, DisplayId};

use crate::config::{ActiveConfig, State};
use crate::state::AppState;
use crate::windows::{Displays, Placement, ShellWindows, SurfaceKind, edge_anchor};

use super::config::DockConfig;
use super::{
    Dock, DockMonitors, dock_item_count, dock_margin, dock_window_extent, monitor_name_for_display,
};

fn placement(display_id: Option<DisplayId>, cx: &App) -> Placement {
    let config = &cx.config().dock;
    let compositor_state = AppState::compositor(cx).get();
    let item_count = dock_item_count(
        &compositor_state.windows,
        AppState::applications(cx).all(),
        State::pinned(cx),
        monitor_name_for_display(display_id, &compositor_state, cx).as_deref(),
    );
    let size = dock_window_extent(
        config,
        item_count,
        crate::state::display_extent(display_id, cx),
    );
    Placement {
        size,
        // A stretched dock is anchored at both ends too, like the bar; a fitted
        // one at the end it is aligned to, the margin keeping it off that end.
        anchor: edge_anchor(config.position, (!config.stretch).then_some(config.align)),
        margin: Some(dock_margin(config)),
        exclusive_zone: config
            .reserve_space
            .then(|| super::zone(cx.config(), item_count, display_id, cx)),
    }
}

/// What reopens the dock windows: the layer-shell anchor, margins, exclusive
/// zone and the monitor set. Size, pins and the rest are applied by
/// `Dock::render`. The zone is the dock's thickness, so while it is reserved
/// the keys that thickness derives from reopen it too.
#[derive(PartialEq)]
pub(crate) struct Layout {
    enabled: bool,
    position: ui::patterns::BarEdge,
    monitors: DockMonitors,
    style: super::DockStyle,
    stretch: bool,
    align: super::config::DockAlign,
    /// Set while the zone is reserved.
    thickness: Option<(u32, super::DockHoverEffect)>,
}

impl Layout {
    pub(crate) fn new(dock: &DockConfig) -> Self {
        Self {
            enabled: dock.enabled,
            position: dock.position,
            monitors: dock.monitors,
            style: dock.style,
            stretch: dock.stretch,
            align: dock.align,
            thickness: dock
                .reserve_space
                .then(|| (super::icon_size().to_bits(), dock.hover_effect)),
        }
    }
}

pub fn reload(cx: &mut App) {
    // A dock that goes, or stops reserving its space, gives the popups their margin back.
    cx.defer(crate::notification::popup::reopen);
    if !cx.config().dock.enabled {
        ShellWindows::close_views::<Dock>(cx, &[]);
        return;
    }
    let displays = match cx.config().dock.monitors {
        DockMonitors::PrimaryOnly => Displays::Primary,
        DockMonitors::All => Displays::All,
    };
    ShellWindows::sync(cx, SurfaceKind::DOCK, displays, placement, Dock::new).detach();
}
