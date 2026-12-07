//! Miniatures of the shell surfaces for the `;cfg` previews: the shell's own
//! builders at a scale on a thumbnail screen, so a preview has no look of
//! its own. Only the thumbnail's sizes, held legible, are decided here.

use gpui::{AnyElement, App, Div, Pixels, SharedString, div, prelude::*, px};

use super::bar::parts;
use super::frame::{FrameSides, edge_mut};
use super::{BarEdge, BarSpec, Chrome, IslandMember, ScreenFrame};
use crate::{ActiveTheme, Color, Label, LabelCommon, Radius, Spacing, TextSize, border_width};

pub const SCREEN_WIDTH: f32 = 200.;
pub const SCREEN_HEIGHT: f32 = 120.;
/// Config pixels to preview pixels: the thumbnail stands for an 800px screen.
pub const SCALE: f32 = 0.25;

const EDGES: [BarEdge; 4] = [BarEdge::Top, BarEdge::Right, BarEdge::Bottom, BarEdge::Left];

/// One grid unit at preview scale: the step every drawn offset takes.
pub fn unit() -> Pixels {
    px(crate::tokens().grid.unit * SCALE)
}

/// `value` config px as preview px, held within `lo..=hi` [`unit`]s so an
/// extreme setting still draws something legible.
pub fn scale(value: f32, lo: f32, hi: f32) -> Pixels {
    px(value * SCALE).clamp(unit() * lo, unit() * hi)
}

/// The empty screen every preview draws on.
pub fn screen(cx: &App) -> Div {
    let colors = cx.theme().colors();
    div()
        .relative()
        .w(px(SCREEN_WIDTH))
        .h(px(SCREEN_HEIGHT))
        .rounded(Radius::Large.pixels())
        .border(border_width())
        .border_color(colors.border)
        .bg(colors.background)
        .overflow_hidden()
}

pub fn caption(text: impl Into<SharedString>) -> Label {
    Label::new(text).size(TextSize::XSmall).color(Color::Muted)
}

/// The screen with its caption underneath, as the detail pane shows them.
pub fn captioned(screen: Div, text: impl Into<SharedString>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(Spacing::Medium.pixels())
        .child(screen)
        .child(caption(text))
        .into_any_element()
}

/// The bar's thickness held legible, as a factor on all of it.
fn bar_scale(spec: &BarSpec) -> f32 {
    f32::from(scale(spec.size(), 4., 18.)) / spec.size().max(1.)
}

/// `spec`'s bar in its window, `band` in past a frame: the shell's surface,
/// ctx and shape at miniature scale, with stand-ins for the widgets.
pub fn bar(spec: BarSpec, band: Pixels, cx: &App) -> Div {
    let k = bar_scale(&spec);
    let ctx = spec.ctx(cx.theme()).scaled(k);
    let vertical = ctx.vertical;
    // A widget's label, `units` long, in the bar's muted ink.
    let member = |units: f32, chrome: Chrome| {
        let (along, across) = (unit() * units, unit() * 2.);
        let label = div().flex_none().rounded_full().bg(ctx.ink.muted);
        let label = if vertical {
            label.w(across).h(along / 2.)
        } else {
            label.w(along).h(across)
        };
        IslandMember::new(label, chrome)
    };
    let surface = spec
        .surface(&ctx)
        .shape(spec.shape().scaled(k))
        .start(parts::section(
            &ctx,
            vec![
                vec![member(8., Chrome::WORKSPACES)],
                vec![member(6., Chrome::STATS)],
            ],
            false,
        ))
        .center(parts::section(
            &ctx,
            vec![vec![member(14., Chrome::TITLE)]],
            true,
        ))
        .end(parts::section(
            &ctx,
            vec![
                vec![member(4., Chrome::TRAY), member(2., Chrome::LAYOUT)],
                vec![member(6., Chrome::STATUS)],
                vec![member(8., Chrome::CLOCK)],
            ],
            false,
        ));
    spec.window(band, k).child(surface)
}

/// The shell's frame `sides` at miniature scale: the band held legible,
/// the bar's and dock's sides as deep as their miniatures.
pub fn sides(sides: &FrameSides) -> FrameSides {
    let depth = |edge| {
        let mut depths = sides.depths;
        f32::from(*edge_mut(&mut depths, edge))
    };
    let side = |edge: BarEdge| (edge, scale(depth(edge), 4., 18.));
    let band = scale(f32::from(band(sides)), 2., 10.);
    FrameSides::new(band, sides.bar.map(side), sides.dock.map(side))
}

/// The band `sides` keeps on its free edges.
pub fn band(sides: &FrameSides) -> Pixels {
    EDGES
        .into_iter()
        .find(|edge| sides.is_band(*edge))
        .map_or(px(0.), |edge| {
            let mut depths = sides.depths;
            *edge_mut(&mut depths, edge)
        })
}

/// The screen frame over a miniature's whole screen.
pub fn frame(sides: FrameSides, bar_border: bool) -> Div {
    div()
        .absolute()
        .size_full()
        .child(ScreenFrame::new(sides).bar_border(bar_border).scale(SCALE))
}
