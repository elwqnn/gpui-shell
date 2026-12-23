//! The screen frame: a band around the work area with rounded inner
//! corners, as one full-output layer per display under the panels. The bar
//! and a taskbar dock on an edge become that side of the frame; a floating
//! bar or dock sits inside it. While a panel is open the layer also catches
//! clicks outside it to close it; its input region is empty otherwise, so
//! it never gets in the way.
//!
//! The frame keeps windows off its bands through [`FrameExclusion`] strips,
//! because the full-output layer itself must ignore exclusive zones. The
//! strips open before the bar and the dock, so those are laid out inside
//! the bands; a surface merged into the frame reserves its own edge.

use gpui::{
    App, Bounds, Context, DisplayId, Size, Window, div, layer_shell::Anchor, point, prelude::*, px,
};
use serde::{Deserialize, Serialize};
use strum::IntoEnumIterator;
use ui::patterns::ScreenFrame;
use ui::patterns::frame::{FrameSides, outside_bar};

use crate::config::{ActiveConfig, BarStyle, Config, ConfigSignals};
use crate::dock::DockStyle;
use crate::state::{display_extent, watch};
use crate::windows::{InputRegion, Placement, ShellWindows, SurfaceKind, edge_anchor};
use ui::patterns::BarEdge;
use ui::patterns::bar::BarSpec;

/// The screen frame. Its geometry is the `bar_frame_thickness` and
/// `bar_frame` tokens, its band the `surface.frame` opacity.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameConfig {
    pub enabled: bool,
}

/// Width in px of the band on the edges no shell surface sits on, within
/// `half` (the [`crate::state::max_zone`] of a vertical edge or not) on
/// both axes, so every strip of a display is as deep.
pub(crate) fn thickness(half: impl Fn(bool) -> f32) -> f32 {
    ui::patterns::frame::band(half)
}

/// No display cap, for what does not depend on the display.
pub(crate) fn uncapped(_vertical: bool) -> f32 {
    f32::INFINITY
}

impl Config {
    /// Whether to draw the frame. `bar.style = "frame"` is the old spelling
    /// of an attached bar with the frame on.
    pub fn has_frame(&self) -> bool {
        self.frame.enabled || self.bar.style == BarStyle::Frame
    }

    /// Whether the bar is a side of the frame: attached along its edge.
    pub fn bar_is_frame_side(&self) -> bool {
        matches!(self.bar.style, BarStyle::Attached | BarStyle::Frame)
    }

    /// The bar's look, as a side of the frame when it is one.
    pub fn bar_spec(&self) -> BarSpec {
        BarSpec {
            framed: self.has_frame() && self.bar_is_frame_side(),
            ..self.bar.spec()
        }
    }

    /// Whether the dock is a side of the frame: a reserved strip along an
    /// edge the bar does not already hold.
    pub fn dock_is_frame_side(&self) -> bool {
        let dock = &self.dock;
        dock.enabled
            && dock.style == DockStyle::Attached
            && dock.stretch
            && dock.reserve_space
            && !(self.bar_is_frame_side() && dock.position == self.bar.position)
    }
}

/// The frame's sides, each as deep as its window on a display whose zones
/// may take `half` px across.
pub(crate) fn sides(config: &Config, half: impl Fn(bool) -> f32) -> FrameSides {
    let (bar, dock) = (&config.bar, &config.dock);
    let bar_side = config
        .bar_is_frame_side()
        .then(|| (bar.position, px(bar.fit(half(bar.is_vertical())).1)));
    let dock_side = config.dock_is_frame_side().then(|| {
        let depth = crate::dock::thickness(dock, 1).min(half(dock.position.is_vertical()));
        (dock.position, px(depth))
    });
    FrameSides::new(px(thickness(&half)), bar_side, dock_side)
}

/// What forces the frame windows to be reopened.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layout {
    /// The full-output layer has a job: drawing, or catching outside clicks.
    enabled: bool,
    /// Thickness of the exclusion strip on each edge that gets one.
    strips: Vec<(BarEdge, f32)>,
}

impl Layout {
    pub(crate) fn new(config: &Config) -> Self {
        let framed = config.has_frame();
        let thickness = thickness(uncapped);
        let strips = if framed && thickness > 0. {
            let sides = sides(config, uncapped);
            BarEdge::iter()
                .filter(|edge| sides.is_band(*edge))
                .map(|edge| (edge, thickness))
                .collect()
        } else {
            Vec::new()
        };
        Self {
            enabled: framed || config.panels.close_on_click_outside,
            strips,
        }
    }
}

/// The exclusion strips the frame opens: one per band edge, with its depth.
pub fn strips(config: &Config) -> Vec<(BarEdge, f32)> {
    Layout::new(config).strips
}

struct Frame {
    display_id: Option<DisplayId>,
    panel_open: bool,
    input_region: InputRegion,
}

impl Frame {
    fn new(display_id: Option<DisplayId>, cx: &mut Context<Self>) -> Self {
        let panel_open = ShellWindows::panel_open_signal(cx);
        watch(cx, panel_open, |this, open, cx| {
            this.panel_open = open;
            cx.notify();
        });
        let signals = ConfigSignals::global(cx);
        let (bar, dock, frame) = (
            signals.bar.signal_cloned(),
            signals.dock.signal_cloned(),
            signals.frame.signal_cloned(),
        );
        watch(cx, bar, |_, _, cx| cx.notify());
        watch(cx, dock, |_, _, cx| cx.notify());
        watch(cx, frame, |_, _, cx| cx.notify());

        Self {
            display_id,
            panel_open: false,
            input_region: InputRegion::default(),
        }
    }
}

impl Render for Frame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let config = cx.config();
        let bar = &config.bar;
        let edge = bar.position;
        let half = |vertical| f32::from(crate::state::max_zone(self.display_id, vertical, cx));
        let viewport = Bounds {
            origin: point(px(0.), px(0.)),
            size: window.viewport_size(),
        };

        // The bar keeps its own clicks, so a click on another widget swaps panels.
        let region = if self.panel_open && config.panels.close_on_click_outside {
            let (gap, thickness) = bar.fit(half(bar.is_vertical()));
            vec![outside_bar(viewport, edge, px(gap + thickness))]
        } else {
            Vec::new()
        };
        self.input_region.set(window, region);

        let frame = config
            .has_frame()
            .then(|| ScreenFrame::new(sides(config, half)).bar_border(bar.show_border));

        div()
            .id("frame")
            .size_full()
            .on_any_mouse_down(|_, _, cx| ShellWindows::close_panel(cx))
            .children(frame)
    }
}

/// An invisible strip that reserves the frame's thickness on one edge.
struct FrameExclusion;

impl Render for FrameExclusion {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn strip_placement(display_id: Option<DisplayId>, edge: BarEdge, cx: &App) -> Placement {
    let extent = display_extent(display_id, cx);
    let half = |vertical| f32::from(crate::state::max_zone(display_id, vertical, cx));
    let thickness = px(thickness(half).max(1.));
    Placement {
        size: if edge.is_vertical() {
            Size::new(thickness, extent.height)
        } else {
            Size::new(extent.width, thickness)
        },
        anchor: edge_anchor(edge, None),
        margin: None,
        exclusive_zone: Some(thickness),
    }
}

/// Close and reopen the frame windows. The bar reopens itself and the dock
/// right after, see [`crate::bar::reload`], so they stay inside the bands.
pub fn reopen(cx: &mut App) {
    let old_windows: Vec<_> = cx
        .windows()
        .into_iter()
        .filter(|handle| {
            handle.downcast::<Frame>().is_some() || handle.downcast::<FrameExclusion>().is_some()
        })
        .collect();
    for handle in old_windows {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }

    let layout = Layout::new(cx.config());
    if !layout.enabled {
        return;
    }
    for display_id in ShellWindows::targets(cx, SurfaceKind::FRAME.displays) {
        let placement = Placement {
            size: display_extent(display_id, cx),
            anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            margin: None,
            // Span the whole output, bar included.
            exclusive_zone: Some(px(-1.)),
        };
        ShellWindows::open(
            cx,
            SurfaceKind::FRAME,
            display_id,
            placement,
            move |_, cx| cx.new(|cx| Frame::new(display_id, cx)),
        )
        .detach();
        for (edge, _) in &layout.strips {
            let placement = strip_placement(display_id, *edge, cx);
            ShellWindows::open(
                cx,
                SurfaceKind::FRAME_STRIP,
                display_id,
                placement,
                |_, cx| cx.new(|_| FrameExclusion),
            )
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BarConfig, DockConfig};
    use crate::windows::PanelsConfig;
    use gpui::{Edges, Pixels};

    fn shell(bar: BarConfig, dock: DockConfig, frame: FrameConfig) -> Config {
        Config {
            bar,
            dock,
            frame,
            panels: PanelsConfig {
                close_on_click_outside: false,
            },
            ..Default::default()
        }
    }

    fn frame() -> FrameConfig {
        FrameConfig { enabled: true }
    }

    fn taskbar() -> DockConfig {
        DockConfig {
            position: BarEdge::Bottom,
            style: DockStyle::Attached,
            stretch: true,
            reserve_space: true,
            hover_effect: crate::dock::DockHoverEffect::None,
            ..Default::default()
        }
    }

    fn screen() -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), Size::new(px(1000.), px(600.)))
    }

    /// An attached bar and a taskbar dock are sides; the other edges are
    /// bands with strips; the frame paints neither surface's strip.
    #[test]
    fn the_bar_and_a_taskbar_dock_are_sides_of_the_frame() {
        let config = shell(
            BarConfig {
                position: BarEdge::Top,
                style: BarStyle::Attached,
                ..Default::default()
            },
            taskbar(),
            frame(),
        );
        let sides = sides(&config, uncapped);
        assert_eq!(sides.bar, Some(BarEdge::Top));
        assert_eq!(sides.dock, Some(BarEdge::Bottom));
        assert_eq!(sides.depths.top, px(36.));
        assert_eq!(
            sides.depths.bottom,
            px(crate::dock::thickness(&config.dock, 1))
        );
        assert_eq!((sides.depths.left, sides.depths.right), (px(6.), px(6.)));
        assert!(sides.outlined(config.bar.show_border));

        let cutouts = sides.cutouts(screen());
        assert_eq!(
            cutouts[0],
            Bounds::new(point(px(6.), px(0.)), Size::new(px(988.), px(36.)))
        );
        let dock = px(crate::dock::thickness(&config.dock, 1));
        assert_eq!(cutouts[1].origin, point(px(6.), px(600.) - dock));
        assert_eq!(cutouts[1].size, Size::new(px(988.), dock));

        let layout = Layout::new(&config);
        assert_eq!(
            layout.strips,
            vec![(BarEdge::Left, 6.), (BarEdge::Right, 6.)]
        );

        // On a display too small for them, each side is as deep as its window.
        let small = super::sides(&config, |_| 4.);
        assert_eq!(small.depths, Edges::all(px(4.)));
    }

    /// Off, the dock leaves its edge to a band.
    #[test]
    fn a_disabled_dock_is_no_side_of_the_frame() {
        let dock = DockConfig {
            enabled: false,
            ..taskbar()
        };
        let config = shell(BarConfig::default(), dock, frame());
        assert_eq!(sides(&config, uncapped).dock, None);
        let strips = Layout::new(&config).strips;
        assert!(strips.contains(&(BarEdge::Bottom, 6.)), "{strips:?}");
    }

    /// A floating bar and a floating dock sit inside a frame with four bands.
    #[test]
    fn floating_surfaces_leave_the_frame_whole() {
        let config = shell(
            BarConfig {
                style: BarStyle::Floating,
                ..Default::default()
            },
            DockConfig::default(),
            frame(),
        );
        let sides = sides(&config, uncapped);
        assert_eq!(sides.depths, Edges::all(px(6.)));
        assert!(sides.cutouts(screen()).is_empty());
        assert_eq!(Layout::new(&config).strips.len(), 4);
        assert!(config.bar.show_border && !sides.outlined(config.bar.show_border));
    }

    /// A bar and a dock on the same edge: the bar is the side, the dock is
    /// not merged, and the old `bar.style = "frame"` still means a frame.
    #[test]
    fn the_legacy_frame_style_and_a_shared_edge_resolve() {
        let config = shell(
            BarConfig {
                position: BarEdge::Bottom,
                style: BarStyle::Frame,
                ..Default::default()
            },
            taskbar(),
            FrameConfig::default(),
        );
        assert!(config.has_frame(), "the legacy style is a frame");
        assert_eq!(thickness(uncapped), 6.);
        let sides = sides(&config, uncapped);
        assert_eq!(sides.bar, Some(BarEdge::Bottom));
        assert_eq!(sides.dock, None);

        let off = shell(
            BarConfig::default(),
            DockConfig::default(),
            FrameConfig::default(),
        );
        assert!(!off.has_frame());
        assert!(!Layout::new(&off).enabled);
    }
}
