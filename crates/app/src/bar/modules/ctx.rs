//! The [`BarCtx`] a bar hands its widgets, from the config and the theme.

use gpui::{Pixels, px};
use ui::patterns::{
    BarChipStyle, BarCtx, BarInk, BarMetrics, BarRhythm, CellMetrics, ChipGeometry, SegmentStyle,
};
use ui::{IconSize, Radius, Theme, inset_radius};

use crate::bar::config::{BarConfig, BarStyle};

impl BarConfig {
    pub fn ctx(&self, theme: &Theme) -> BarCtx {
        if self.style == BarStyle::Bubbles {
            self.island_ctx(theme)
        } else {
            self.chip_ctx(theme)
        }
    }

    fn island_ctx(&self, theme: &Theme) -> BarCtx {
        let colors = theme.colors();
        let spacing = self.segment_spacing();
        let thickness = px(self.segment_thickness());
        let mut ctx = BarCtx::islands(self.is_vertical(), theme);
        ctx.segment = SegmentStyle {
            fill: Some(theme.surface(self.opacity)),
            border: self.show_border.then_some(colors.border),
            radius: Radius::Full.pixels().min(thickness / 2.),
            thickness,
            padding: self.segments.padding.map(|padding| px(padding.max(0.))),
            gap: px(spacing.gap),
            inset: px(spacing.inset),
        };
        ctx.end_padding = px(self.padding.unwrap_or(spacing.inset).max(0.));
        // The design margins around each part, kept in an island thinner than 36.
        let fit = |size: Pixels, margin: f32| size.min(thickness - px(margin)).max(px(0.));
        let metrics = &mut ctx.metrics;
        metrics.launcher = thickness;
        metrics.chip = fit(metrics.chip, 12.);
        metrics.small_icon = IconSize::Exact(13f32.min(f32::from(metrics.chip)));
        metrics.cover = fit(metrics.cover, 8.);
        let cell = fit(metrics.cell.height, 8.);
        metrics.cell = CellMetrics {
            width: cell,
            width_active: cell + metrics.cell.width_active - metrics.cell.width,
            height: cell,
            radius: cell / 2.,
        };
        ctx
    }

    fn chip_ctx(&self, theme: &Theme) -> BarCtx {
        let vertical = self.is_vertical();
        let colors = theme.colors();
        let spacing = self.segment_spacing();
        let thickness = px(self.segment_thickness());
        let segment = SegmentStyle {
            fill: None,
            border: None,
            radius: Radius::Full.pixels().min(thickness / 2.),
            thickness,
            padding: Some(px(spacing.padding)),
            gap: px(spacing.gap),
            inset: px(spacing.inset),
        };
        // From the bar, not the segment: an inset must not shrink the chips.
        let rhythm = self.rhythm();
        let chip_radius = match self.style {
            BarStyle::Floating => {
                inset_radius(self.floating.radius(), rhythm.breath + segment.inset)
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
            metrics.cell_gap = px(1.);
        }
        let end_padding = match self.padding {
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
        }
    }
}

/// A workspace cell a unit inside its chip, concentric with it.
fn cell(rhythm: &BarRhythm, chip_radius: Pixels) -> CellMetrics {
    let side = (rhythm.chip() - rhythm.unit * 2.).max(px(0.));
    CellMetrics {
        width: side,
        width_active: px((f32::from(side) * 1.4).round()),
        height: side,
        radius: inset_radius(chip_radius, rhythm.unit),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::config::BarPosition;

    fn attached(size: f32) -> BarConfig {
        BarConfig {
            style: BarStyle::Attached,
            position: BarPosition::Top,
            size,
            show_border: false,
            widget_background: true,
            widget_border: true,
            ..Default::default()
        }
    }

    /// A bar without widget chrome hands out invisible fills, not missing
    /// ones, so a widget never has to special-case it.
    #[test]
    fn chrome_toggles_only_change_colours() {
        let theme = Theme::default();
        let plain = BarConfig {
            widget_background: false,
            widget_border: false,
            ..attached(32.)
        }
        .ctx(&theme);
        assert_eq!(plain.chip.background.a, 0.0);
        assert_eq!(plain.chip.border, None);
        assert_eq!(plain.divider_color().a, 0.0);
        assert!(attached(32.).ctx(&theme).chip.border.is_some());
    }

    /// Cell hovers and the bell disc sit on the chip fill, so they must differ from it.
    #[test]
    fn inner_fills_stand_out_from_the_chip() {
        let theme = Theme::default();
        let ctx = attached(32.).ctx(&theme);
        assert_ne!(ctx.ink.hover, ctx.chip.background);
        assert_ne!(ctx.ink.chip, ctx.chip.background);
        assert_eq!(ctx.ink.hover, ctx.chip.hover);
        let islands = BarConfig::default().ctx(&theme);
        assert_eq!(islands.ink, BarInk::from_theme(&theme));
    }

    /// Chips and cells scale with a chip bar.
    #[test]
    fn chips_follow_the_bar_size() {
        let theme = Theme::default();
        let small = attached(32.).ctx(&theme);
        let large = attached(64.).ctx(&theme);
        assert_eq!(small.chip.single.thickness, Some(px(24.)));
        assert_eq!(small.metrics.cell.height, px(20.));
        assert_eq!(small.end_padding, px(2.));
        assert_eq!(large.chip.single.thickness, Some(px(48.)));
        assert_eq!(large.metrics.cell.height, px(40.));
    }

    /// Corners nest: a chip in a floating bar is the bar's radius minus the
    /// breath around it; a cell is a unit tighter than its chip.
    #[test]
    fn radii_are_concentric() {
        let floating = BarConfig {
            style: BarStyle::Floating,
            ..attached(32.)
        }
        .ctx(&Theme::default());
        let bar_radius = floating.segment.inset + floating.rhythm.breath;
        assert_eq!(
            floating.chip.single.radius,
            Radius::XLarge.pixels() - bar_radius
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
        let stock = BarConfig::default().ctx(&theme);
        assert_eq!(stock.metrics.chip, px(24.));
        assert_eq!(stock.metrics.cell.width_active, px(36.));

        let thin = BarConfig {
            size: 32.,
            ..Default::default()
        }
        .ctx(&theme);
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
        let stock = BarConfig::default().ctx(&theme);
        assert!(stock.islands);
        assert_eq!(stock.segment.thickness, px(36.));
        assert_eq!(stock.segment.radius, px(18.));
        assert_eq!(stock.segment.fill, Some(theme.colors().surface_background));
        assert_eq!(stock.segment.border, Some(theme.colors().border));
        assert_eq!((stock.segment.gap, stock.segment.inset), (px(8.), px(12.)));
        assert_eq!(stock.end_padding, px(12.));
        assert_eq!(stock.segment.padding, None);

        let floating = BarConfig {
            style: BarStyle::Floating,
            ..attached(32.)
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
        let bar = BarConfig {
            widget_stretch: true,
            ..attached(32.)
        };
        let ctx = bar.ctx(&Theme::default());
        let thickness = px(bar.size);
        assert_eq!(ctx.chip.single.thickness, Some(thickness));
        assert_eq!(ctx.chip.single.margin, px(0.));
        assert_eq!(ctx.metrics.cell.width_active, thickness);
        assert_eq!(ctx.metrics.cell_gap, px(1.));
        assert_eq!(ctx.end_padding, px(0.));
    }
}
