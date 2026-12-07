//! Screen frame: a band around the work area with rounded inner corners.
//! Shell surfaces on an edge - the bar, a taskbar dock - become that side
//! of the frame: the frame's hole stops at them and it leaves their strips
//! unpainted, so a translucent surface never doubles up.

use gpui::{
    App, Bounds, Edges, FillOptions, FillRule, IntoElement, PathBuilder, PathStyle, Pixels,
    RenderOnce, Window, canvas, point, prelude::*, px, size,
};

use super::BarEdge;
use crate::theme::{border_width, dimension};
use crate::{ActiveTheme, Radius, Surface};

/// Fills its bounds as the screen: `sides` deep, at the frame's fill and radius.
#[derive(IntoElement)]
#[must_use = "ScreenFrame does nothing unless rendered"]
pub struct ScreenFrame {
    sides: FrameSides,
    bar_border: bool,
    scale: f32,
}

impl ScreenFrame {
    pub fn new(sides: FrameSides) -> Self {
        Self {
            sides,
            bar_border: false,
            scale: 1.,
        }
    }

    /// The hole's corner at `scale`, for a miniature of the screen.
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// The bar's `show_border`: the hole is outlined where it replaces a
    /// merged bar's own hairline.
    pub fn bar_border(mut self, bar_border: bool) -> Self {
        self.bar_border = bar_border;
        self
    }
}

/// The band's width in px, within `half` (the most a vertical edge's zone,
/// or a horizontal one's, may take) on both axes so every strip is as deep.
pub fn band(half: impl Fn(bool) -> f32) -> f32 {
    f32::from(dimension(|s| s.bar_frame_thickness))
        .min(half(true))
        .min(half(false))
}

/// Which edges a frame paints as bands, and how deep each edge is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameSides {
    pub depths: Edges<Pixels>,
    pub bar: Option<BarEdge>,
    pub dock: Option<BarEdge>,
}

impl FrameSides {
    /// `band` deep on each edge, except where the bar or the dock is a side.
    pub fn new(
        band: Pixels,
        bar: Option<(BarEdge, Pixels)>,
        dock: Option<(BarEdge, Pixels)>,
    ) -> Self {
        let mut depths = Edges::all(band.max(px(0.)));
        for (edge, depth) in bar.into_iter().chain(dock) {
            *edge_mut(&mut depths, edge) = depth;
        }
        Self {
            depths,
            bar: bar.map(|(edge, _)| edge),
            dock: dock.map(|(edge, _)| edge),
        }
    }

    /// Whether the hole is outlined, given the bar's `show_border`.
    pub fn outlined(&self, bar_border: bool) -> bool {
        bar_border && self.bar.is_some()
    }

    pub fn is_band(&self, edge: BarEdge) -> bool {
        self.bar != Some(edge) && self.dock != Some(edge)
    }

    pub fn depth(&self, edge: BarEdge) -> Pixels {
        let mut depths = self.depths;
        *edge_mut(&mut depths, edge)
    }

    /// The depth of the free edges; zero when the bar and dock take them all.
    pub fn band(&self) -> Pixels {
        [BarEdge::Top, BarEdge::Right, BarEdge::Bottom, BarEdge::Left]
            .into_iter()
            .find(|edge| self.is_band(*edge))
            .map_or(px(0.), |edge| self.depth(edge))
    }

    /// The strips the bar and the dock paint themselves. The bar opens
    /// before the dock, so the dock is laid out beside the bar as well as
    /// the bands, while the bar only clears the bands.
    pub fn cutouts(&self, bounds: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
        let depth = |edge| self.depth(edge);
        let mut cutouts = Vec::new();
        if let Some(bar) = self.bar {
            let mut insets = self.depths;
            for edge in [BarEdge::Top, BarEdge::Bottom, BarEdge::Left, BarEdge::Right] {
                if !self.is_band(edge) {
                    *edge_mut(&mut insets, edge) = px(0.);
                }
            }
            cutouts.push(edge_strip(bounds, bar, depth(bar), insets));
        }
        if let Some(dock) = self.dock {
            let mut insets = self.depths;
            *edge_mut(&mut insets, dock) = px(0.);
            cutouts.push(edge_strip(bounds, dock, depth(dock), insets));
        }
        cutouts
    }
}

/// `bounds` without the bar's strip on `edge`.
pub fn outside_bar(bounds: Bounds<Pixels>, edge: BarEdge, depth: Pixels) -> Bounds<Pixels> {
    let mut depths = Edges::all(px(0.));
    *edge_mut(&mut depths, edge) = depth;
    frame_hole(bounds, depths)
}

/// The work area a frame `depths` deep on each edge leaves open.
pub fn frame_hole(bounds: Bounds<Pixels>, depths: Edges<Pixels>) -> Bounds<Pixels> {
    Bounds {
        origin: point(bounds.origin.x + depths.left, bounds.origin.y + depths.top),
        size: size(
            (bounds.size.width - depths.left - depths.right).max(px(0.)),
            (bounds.size.height - depths.top - depths.bottom).max(px(0.)),
        ),
    }
}

/// The strip `depth` deep along `edge` of `bounds`, shortened at each end by
/// `insets` on the two adjacent edges: where a surface on `edge` sits once
/// the compositor has laid it out beside what those edges hold.
pub fn edge_strip(
    bounds: Bounds<Pixels>,
    edge: BarEdge,
    depth: Pixels,
    insets: Edges<Pixels>,
) -> Bounds<Pixels> {
    let (left, top) = (bounds.origin.x, bounds.origin.y);
    let (width, height) = (bounds.size.width, bounds.size.height);
    let across = |a: Pixels, b: Pixels, extent: Pixels| (a, (extent - a - b).max(px(0.)));
    match edge {
        BarEdge::Top | BarEdge::Bottom => {
            let (x, w) = across(insets.left, insets.right, width);
            let y = if edge == BarEdge::Top {
                top
            } else {
                top + height - depth
            };
            Bounds::new(point(left + x, y), size(w, depth))
        }
        BarEdge::Left | BarEdge::Right => {
            let (y, h) = across(insets.top, insets.bottom, height);
            let x = if edge == BarEdge::Left {
                left
            } else {
                left + width - depth
            };
            Bounds::new(point(x, top + y), size(depth, h))
        }
    }
}

pub fn edge_mut(edges: &mut Edges<Pixels>, edge: BarEdge) -> &mut Pixels {
    match edge {
        BarEdge::Top => &mut edges.top,
        BarEdge::Right => &mut edges.right,
        BarEdge::Bottom => &mut edges.bottom,
        BarEdge::Left => &mut edges.left,
    }
}

fn rounded_rect(builder: &mut PathBuilder, rect: Bounds<Pixels>, radius: Pixels) {
    let r = radius
        .min(rect.size.width / 2.)
        .min(rect.size.height / 2.)
        .max(px(0.));
    let radii = point(r, r);
    let (left, top) = (rect.origin.x, rect.origin.y);
    let (right, bottom) = (left + rect.size.width, top + rect.size.height);

    builder.move_to(point(left + r, top));
    builder.line_to(point(right - r, top));
    builder.arc_to(radii, px(0.), false, true, point(right, top + r));
    builder.line_to(point(right, bottom - r));
    builder.arc_to(radii, px(0.), false, true, point(right - r, bottom));
    builder.line_to(point(left + r, bottom));
    builder.arc_to(radii, px(0.), false, true, point(left, bottom - r));
    builder.line_to(point(left, top + r));
    builder.arc_to(radii, px(0.), false, true, point(left + r, top));
    builder.close();
}

impl RenderOnce for ScreenFrame {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let fill_color = theme.surface_for(Surface::Frame);
        let border = self
            .sides
            .outlined(self.bar_border)
            .then_some(theme.colors().border);
        let radius = Radius::BarFrame.pixels() * self.scale;
        let sides = self.sides;
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let hole = frame_hole(bounds, sides.depths);
                if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
                    return;
                }

                // Even-odd: the hole and each cut-out, none overlapping,
                // are taken out of the whole screen.
                let mut fill = PathBuilder::fill().with_style(PathStyle::Fill(
                    FillOptions::default().with_fill_rule(FillRule::EvenOdd),
                ));
                rounded_rect(&mut fill, bounds, px(0.));
                rounded_rect(&mut fill, hole, radius);
                for cutout in &sides.cutouts(bounds) {
                    if cutout.size.width > px(0.) && cutout.size.height > px(0.) {
                        rounded_rect(&mut fill, *cutout, px(0.));
                    }
                }
                if let Ok(path) = fill.build() {
                    window.paint_path(path, fill_color);
                }

                if let Some(color) = border {
                    // Centre the hairline on the hole's edge pixel, not between two.
                    let width = border_width();
                    let half = width / 2.;
                    let line = Bounds {
                        origin: point(hole.origin.x + half, hole.origin.y + half),
                        size: size(hole.size.width - width, hole.size.height - width),
                    };
                    let mut stroke = PathBuilder::stroke(width);
                    rounded_rect(&mut stroke, line, radius - half);
                    if let Ok(path) = stroke.build() {
                        window.paint_path(path, color);
                    }
                }
            },
        )
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Bounds<Pixels> {
        Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(1000.), px(600.)),
        }
    }

    #[test]
    fn the_band_keeps_the_shell_default_within_the_display() {
        assert_eq!(band(|_| f32::INFINITY), 6.);
        assert_eq!(band(|vertical| if vertical { 4. } else { 9. }), 4.);
    }

    #[test]
    fn only_a_merged_bar_outlines_the_hole() {
        let merged = FrameSides::new(px(6.), Some((BarEdge::Top, px(36.))), None);
        let floating = FrameSides::new(px(6.), None, Some((BarEdge::Bottom, px(62.))));
        assert!(merged.outlined(true));
        assert!(!merged.outlined(false));
        assert!(!floating.outlined(true));
    }

    #[test]
    fn the_hole_is_the_screen_less_each_edges_depth() {
        let depths = Edges {
            top: px(6.),
            right: px(6.),
            bottom: px(6.),
            left: px(40.),
        };
        let hole = frame_hole(screen(), depths);
        assert_eq!(hole.origin, point(px(40.), px(6.)));
        assert_eq!(hole.size, size(px(954.), px(588.)));

        let hole = frame_hole(
            screen(),
            Edges {
                bottom: px(32.),
                ..Edges::all(px(4.))
            },
        );
        assert_eq!(hole.origin, point(px(4.), px(4.)));
        assert_eq!(hole.size, size(px(992.), px(564.)));
    }

    #[test]
    fn outside_bar_is_the_screen_minus_one_strip() {
        let rest = outside_bar(screen(), BarEdge::Top, px(48.));
        assert_eq!(rest.origin, point(px(0.), px(48.)));
        assert_eq!(rest.size, size(px(1000.), px(552.)));
    }

    /// A surface's strip is shortened by what its neighbouring edges hold.
    #[test]
    fn an_edge_strip_stops_short_of_its_neighbours() {
        let insets = Edges {
            top: px(32.),
            right: px(6.),
            bottom: px(0.),
            left: px(6.),
        };
        let dock = edge_strip(screen(), BarEdge::Bottom, px(60.), insets);
        assert_eq!(dock.origin, point(px(6.), px(540.)));
        assert_eq!(dock.size, size(px(988.), px(60.)));

        let bar = edge_strip(screen(), BarEdge::Left, px(32.), insets);
        assert_eq!(bar.origin, point(px(0.), px(32.)));
        assert_eq!(bar.size, size(px(32.), px(568.)));
    }
}
