//! What the bar hands each widget, so no widget reads the theme or picks a pixel.

use gpui::{Hsla, Pixels, px};

use super::{BarRhythm, ChipGeometry};
use crate::theme::dimension;
use crate::{IconSize, Level, Spacing, TextRole, Theme, inset_radius};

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
    pub success: Hsla,
    pub warning: Hsla,
    pub error: Hsla,
}

impl BarInk {
    pub fn from_theme(theme: &Theme) -> Self {
        let colors = theme.colors();
        let state = &theme.tokens().state;
        let ink = |slot| theme.palette.slot(slot);
        Self {
            text: colors.text,
            muted: colors.text_muted,
            accent: colors.accent,
            on_accent: colors.background,
            on_chip: colors.surface_background,
            chip: colors.elevated_surface_background,
            hover: colors.element_hover,
            divider: colors.border,
            launcher: ink(state.bar_launcher),
            cover: ink(state.bar_cover),
            cover_glyph: ink(state.bar_cover_glyph),
            workspaces: [
                state.bar_workspace_1,
                state.bar_workspace_2,
                state.bar_workspace_3,
                state.bar_workspace_4,
                state.bar_workspace_5,
                state.bar_workspace_6,
            ]
            .map(ink),
            success: colors.level(Level::Success).fg,
            warning: colors.level(Level::Warning).fg,
            error: colors.level(Level::Error).fg,
        }
    }

    pub fn level(&self, level: Level) -> Hsla {
        match level {
            Level::Neutral => self.text,
            Level::Accent => self.accent,
            Level::Muted => self.muted,
            Level::Success => self.success,
            Level::Warning => self.warning,
            Level::Error => self.error,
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
        let pick = |horizontal: Spacing, vertical_step: Spacing| {
            if vertical { vertical_step } else { horizontal }.pixels()
        };
        let cell = dimension(|s| s.control_medium);
        Self {
            icon: IconSize::Medium,
            small_icon: IconSize::XSmall,
            glyph: IconSize::Medium,
            logo: IconSize::Large,
            launcher: BarCtx::island(),
            chip: dimension(|s| s.control_small),
            chip_ends: (End::Chip.pixels(), End::Chip.pixels()),
            cover: dimension(|s| s.control_medium),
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
            stat_gap: pick(Spacing::Medium, Spacing::XSmall),
            stats_gap: Spacing::Large.pixels(),
            item_gap: Spacing::Large.pixels(),
            chip_gap: pick(Spacing::Large, Spacing::Medium),
            title_gap: Spacing::Medium.pixels(),
            media_gap: Spacing::Medium.pixels(),
            clock_gap: Spacing::Medium.pixels(),
            battery_gap: Spacing::XSmall.pixels(),
            bell_gap: pick(Spacing::XSmall, Spacing::XXSmall),
            cell_gap: Spacing::XXSmall.pixels(),
            divider: IconSize::Medium.pixels(),
            title_width: dimension(|s| s.bar_title_width),
            cell: CellMetrics {
                width: cell,
                width_active: dimension(|s| s.control_xlarge),
                height: cell,
                radius: cell / 2.,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Step(Spacing),
    /// A chip at the end sits as far from it as from the island's sides,
    /// so the two round ends are concentric.
    Chip,
}

impl End {
    fn pixels(self) -> Pixels {
        match self {
            Self::Step(step) => step.pixels(),
            Self::Chip => ((BarCtx::island() - dimension(|s| s.control_small)) / 2.).max(px(0.)),
        }
    }
}

/// The padding at an island's two ends, as the bar states draw each widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandEnds {
    horizontal: (End, End),
    vertical: (End, End),
}

impl IslandEnds {
    pub const WORKSPACES: Self = Self::new((XS, XS), (XS, XS));
    pub const STATS: Self = Self::new((XL, XL), (L, L));
    pub const TITLE: Self = Self::new((XL, XL), (Spacing::None, Spacing::None));
    pub const MEDIA: Self = Self::new((XS, XL), (XS, L));
    pub const ICONS: Self = Self::new((L, L), (L, L));
    pub const STATUS: Self = Self::new((XL, XL), (XL, XL));
    pub const CLOCK: Self = Self::new((XL, XL), (L, L));
    pub const CHIP: Self = Self {
        horizontal: (End::Chip, End::Chip),
        vertical: (End::Chip, End::Chip),
    };

    pub const fn new(horizontal: (Spacing, Spacing), vertical: (Spacing, Spacing)) -> Self {
        Self {
            horizontal: (End::Step(horizontal.0), End::Step(horizontal.1)),
            vertical: (End::Step(vertical.0), End::Step(vertical.1)),
        }
    }

    pub fn with_chips(mut self, start: bool, end: bool) -> Self {
        if start {
            self.horizontal.0 = End::Chip;
            self.vertical.0 = End::Chip;
        }
        if end {
            self.horizontal.1 = End::Chip;
            self.vertical.1 = End::Chip;
        }
        self
    }

    pub fn get(self, vertical: bool) -> (Pixels, Pixels) {
        let (start, end) = if vertical {
            self.vertical
        } else {
            self.horizontal
        };
        (start.pixels(), end.pixels())
    }
}

const XS: Spacing = Spacing::XSmall;
const L: Spacing = Spacing::Large;
const XL: Spacing = Spacing::XLarge;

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
    /// 1 in the shell; a miniature's factor, which the island ends follow.
    pub scale: f32,
}

impl BarCtx {
    /// The bar across, which is also each island's thickness, on whole
    /// grid units so its chips land on the grid; never under one unit.
    pub fn island() -> Pixels {
        px(super::BarSpec::size_in(&crate::theme::tokens()))
    }

    pub fn island_margin() -> Pixels {
        dimension(|s| s.bar_island_margin)
    }

    pub fn island_gap() -> Pixels {
        dimension(|s| s.bar_island_gap)
    }

    pub(super) fn islands(vertical: bool, theme: &Theme) -> Self {
        let (colors, tokens) = (theme.colors(), theme.tokens());
        let island = px(super::BarSpec::size_in(tokens));
        let units = |units: f32| px(units * tokens.grid.unit);
        let margin = units(tokens.size.bar_island_margin);
        let rhythm = BarRhythm::derive(island);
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
                radius: px(super::island_radius(tokens, f32::from(island))),
                thickness: island,
                padding: None,
                gap: units(tokens.size.bar_island_gap),
                inset: margin,
            },
            rhythm,
            end_padding: margin,
            scale: 1.,
        }
    }

    /// This bar at `scale`, for a miniature of it: same look, every extent scaled.
    pub fn scaled(mut self, scale: f32) -> Self {
        self.scale *= scale;
        self.chip.single = self.chip.single.scaled(scale);
        self.chip.group = self.chip.group.scaled(scale);
        let segment = &mut self.segment;
        segment.radius *= scale;
        segment.thickness *= scale;
        segment.padding = segment.padding.map(|padding| padding * scale);
        segment.gap *= scale;
        segment.inset *= scale;
        self.end_padding *= scale;
        // What `parts::section` draws between members; widget metrics stay with the widgets.
        let metrics = &mut self.metrics;
        metrics.divider *= scale;
        metrics.item_gap *= scale;
        metrics.chip_gap *= scale;
        self
    }

    /// The radius of a part `side` across centred in an island, concentric
    /// with it; a pill anywhere else.
    pub fn inner_radius(&self, side: Pixels) -> Pixels {
        if self.islands {
            inset_radius(self.segment.radius, (self.segment.thickness - side) / 2.)
        } else {
            side / 2.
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
        assert_eq!(ends.get(false), (px(6.), px(16.)));
        assert_eq!(ends.get(true), (px(6.), px(16.)));
        assert_eq!(IslandEnds::MEDIA.get(true), (px(4.), px(12.)));
    }

    #[test]
    fn islands_are_the_bar_states() {
        let ctx = BarCtx::islands(false, &Theme::default());
        assert_eq!(ctx.segment.thickness, px(36.));
        assert_eq!(ctx.segment.radius, px(18.));
        assert_eq!(ctx.segment.inset, px(12.));
        assert_eq!(ctx.segment.gap, px(8.));
        assert_eq!(ctx.metrics.cell.width_active, px(36.));
    }
}
