//! The bar's look and layout as plain data. The shell maps its config onto
//! it and the workbench holds one, so a profile changes both the same way.

use gpui::{Div, Pixels, Styled, div, px};
use serde::{Deserialize, Serialize};

use super::{
    BarChipStyle, BarCtx, BarEdge, BarInk, BarMetrics, BarRhythm, BarShape, BarSurface,
    CellMetrics, ChipGeometry, SegmentStyle,
};
use crate::{BarLook, Radius, Spacing, Theme, Tokens, border_width, dimension, inset_radius};

/// How the bar meets the screen.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
pub enum BarStyle {
    /// Flush against the screen edge.
    Attached,
    /// Inset from the screen edges with rounded corners (see `bar.floating`).
    Floating,
    /// The old spelling of an attached bar with `[frame]` enabled, its
    /// geometry under `bar.frame`. Still read; not offered.
    Frame,
    /// No bar: each entry of `start`, `center` and `end` is its own island,
    /// `size` thick. A nested list (`["Clock", "Notifications"]`) shares one.
    /// The stock look.
    #[default]
    Bubbles,
}

/// An island's corner radius under `tokens`: the surface radius, a pill at
/// most.
pub fn island_radius(tokens: &Tokens, thickness: f32) -> f32 {
    (Radius::Surface.base_in(tokens) * tokens.radius.scale).min(thickness / 2.)
}

/// The space between and around the segments widgets sit in, in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SegmentSpacing {
    pub gap: f32,
    pub inset: f32,
    pub padding: f32,
}

/// Everything the bar's look reads besides the tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarSpec {
    pub edge: BarEdge,
    pub style: BarStyle,
    /// A side of the screen frame, which draws the border in its place.
    pub framed: bool,
    /// A floating bar's distance from the screen edges in px; `None`, the
    /// theme's medium spacing.
    pub floating_gap: Option<f32>,
    pub show_border: bool,
    pub widget_background: bool,
    pub widget_border: bool,
    pub widget_stretch: bool,
}

impl Default for BarSpec {
    fn default() -> Self {
        Self {
            edge: BarEdge::Top,
            style: BarStyle::default(),
            framed: false,
            floating_gap: None,
            show_border: true,
            widget_background: true,
            widget_border: true,
            widget_stretch: false,
        }
    }
}

impl BarSpec {
    /// `floating_gap`'s upper bound, in grid units.
    pub const MAX_FLOATING_GAP: f32 = 50.;

    /// Set the keys `look` owns.
    pub fn apply(&mut self, look: &BarLook) {
        self.style = look.style;
        self.show_border = look.show_border;
        self.widget_stretch = look.widget_stretch;
        if let Some(chips) = look.chips {
            (self.widget_background, self.widget_border) = (chips, chips);
        }
    }

    /// Whether applying `look` would change nothing.
    pub fn matches(&self, look: &BarLook) -> bool {
        let mut expected = *self;
        expected.apply(look);
        expected == *self
    }

    /// The bar, or each island with `bubbles`, across in px.
    pub fn size(&self) -> f32 {
        f32::from(BarCtx::island())
    }

    /// [`Self::size`] under `tokens`.
    pub fn size_in(tokens: &Tokens) -> f32 {
        tokens.size.bar_thickness.round().max(1.) * tokens.grid.unit
    }

    /// The corner radius the bar draws under `tokens`: each island's, a
    /// floating surface's; an attached or framed bar is square.
    pub fn radius_in(&self, tokens: &Tokens) -> f32 {
        match self.style {
            BarStyle::Bubbles => island_radius(tokens, Self::size_in(tokens)),
            BarStyle::Floating => Radius::BarFloating.base_in(tokens) * tokens.radius.scale,
            BarStyle::Attached | BarStyle::Frame => 0.,
        }
    }

    /// Padding in px at the bar's two ends under `tokens`; `None` leaves it
    /// to the style.
    fn padding_in(tokens: &Tokens) -> Option<f32> {
        tokens
            .size
            .bar_padding
            .map(|units| units * tokens.grid.unit)
    }

    /// A floating bar's gap to the screen when `bar.floating.gap` is unset,
    /// read at use time so it follows the theme's spacing.
    pub fn default_floating_gap() -> f32 {
        Spacing::Medium.value()
    }

    /// A floating bar's distance from the screen edges.
    pub fn floating_gap(&self) -> f32 {
        self.floating_gap_in(&crate::tokens())
    }

    fn floating_gap_in(&self, tokens: &Tokens) -> f32 {
        let unit = tokens.grid.unit;
        // The island margin's range: an infinite gap would reach every layout sum.
        let gap = self
            .floating_gap
            .unwrap_or(Spacing::Medium.units(tokens) * unit);
        gap.max(0.).min(Self::MAX_FLOATING_GAP * unit)
    }

    /// Distance from the screen edge to the bar's far side: what the bar
    /// takes away from the rest of the output.
    pub fn depth(&self) -> f32 {
        self.depth_in(&crate::tokens())
    }

    fn depth_in(&self, tokens: &Tokens) -> f32 {
        let size = Self::size_in(tokens);
        match self.style {
            BarStyle::Floating => self.floating_gap_in(tokens) + size,
            BarStyle::Bubbles => size + self.segment_spacing_in(tokens).inset * 2.,
            BarStyle::Attached | BarStyle::Frame => size,
        }
    }

    /// The floating gap and the window thickness on a display whose
    /// exclusive zones may take `half` px across: together never more than
    /// `half`.
    pub fn fit(&self, half: f32) -> (f32, f32) {
        self.fit_in(half, &crate::tokens())
    }

    /// [`Self::fit`] under `tokens`, for a preview of another theme.
    pub fn fit_in(&self, half: f32, tokens: &Tokens) -> (f32, f32) {
        let gap = match self.style {
            BarStyle::Floating => self.floating_gap_in(tokens).min(half / 2.),
            BarStyle::Attached | BarStyle::Frame | BarStyle::Bubbles => 0.,
        };
        // Islands carry their margin inside a transparent window.
        let thickness = match self.style {
            BarStyle::Bubbles => self.depth_in(tokens),
            BarStyle::Attached | BarStyle::Frame | BarStyle::Floating => Self::size_in(tokens),
        };
        (gap, thickness.clamp(1., (half - gap).max(1.)))
    }

    /// The segment spacing for this style: `bubbles` islands keep their
    /// gap and margin tokens, every other style sits flush. A stretched bar
    /// has no chip chrome to tell entries apart, so its segments keep a
    /// breath of padding at their ends unless the theme sets one.
    pub(crate) fn segment_spacing(&self) -> SegmentSpacing {
        self.segment_spacing_in(&crate::tokens())
    }

    fn segment_spacing_in(&self, tokens: &Tokens) -> SegmentSpacing {
        let (size, unit) = (&tokens.size, tokens.grid.unit);
        let (gap, inset) = match self.style {
            BarStyle::Bubbles => (size.bar_island_gap * unit, size.bar_island_margin * unit),
            BarStyle::Attached | BarStyle::Floating | BarStyle::Frame => (0., 0.),
        };
        let padding = match size.bar_segment_padding {
            Some(units) => units * unit,
            None if self.widget_stretch => f32::from(Self::rhythm_in(tokens).breath),
            None => 0.,
        };
        SegmentSpacing {
            gap,
            inset,
            padding,
        }
    }

    /// Px the bar's own hairline takes off its thickness: one edge when
    /// attached, both when floating; the frame draws its own and bubbles
    /// move the border onto the segments.
    fn border_thickness(&self) -> f32 {
        let edges = match self.style {
            _ if !self.show_border => 0.,
            BarStyle::Attached => 1.,
            BarStyle::Floating => 2.,
            BarStyle::Frame | BarStyle::Bubbles => 0.,
        };
        edges * f32::from(border_width())
    }

    /// What a segment gets across the bar: the size minus the bar's border,
    /// its edge padding and the segment inset on both sides. Explicit, so a
    /// stretched chip or a square workspace cell is exact rather than
    /// "fill whatever is left".
    pub(crate) fn segment_thickness(&self, tokens: &Tokens) -> f32 {
        let size = Self::size_in(tokens);
        if self.style == BarStyle::Bubbles {
            return size;
        }
        let edge = if self.edge.is_vertical() {
            f32::from(BarSurface::vertical_edge_padding()) * 2.
        } else {
            0.
        };
        let inset = self.segment_spacing_in(tokens).inset * 2.;
        (size - self.border_thickness() - edge - inset).max(0.)
    }

    /// The spacing grid everything in and around the bar is laid out on,
    /// from the size itself: hairlines draw over it, so chips stay on the
    /// grid whatever the border.
    pub(crate) fn rhythm(&self) -> BarRhythm {
        Self::rhythm_in(&crate::tokens())
    }

    fn rhythm_in(tokens: &Tokens) -> BarRhythm {
        BarRhythm::derive(px(Self::size_in(tokens)))
    }

    /// How far a panel opened from the bar sits from it and from the screen
    /// edges: a floating bar's gap, an island's margin, otherwise one
    /// breath of the bar's rhythm.
    pub fn panel_gap(&self) -> f32 {
        match self.style {
            BarStyle::Floating => self.floating_gap(),
            BarStyle::Bubbles => f32::from(BarCtx::island_margin()),
            BarStyle::Attached | BarStyle::Frame => f32::from(self.rhythm().breath),
        }
    }

    /// The part of [`Self::panel_gap`] past the bar layer, which already
    /// holds the inset under the islands.
    pub fn panel_drop(&self) -> f32 {
        match self.style {
            BarStyle::Bubbles => (self.panel_gap() - self.segment_spacing().inset).max(0.),
            BarStyle::Attached | BarStyle::Floating | BarStyle::Frame => self.panel_gap(),
        }
    }

    /// How the bar meets the screen. A side of the screen frame draws no
    /// hairline of its own: the frame outlines the whole work area.
    pub fn shape(&self, tokens: &Tokens) -> BarShape {
        match self.style {
            BarStyle::Attached | BarStyle::Frame if self.framed => BarShape::Framed,
            BarStyle::Attached | BarStyle::Frame => BarShape::Attached,
            BarStyle::Bubbles => BarShape::Islands,
            BarStyle::Floating => BarShape::Floating {
                radius: px(self.radius_in(tokens)),
            },
        }
    }

    /// The bar's layer window, at `scale`, on a screen whose frame strips
    /// are `band` deep: flush with its edge as a frame side, else its gap
    /// in past the strips.
    pub fn window(&self, band: Pixels, scale: f32) -> Div {
        self.window_in(band, scale, &crate::tokens())
    }

    /// [`Self::window`] under `tokens`.
    pub fn window_in(&self, band: Pixels, scale: f32, tokens: &Tokens) -> Div {
        let (gap, thickness) = self.fit_in(f32::INFINITY, tokens);
        let (gap, thickness) = (px(gap * scale), px(thickness * scale));
        let (out, along) = if self.framed {
            (px(0.), band)
        } else {
            (band + gap, band + gap)
        };
        let window = div().absolute();
        match self.edge {
            BarEdge::Top => window.top(out).left(along).right(along).h(thickness),
            BarEdge::Bottom => window.bottom(out).left(along).right(along).h(thickness),
            BarEdge::Left => window.left(out).top(along).bottom(along).w(thickness),
            BarEdge::Right => window.right(out).top(along).bottom(along).w(thickness),
        }
    }

    /// The bar's surface for `ctx` under `tokens`, without its sections.
    pub fn surface(&self, ctx: &BarCtx, tokens: &Tokens) -> BarSurface {
        BarSurface::new(self.edge)
            .shape(self.shape(tokens).scaled(ctx.scale))
            .border(self.show_border)
            .padding(ctx.end_padding)
            .inset(ctx.segment.inset)
            .segment_gap(ctx.segment.gap)
    }

    /// What the bar hands its widgets.
    pub fn ctx(&self, theme: &Theme) -> BarCtx {
        if self.style == BarStyle::Bubbles {
            self.island_ctx(theme, px(self.segment_thickness(theme.tokens())))
        } else {
            self.chip_ctx(theme)
        }
    }

    fn island_ctx(&self, theme: &Theme, thickness: Pixels) -> BarCtx {
        let (colors, tokens) = (theme.colors(), theme.tokens());
        let spacing = self.segment_spacing_in(tokens);
        let mut ctx = BarCtx::islands(self.edge.is_vertical(), theme);
        ctx.segment = SegmentStyle {
            fill: Some(theme.surface_for(crate::Surface::Bar)),
            border: self.show_border.then_some(colors.border),
            radius: px(island_radius(theme.tokens(), f32::from(thickness))),
            thickness,
            padding: tokens
                .size
                .bar_segment_padding
                .map(|units| px(units * tokens.grid.unit)),
            gap: px(spacing.gap),
            inset: px(spacing.inset),
        };
        ctx.end_padding = px(Self::padding_in(tokens).unwrap_or(spacing.inset).max(0.));
        // The design margins around each part, kept in an island thinner than 36.
        let fit = |size: Pixels, margin: Spacing| size.min(thickness - margin.pixels()).max(px(0.));
        let cell = fit(ctx.metrics.cell.height, Spacing::Medium);
        let cell_radius = ctx.inner_radius(cell);
        let metrics = &mut ctx.metrics;
        metrics.launcher = thickness;
        metrics.chip = fit(metrics.chip, Spacing::Large);
        metrics.cover = fit(metrics.cover, Spacing::Medium);
        metrics.cell = CellMetrics {
            width: cell,
            width_active: cell + metrics.cell.width_active - metrics.cell.width,
            height: cell,
            radius: cell_radius,
        };
        ctx
    }

    fn chip_ctx(&self, theme: &Theme) -> BarCtx {
        let vertical = self.edge.is_vertical();
        let (colors, tokens) = (theme.colors(), theme.tokens());
        let spacing = self.segment_spacing_in(tokens);
        let thickness = px(self.segment_thickness(tokens));
        let segment = SegmentStyle {
            fill: None,
            border: None,
            // Never drawn: a chip bar's segments have no fill or border.
            radius: Radius::Full.pixels().min(thickness / 2.),
            thickness,
            padding: Some(px(spacing.padding)),
            gap: px(spacing.gap),
            inset: px(spacing.inset),
        };
        // From the bar, not the segment: an inset must not shrink the chips.
        let rhythm = Self::rhythm_in(tokens);
        let chip_radius = match self.style {
            BarStyle::Floating => {
                inset_radius(Radius::BarFloating.pixels(), rhythm.breath + segment.inset)
            }
            BarStyle::Attached | BarStyle::Frame | BarStyle::Bubbles => Radius::Large.pixels(),
        };
        let bare = !self.widget_background && !self.widget_border;
        let geometry = |grouped: bool| {
            let mut chip = if self.widget_stretch {
                ChipGeometry::stretched(&rhythm, grouped, chip_radius)
            } else {
                ChipGeometry::derive(&rhythm, grouped, chip_radius)
            };
            chip.thickness = chip.thickness.map(|t| t.min(segment.thickness));
            if self.widget_stretch && grouped {
                chip.padding_main = px(0.);
            } else if bare {
                // Nothing draws the chip, so its ends would only read as a gap.
                chip.padding_main = rhythm.unit;
            }
            chip
        };
        let mut metrics = BarMetrics::new(vertical);
        metrics.cell = cell(&rhythm, chip_radius);
        metrics.cell_gap = rhythm.breath;
        if self.widget_stretch {
            // Square cells as tall as the segment, a hairline apart.
            metrics.cell = CellMetrics {
                width: segment.thickness,
                width_active: segment.thickness,
                height: segment.thickness,
                radius: chip_radius,
            };
            metrics.cell_gap = border_width();
        }
        let end_padding = match Self::padding_in(tokens) {
            Some(padding) => px(padding.max(0.)),
            None if self.widget_stretch => px(0.),
            None => rhythm.unit,
        };
        let mut ink = BarInk::from_theme(theme);
        if self.widget_background {
            // One step above the base02 chip, so cells and the bell disc show.
            ink.hover = colors.element_active;
            ink.chip = colors.element_active;
        }
        BarCtx {
            vertical,
            islands: false,
            ink,
            chip: BarChipStyle {
                single: geometry(false),
                group: geometry(true),
                background: if self.widget_background {
                    colors.elevated_surface_background
                } else {
                    colors.border_transparent
                },
                border: self.widget_border.then_some(if vertical {
                    colors.border_variant
                } else {
                    colors.border
                }),
                hover: if self.widget_background {
                    colors.element_active
                } else {
                    colors.element_hover
                },
            },
            metrics,
            segment,
            rhythm,
            end_padding,
            scale: 1.,
        }
    }
}

/// A workspace cell a unit inside its chip, concentric with it; the active
/// one grows by as much as the stock island's.
fn cell(rhythm: &BarRhythm, chip_radius: Pixels) -> CellMetrics {
    let side = (rhythm.chip() - rhythm.unit * 2.).max(px(0.));
    let grow = dimension(|s| s.control_xlarge) - dimension(|s| s.control_medium);
    CellMetrics {
        width: side,
        width_active: side + grow,
        height: side,
        radius: inset_radius(chip_radius, rhythm.unit),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attached() -> BarSpec {
        BarSpec {
            style: BarStyle::Attached,
            show_border: false,
            ..Default::default()
        }
    }

    fn profile(name: &str) -> &'static crate::Profile {
        crate::profiles().iter().find(|p| p.name == name).unwrap()
    }

    /// A bar without widget chrome hands out invisible fills, not missing
    /// ones, so a widget never has to special-case it.
    #[test]
    fn chrome_toggles_only_change_colours() {
        let theme = Theme::default();
        let plain = BarSpec {
            widget_background: false,
            widget_border: false,
            ..attached()
        }
        .ctx(&theme);
        assert_eq!(plain.chip.background.a, 0.0);
        assert_eq!(plain.chip.border, None);
        assert_eq!(plain.divider_color().a, 0.0);
        assert!(attached().ctx(&theme).chip.border.is_some());
    }

    /// Cell hovers and the bell disc sit on the chip fill, so they must differ from it.
    #[test]
    fn inner_fills_stand_out_from_the_chip() {
        let theme = Theme::default();
        let ctx = attached().ctx(&theme);
        assert_ne!(ctx.ink.hover, ctx.chip.background);
        assert_ne!(ctx.ink.chip, ctx.chip.background);
        assert_eq!(ctx.ink.hover, ctx.chip.hover);
        let islands = BarSpec::default().ctx(&theme);
        assert_eq!(islands.ink, BarInk::from_theme(&theme));
    }

    /// Chips and cells of a chip bar stay on the grid: a 36 px bar holds
    /// 28 px chips and 24 px cells.
    #[test]
    fn chips_sit_on_the_grid() {
        let ctx = attached().ctx(&Theme::default());
        assert_eq!(ctx.chip.single.thickness, Some(px(28.)));
        assert_eq!(ctx.metrics.cell.height, px(24.));
        assert_eq!(ctx.metrics.cell.width_active, px(32.));
        assert_eq!(ctx.end_padding, px(2.));
    }

    /// Corners nest: a chip in a floating bar is the bar's radius minus the
    /// breath around it; a cell is a unit tighter than its chip.
    #[test]
    fn radii_are_concentric() {
        let floating = BarSpec {
            style: BarStyle::Floating,
            ..attached()
        }
        .ctx(&Theme::default());
        let bar_radius = floating.segment.inset + floating.rhythm.breath;
        assert_eq!(
            floating.chip.single.radius,
            Radius::BarFloating.pixels() - bar_radius
        );
        assert_eq!(
            floating.metrics.cell.radius,
            floating.chip.single.radius - floating.rhythm.unit
        );
    }

    /// A thin island keeps the design margins around its parts.
    #[test]
    fn thin_islands_shrink_their_parts() {
        let theme = Theme::default();
        let stock = BarSpec::default().ctx(&theme);
        assert_eq!(stock.metrics.chip, px(24.));
        assert_eq!(stock.metrics.cell.width_active, px(36.));

        let thin = BarSpec::default().island_ctx(&theme, px(32.));
        assert_eq!(thin.metrics.launcher, px(32.));
        assert_eq!(thin.metrics.chip, px(20.));
        assert_eq!(thin.metrics.cover, px(24.));
        assert_eq!(
            (thin.metrics.cell.height, thin.metrics.cell.width_active),
            (px(24.), px(32.))
        );
    }

    /// The stock bar is the islands of the bar states; other styles keep
    /// their segments invisible.
    #[test]
    fn only_bubbles_paint_islands() {
        let theme = Theme::default();
        let stock = BarSpec::default().ctx(&theme);
        assert!(stock.islands);
        assert_eq!(stock.segment.thickness, px(36.));
        assert_eq!(stock.segment.radius, px(18.));
        assert_eq!(stock.segment.fill, Some(theme.colors().surface_background));
        assert_eq!(stock.segment.border, Some(theme.colors().border));
        assert_eq!((stock.segment.gap, stock.segment.inset), (px(8.), px(12.)));
        assert_eq!(stock.end_padding, px(12.));
        assert_eq!(stock.segment.padding, None);

        let floating = BarSpec {
            style: BarStyle::Floating,
            ..attached()
        }
        .ctx(&theme);
        assert!(!floating.islands);
        assert_eq!(floating.segment.fill, None);
        assert_eq!(floating.segment.border, None);
    }

    /// Stretched chips fill the segment with no margin and the workspace
    /// cells become touching squares of the same thickness.
    #[test]
    fn stretch_fills_the_segment() {
        let bar = BarSpec {
            widget_stretch: true,
            ..attached()
        };
        let ctx = bar.ctx(&Theme::default());
        let thickness = px(bar.size());
        assert_eq!(ctx.chip.single.thickness, Some(thickness));
        assert_eq!(ctx.chip.single.margin, px(0.));
        assert_eq!(ctx.metrics.cell.width_active, thickness);
        assert_eq!(ctx.metrics.cell_gap, px(1.));
        assert_eq!(ctx.end_padding, px(0.));
    }

    /// The default spec is the stock islands, and every story that renders
    /// it gets the same ctx as the shell's stock config.
    #[test]
    fn the_default_ctx_is_the_islands() {
        let theme = Theme::default();
        let spec = BarSpec::default();
        assert_eq!(spec.shape(&crate::tokens()), BarShape::Islands);
        assert_eq!(spec.fit(f32::INFINITY), (0., 60.));
        let ctx = spec.ctx(&theme);
        let mut islands = BarCtx::islands(false, &theme);
        islands.segment.fill = Some(theme.surface_for(crate::Surface::Bar));
        assert_eq!(ctx, islands);
    }

    /// Blocky's bar half is an attached flush bar: square stretched chips
    /// with no chrome, no end padding and no hairline. Its tokens (square
    /// corners, no bar padding) are the theme's, so tests see the defaults.
    #[test]
    fn the_blocky_ctx_is_flush() {
        let mut spec = BarSpec::default();
        spec.apply(&profile("Blocky").bar);
        assert_eq!(spec.shape(&crate::tokens()), BarShape::Attached);
        assert_eq!(spec.fit(f32::INFINITY), (0., 36.));
        assert_eq!(spec.segment_thickness(&crate::tokens()), spec.size());
        assert_eq!(
            spec.segment_spacing().padding,
            f32::from(spec.rhythm().breath)
        );
        let ctx = spec.ctx(&Theme::default());
        assert!(!ctx.islands);
        assert_eq!(ctx.segment.thickness, px(36.));
        assert_eq!(ctx.segment.padding, Some(px(4.)));
        assert_eq!((ctx.segment.gap, ctx.segment.inset), (px(0.), px(0.)));
        assert_eq!(ctx.end_padding, px(0.));
        assert_eq!(ctx.chip.single.thickness, Some(px(36.)));
        assert_eq!(ctx.chip.single.margin, px(0.));
        assert_eq!(ctx.chip.group.padding_main, px(0.));
        assert_eq!(ctx.chip.background.a, 0.0);
        assert_eq!(ctx.chip.border, None);
        assert_eq!(ctx.metrics.cell.height, px(36.));
        assert_eq!(ctx.metrics.cell_gap, px(1.));
    }

    /// Islands round to the surface radius, a pill at most: the stock 20 px
    /// caps at 18, Sharp's 2 units are 8 px and Blocky's zero scale is square.
    #[test]
    fn islands_follow_the_surface_radius() {
        let radius = |name: &str| {
            let tokens = (profile(name).tokens)();
            island_radius(&tokens, BarSpec::size_in(&tokens))
        };
        assert_eq!(radius("Floating"), 18.);
        assert_eq!(radius("Sharp"), 8.);
        assert_eq!(radius("Blocky"), 0.);

        // `radius_in` is what the ctx and the surface draw.
        let tokens = crate::tokens();
        let stock = BarSpec::default();
        assert_eq!(stock.ctx(&Theme::default()).segment.radius, px(18.));
        assert_eq!(
            px(stock.radius_in(&tokens)),
            stock.ctx(&Theme::default()).segment.radius
        );
        let floating = BarSpec {
            style: BarStyle::Floating,
            ..stock
        };
        assert_eq!(
            floating.shape(&tokens),
            BarShape::Floating {
                radius: px(floating.radius_in(&tokens))
            }
        );
        assert_eq!(attached().radius_in(&tokens), 0.);
    }

    /// A profile's preview draws the corners of the theme it is given, not
    /// the live one: Blocky square, Sharp round, Floating a pill.
    #[test]
    fn a_preview_follows_its_themes_radius() {
        let preview = |name: &str| {
            let profile = profile(name);
            let mut spec = BarSpec::default();
            spec.apply(&profile.bar);
            let mut theme = Theme::default();
            theme.set_token_file((profile.tokens)().to_partial());
            (spec, theme)
        };
        let (blocky, theme) = preview("Blocky");
        assert_eq!(blocky.shape(theme.tokens()), BarShape::Attached);
        let floating = BarSpec {
            style: BarStyle::Floating,
            ..blocky
        };
        let radius = px(0.);
        assert_eq!(
            floating.shape(theme.tokens()),
            BarShape::Floating { radius }
        );
        let (sharp, theme) = preview("Sharp");
        assert_eq!(sharp.ctx(&theme).segment.radius, px(8.));
        let (stock, theme) = preview("Floating");
        assert_eq!(stock.ctx(&theme).segment.radius, px(18.));
    }

    /// A preview sizes its islands from the theme it is given, not the live one.
    #[test]
    fn a_preview_follows_its_themes_island_size() {
        let mut tokens = Tokens::default();
        (tokens.size.bar_thickness, tokens.size.bar_island_gap) = (12., 4.);
        tokens.size.bar_island_margin = 5.;
        let mut theme = Theme::default();
        theme.set_token_file(tokens.to_partial());
        let unit = theme.tokens().grid.unit;
        let spec = BarSpec::default();
        let ctx = spec.ctx(&theme);
        assert_eq!(ctx.segment.thickness, px(12. * unit));
        assert_eq!(ctx.segment.gap, px(4. * unit));
        assert_eq!(ctx.end_padding, px(5. * unit));
        let (_, thickness) = spec.fit_in(f32::INFINITY, theme.tokens());
        assert_eq!(thickness, (12. + 2. * 5.) * unit);
    }

    /// Parts in an island nest in its corner: pills at the stock radius,
    /// tighter under a smaller one.
    #[test]
    fn island_parts_nest_in_its_corner() {
        let mut ctx = BarSpec::default().ctx(&Theme::default());
        assert_eq!(ctx.metrics.cell.radius, ctx.metrics.cell.height / 2.);
        assert_eq!(ctx.inner_radius(px(24.)), px(12.));
        assert_eq!(ctx.inner_radius(ctx.segment.thickness), ctx.segment.radius);
        ctx.segment.radius = px(8.);
        assert_eq!(ctx.inner_radius(px(24.)), px(2.));
        assert_eq!(ctx.inner_radius(px(20.)), px(0.));
        // A chip bar's parts stay pills.
        assert_eq!(
            attached().ctx(&Theme::default()).inner_radius(px(24.)),
            px(12.)
        );
    }

    #[test]
    fn profiles_map_their_bar_once() {
        let floating = profile("Floating");
        assert!(BarSpec::default().matches(&floating.bar));
        let mut spec = BarSpec::default();
        spec.apply(&profile("Blocky").bar);
        assert!(!spec.matches(&floating.bar));
        assert_eq!(spec.style, BarStyle::Attached);
        assert!(!spec.widget_background && !spec.widget_border && spec.widget_stretch);
        // Islands leave the chip keys alone: they draw no chips.
        let mut islands = spec;
        islands.apply(&floating.bar);
        assert!(!islands.widget_background && !islands.widget_border);
    }

    #[test]
    fn a_floating_bar_takes_its_gap_from_the_output() {
        let bar = BarSpec {
            style: BarStyle::Floating,
            ..BarSpec::default()
        };
        assert_eq!(bar.depth(), bar.size() + bar.floating_gap());
    }

    /// The gap stays in the island margin's range, and gap and window
    /// together never take more than the display allows.
    #[test]
    fn a_floating_bar_fits_its_display() {
        let mut bar = BarSpec {
            style: BarStyle::Floating,
            ..BarSpec::default()
        };
        let unit = crate::tokens().grid.unit;
        bar.floating_gap = Some(f32::INFINITY);
        assert_eq!(bar.floating_gap(), BarSpec::MAX_FLOATING_GAP * unit);
        bar.floating_gap = Some(f32::NAN);
        assert_eq!(bar.floating_gap(), 0.);
        bar.floating_gap = Some(20.);
        assert_eq!(bar.fit(1000.), (20., bar.size()));
        assert_eq!(bar.fit(30.), (15., 15.));
    }

    #[test]
    fn a_panel_opens_12_px_under_an_island() {
        let islands = BarSpec::default();
        assert_eq!(islands.panel_gap(), 12.);
        assert_eq!(islands.panel_drop(), 0.);
        let attached = BarSpec {
            style: BarStyle::Attached,
            ..BarSpec::default()
        };
        assert_eq!(attached.panel_drop(), attached.panel_gap());
    }

    /// Islands keep their gap and margin tokens; flush styles drop them.
    #[test]
    fn segment_spacing_follows_the_style() {
        let spacing = BarSpec::default().segment_spacing();
        assert_eq!(spacing.gap, f32::from(BarCtx::island_gap()));
        assert_eq!(spacing.inset, f32::from(BarCtx::island_margin()));
        assert_eq!(spacing.padding, 0.0);

        let spacing = BarSpec {
            style: BarStyle::Floating,
            ..Default::default()
        }
        .segment_spacing();
        assert_eq!(
            (spacing.gap, spacing.inset, spacing.padding),
            (0.0, 0.0, 0.0)
        );

        // Flush segments still pad their ends by a breath when stretched,
        // so entries read as blocks without colour fills.
        let stretched = BarSpec {
            widget_stretch: true,
            ..attached()
        };
        assert_eq!(
            stretched.segment_spacing().padding,
            f32::from(stretched.rhythm().breath)
        );
    }

    /// The thickness handed to a segment is what the bar has left after its
    /// own hairline and the inset, so a stretched chip never overflows.
    #[test]
    fn segment_thickness_subtracts_border_and_inset() {
        let attached = BarSpec {
            show_border: true,
            ..attached()
        };
        assert_eq!(attached.size(), 36.0);
        assert_eq!(attached.segment_thickness(&crate::tokens()), 35.0);

        let borderless = BarSpec {
            show_border: false,
            ..attached
        };
        assert_eq!(borderless.segment_thickness(&crate::tokens()), 36.0);

        let floating = BarSpec {
            style: BarStyle::Floating,
            ..attached
        };
        assert_eq!(floating.segment_thickness(&crate::tokens()), 34.0);

        // Islands are `size` thick; the margin sits outside them.
        let bubbles = BarSpec {
            style: BarStyle::Bubbles,
            ..attached
        };
        assert_eq!(bubbles.segment_thickness(&crate::tokens()), 36.0);
        assert_eq!(bubbles.depth(), 36.0 + 2.0 * 12.0);

        let vertical = BarSpec {
            edge: BarEdge::Left,
            ..attached
        };
        assert_eq!(
            vertical.segment_thickness(&crate::tokens()),
            36.0 - 1.0 - 2.0
        );
    }

    #[test]
    fn a_frame_side_draws_no_hairline() {
        let framed = BarSpec {
            framed: true,
            ..attached()
        };
        assert_eq!(framed.shape(&crate::tokens()), BarShape::Framed);
        assert_eq!(attached().shape(&crate::tokens()), BarShape::Attached);
        // Islands and floating bars are never a frame side.
        let bubbles = BarSpec {
            framed: true,
            ..BarSpec::default()
        };
        assert_eq!(bubbles.shape(&crate::tokens()), BarShape::Islands);
    }

    /// The `;cfg` miniatures scale every extent of the shell's ctx and shape.
    #[test]
    fn a_scale_reaches_every_extent() {
        let extents = |ctx: &BarCtx| {
            let mut out = vec![ctx.scale];
            for chip in [ctx.chip.single, ctx.chip.group] {
                out.extend(
                    [
                        chip.padding_main,
                        chip.padding_cross,
                        chip.radius,
                        chip.margin,
                    ]
                    .map(f32::from),
                );
                out.extend(chip.thickness.map(f32::from));
            }
            let segment = &ctx.segment;
            out.extend(
                [
                    segment.radius,
                    segment.thickness,
                    segment.gap,
                    segment.inset,
                ]
                .map(f32::from),
            );
            out.extend(segment.padding.map(f32::from));
            let metrics = &ctx.metrics;
            out.extend(
                [
                    ctx.end_padding,
                    metrics.divider,
                    metrics.item_gap,
                    metrics.chip_gap,
                ]
                .map(f32::from),
            );
            out
        };
        let theme = Theme::default();
        for style in [
            BarStyle::Attached,
            BarStyle::Floating,
            BarStyle::Frame,
            BarStyle::Bubbles,
        ] {
            let spec = BarSpec {
                style,
                ..BarSpec::default()
            };
            let ctx = spec.ctx(&theme);
            let half = ctx.clone().scaled(0.5);
            let want: Vec<f32> = extents(&ctx).iter().map(|extent| extent * 0.5).collect();
            assert_eq!(extents(&half), want, "{style:?}");
            assert_eq!(half.ink, ctx.ink, "{style:?}: a scale leaves the colours");
            if let BarShape::Floating { radius } = spec.shape(theme.tokens()) {
                assert!(radius > px(0.));
                assert_eq!(
                    spec.shape(theme.tokens()).scaled(0.5),
                    BarShape::Floating {
                        radius: radius * 0.5
                    }
                );
            }
        }
        let ctx = BarSpec::default().ctx(&theme);
        assert_eq!(ctx.clone().scaled(1.), ctx);
    }
}
