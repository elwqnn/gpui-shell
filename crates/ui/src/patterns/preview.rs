//! Miniatures of the shell surfaces for the `;cfg` previews: the shell's own
//! builders at a scale on a thumbnail screen, so a preview has no look of
//! its own. Only the thumbnail's sizes, held legible, are decided here.

use crate::patterns::surface::well;
use gpui::{AnyElement, App, Div, Pixels, SharedString, div, prelude::*, px};

use super::bar::parts;
use super::frame::FrameSides;
use super::{BarEdge, BarSpec, Chrome, IslandMember, ScreenFrame};
use crate::{
    ActiveTheme, Color, Label, LabelCommon, Radius, Spacing, TextSize, Theme, Tokens, border_width,
};

pub const SCREEN_WIDTH: f32 = 200.;
pub const SCREEN_HEIGHT: f32 = 120.;
/// Config pixels to preview pixels: the thumbnail stands for an 800px screen.
pub const SCALE: f32 = 0.25;

/// One grid unit at preview scale: the step every drawn offset takes.
pub fn unit() -> Pixels {
    px(crate::tokens().grid.unit * SCALE)
}

/// `value` config px as preview px, held within `lo..=hi` [`unit`]s so an
/// extreme setting still draws something legible.
pub fn legible(value: f32, lo: f32, hi: f32) -> Pixels {
    px(value * SCALE).clamp(unit() * lo, unit() * hi)
}

/// The empty screen every preview draws on.
pub fn screen(cx: &App) -> Div {
    let colors = cx.theme().colors();
    div()
        .relative()
        .w(px(SCREEN_WIDTH))
        .h(px(SCREEN_HEIGHT))
        .map(|screen| well(screen, cx))
        .border(border_width())
        .border_color(colors.border)
        .overflow_hidden()
}

fn caption(text: impl Into<SharedString>) -> Label {
    Label::new(text).size(TextSize::XSmall).color(Color::Muted)
}

/// Stands in for a line of text, `width` long.
pub fn stand_in_line(width: Pixels, cx: &App) -> Div {
    div()
        .flex_none()
        .h(unit() * 2.)
        .w(width)
        .rounded(Radius::Full.pixels())
        .bg(cx.theme().colors().border)
}

/// Stands in for an icon: an accent disc `size` across.
pub fn stand_in_dot(size: Pixels, cx: &App) -> Div {
    div()
        .flex_none()
        .size(size)
        .rounded(Radius::Full.pixels())
        .bg(cx.theme().colors().accent)
}

/// Stands in for an app's window: a pane under a title strip.
pub fn stand_in_window(cx: &App) -> Div {
    let colors = cx.theme().colors();
    div()
        .rounded(Radius::Small.pixels())
        .border(border_width())
        .border_color(colors.border)
        .bg(colors.surface_background)
        .child(
            div()
                .w_full()
                .h(unit() * 5.)
                .border_b(border_width())
                .border_color(colors.border)
                .bg(colors.element_background),
        )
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

/// The bar's thickness under `tokens` held legible, as a factor on all of it.
fn bar_scale(tokens: &Tokens) -> f32 {
    let size = BarSpec::size_in(tokens);
    (f32::from(legible(size, 4., 18.)) / size.max(1.)).min(1.)
}

/// `spec`'s bar along the top of a strip that holds it, `zoom` times the
/// thumbnail scale: the launcher heroes' miniature bar.
pub fn bar_strip(mut spec: BarSpec, theme: Theme, zoom: f32) -> Div {
    spec.edge = BarEdge::Top;
    let (gap, thickness) = spec.fit_in(f32::INFINITY, theme.tokens());
    let gap = if spec.framed { 0. } else { gap };
    div()
        .relative()
        .flex_none()
        .h(px((2. * gap + thickness)
            * bar_scale(theme.tokens())
            * zoom))
        .child(bar(spec, px(0.), theme, zoom))
}

/// `spec`'s bar in its window, `band` in past a frame: the shell's surface
/// and ctx under `theme` at `zoom` times the miniature scale, with stand-ins
/// for the widgets.
pub fn bar(spec: BarSpec, band: Pixels, theme: Theme, zoom: f32) -> Div {
    let k = bar_scale(theme.tokens()) * zoom;
    let window = spec.window_in(band, k, theme.tokens());
    let ctx = spec.ctx(&theme).scaled(k);
    let vertical = ctx.vertical;
    let unit = unit() * zoom;
    // A widget's label, `units` long, in the bar's muted ink.
    let member = |units: f32, chrome: Chrome| {
        let (along, across) = (unit * units, unit * 2.);
        let label = div().flex_none().rounded_full().bg(ctx.ink.muted);
        let label = if vertical {
            label.w(across).h(along / 2.)
        } else {
            label.w(along).h(across)
        };
        IslandMember::new(label, chrome)
    };
    let surface = spec
        .surface(&ctx, theme.tokens())
        .theme(theme)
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
    window.child(surface)
}

/// The shell's frame `sides` at miniature scale: the band held legible,
/// the bar's and dock's sides as deep as their miniatures.
pub fn sides(sides: &FrameSides) -> FrameSides {
    let side = |edge: BarEdge| (edge, legible(f32::from(sides.depth(edge)), 4., 18.));
    let band = legible(f32::from(sides.band()), 2., 10.);
    FrameSides::new(band, sides.bar.map(side), sides.dock.map(side))
}

/// The screen frame over a miniature's whole screen.
pub fn frame(sides: FrameSides, bar_border: bool) -> Div {
    div()
        .absolute()
        .size_full()
        .child(ScreenFrame::new(sides).bar_border(bar_border).scale(SCALE))
}
