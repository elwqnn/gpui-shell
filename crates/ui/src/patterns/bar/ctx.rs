//! What the bar hands each widget, so no widget reads the theme or picks a pixel.

use gpui::{Hsla, Pixels, px};

use super::{BarRhythm, ChipGeometry};
use crate::{IconSize, Radius, StatusColors, TextRole, Theme};

/// The role map of the bar notes `272:8089`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarInk {
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub on_chip: Hsla,
    pub chip: Hsla,
    pub hover: Hsla,
    pub divider: Hsla,
    pub launcher: Hsla,
    pub cover: Hsla,
    pub cover_glyph: Hsla,
    pub workspaces: [Hsla; 6],
    pub status: StatusColors,
}

impl BarInk {
    pub fn from_theme(theme: &Theme) -> Self {
        let colors = theme.colors();
        let palette = &theme.palette;
        Self {
            text: colors.text,
            muted: colors.text_muted,
            accent: colors.accent,
            on_accent: colors.background,
            on_chip: colors.surface_background,
            chip: colors.elevated_surface_background,
            hover: colors.element_hover,
            divider: colors.border,
            // Identity colours with no token of their own: base09, base0E, base0C.
            launcher: palette.base09,
            cover: palette.base0e,
            cover_glyph: palette.base0c,
            workspaces: [
                palette.base09,
                palette.base0c,
                palette.base0a,
                palette.base0b,
                palette.base05,
                palette.base04,
            ],
            status: colors.status,
        }
    }

    pub fn workspace(&self, n: i32) -> Hsla {
        self.workspaces[(n - 1).rem_euclid(self.workspaces.len() as i32) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarChipStyle {
    pub single: ChipGeometry,
    pub group: ChipGeometry,
    pub background: Hsla,
    pub border: Option<Hsla>,
    pub hover: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellMetrics {
    pub width: Pixels,
    pub width_active: Pixels,
    pub height: Pixels,
    pub radius: Pixels,
}

/// The sizes of the bar states `272:8088`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarMetrics {
    pub icon: IconSize,
    pub small_icon: IconSize,
    pub glyph: IconSize,
    pub logo: IconSize,
    pub launcher: Pixels,
    pub chip: Pixels,
    pub chip_ends: (Pixels, Pixels),
    pub cover: Pixels,
    pub value: TextRole,
    pub small_value: TextRole,
    pub stat_gap: Pixels,
    pub stats_gap: Pixels,
    pub item_gap: Pixels,
    pub chip_gap: Pixels,
    pub title_gap: Pixels,
    pub media_gap: Pixels,
    pub clock_gap: Pixels,
    pub battery_gap: Pixels,
    pub bell_gap: Pixels,
    pub cell_gap: Pixels,
    pub divider: Pixels,
    pub title_width: Pixels,
    pub cell: CellMetrics,
}

impl BarMetrics {
    pub fn new(vertical: bool) -> Self {
        let pick =
            |horizontal: f32, vertical_px: f32| px(if vertical { vertical_px } else { horizontal });
        Self {
            icon: IconSize::Exact(15.),
            small_icon: IconSize::Exact(13.),
            glyph: IconSize::Exact(14.),
            logo: IconSize::Exact(20.),
            launcher: px(36.),
            chip: px(24.),
            chip_ends: if vertical {
                (px(6.), px(6.))
            } else {
                (px(7.), px(9.))
            },
            cover: px(28.),
            value: if vertical {
                TextRole::ValueXs
            } else {
                TextRole::ValueMd
            },
            small_value: if vertical {
                TextRole::ValueXs
            } else {
                TextRole::ValueSm
            },
            stat_gap: pick(6., 4.),
            stats_gap: pick(14., 12.),
            item_gap: px(12.),
            chip_gap: pick(12., 8.),
            title_gap: px(10.),
            media_gap: pick(10., 8.),
            clock_gap: px(8.),
            battery_gap: pick(5., 3.),
            bell_gap: pick(4., 2.),
            cell_gap: px(2.),
            divider: px(16.),
            title_width: px(560.),
            cell: CellMetrics {
                width: px(28.),
                width_active: px(34.),
                height: px(28.),
                radius: px(14.),
            },
        }
    }
}

/// The padding at an island's two ends, as the bar states draw each widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandEnds {
    horizontal: (f32, f32),
    vertical: (f32, f32),
}

impl IslandEnds {
    pub const WORKSPACES: Self = Self::new((3., 3.), (3., 3.));
    pub const STATS: Self = Self::new((14., 14.), (12., 12.));
    pub const TITLE: Self = Self::new((16., 16.), (0., 0.));
    pub const MEDIA: Self = Self::new((4., 14.), (4., 10.));
    pub const ICONS: Self = Self::new((12., 12.), (12., 12.));
    pub const STATUS: Self = Self::new((14., 14.), (14., 14.));
    pub const CLOCK: Self = Self::new((16., 16.), (12., 12.));
    pub const CHIP: Self = Self::new((6., 6.), (6., 6.));

    pub const fn new(horizontal: (f32, f32), vertical: (f32, f32)) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }

    pub fn with_chips(mut self, start: bool, end: bool) -> Self {
        let chip = Self::CHIP;
        if start {
            self.horizontal.0 = chip.horizontal.0;
            self.vertical.0 = chip.vertical.0;
        }
        if end {
            self.horizontal.1 = chip.horizontal.1;
            self.vertical.1 = chip.vertical.1;
        }
        self
    }

    pub fn get(self, vertical: bool) -> (Pixels, Pixels) {
        let (start, end) = if vertical {
            self.vertical
        } else {
            self.horizontal
        };
        (px(start), px(end))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SegmentStyle {
    pub fill: Option<Hsla>,
    pub border: Option<Hsla>,
    pub radius: Pixels,
    pub thickness: Pixels,
    /// `None`: each widget sets its own.
    pub padding: Option<Pixels>,
    pub gap: Pixels,
    pub inset: Pixels,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BarCtx {
    pub vertical: bool,
    pub islands: bool,
    pub ink: BarInk,
    pub chip: BarChipStyle,
    pub metrics: BarMetrics,
    pub segment: SegmentStyle,
    pub rhythm: BarRhythm,
    pub end_padding: Pixels,
}

impl BarCtx {
    pub const ISLAND: Pixels = px(36.);
    pub const ISLAND_MARGIN: Pixels = px(12.);
    pub const ISLAND_GAP: Pixels = px(8.);

    pub fn islands(vertical: bool, theme: &Theme) -> Self {
        let colors = theme.colors();
        let rhythm = BarRhythm::derive(Self::ISLAND);
        let bare = ChipGeometry {
            padding_main: px(0.),
            padding_cross: px(0.),
            thickness: None,
            radius: px(0.),
            margin: px(0.),
        };
        Self {
            vertical,
            islands: true,
            ink: BarInk::from_theme(theme),
            chip: BarChipStyle {
                single: bare,
                group: bare,
                background: colors.border_transparent,
                border: None,
                hover: colors.element_hover,
            },
            metrics: BarMetrics::new(vertical),
            segment: SegmentStyle {
                fill: Some(colors.surface_background),
                border: Some(colors.border),
                radius: Radius::Full.pixels().min(Self::ISLAND / 2.),
                thickness: Self::ISLAND,
                padding: None,
                gap: Self::ISLAND_GAP,
                inset: Self::ISLAND_MARGIN,
            },
            rhythm,
            end_padding: Self::ISLAND_MARGIN,
        }
    }

    pub fn divider_color(&self) -> Hsla {
        if self.islands {
            self.ink.divider
        } else {
            self.chip.border.unwrap_or(gpui::transparent_black())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_colours_repeat_from_seven() {
        let ink = BarInk::from_theme(&Theme::default());
        assert_eq!(ink.workspace(1), ink.workspaces[0]);
        assert_eq!(ink.workspace(6), ink.workspaces[5]);
        assert_eq!(ink.workspace(7), ink.workspace(1));
        assert_eq!(ink.workspace(10), ink.workspace(4));
    }

    #[test]
    fn chip_ends_replace_only_the_chip_side() {
        let ends = IslandEnds::STATUS.with_chips(true, false);
        assert_eq!(ends.get(false), (px(6.), px(14.)));
        assert_eq!(ends.get(true), (px(6.), px(14.)));
        assert_eq!(IslandEnds::MEDIA.get(true), (px(4.), px(10.)));
    }

    #[test]
    fn islands_are_the_bar_states() {
        let ctx = BarCtx::islands(false, &Theme::default());
        assert_eq!(ctx.segment.thickness, px(36.));
        assert_eq!(ctx.segment.radius, px(18.));
        assert_eq!(ctx.segment.inset, px(12.));
        assert_eq!(ctx.segment.gap, px(8.));
        assert_eq!(ctx.metrics.cell.width_active, px(34.));
    }
}
