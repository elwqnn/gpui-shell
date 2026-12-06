//! Spacing, typography, radius and opacity tokens, resolved through the
//! process-wide token store.

use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use gpui::{Hsla, Pixels, Rems, px, rems};

use super::{Appearance, Theme};

mod model;

pub use model::*;

/// The resolved tokens of the global theme. Process-wide rather than a
/// theme argument so call sites without a context (closures, consts made
/// fns) read them; `Theme::set` is the one writer.
static STORE: LazyLock<RwLock<Arc<Tokens>>> = LazyLock::new(Default::default);

/// The tokens of the global theme; the defaults before one is set.
pub fn tokens() -> Arc<Tokens> {
    STORE.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Read the store without cloning the `Arc`. `f` must not call back into
/// the store: a waiting writer would deadlock a nested read.
pub(crate) fn with<R>(f: impl FnOnce(&Tokens) -> R) -> R {
    f(&STORE.read().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn store(tokens: Arc<Tokens>) {
    *STORE.write().unwrap_or_else(PoisonError::into_inner) = tokens;
}

/// `units` grid units in px.
pub fn grid(units: f32) -> Pixels {
    px(with(|t| units * t.grid.unit))
}

/// gpui's default rem size.
const NOMINAL_REM_PX: f32 = 16.0;

/// Semantic spacing step used for gaps, padding, and margins; each is
/// `[tokens.spacing]` grid units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spacing {
    /// 0px
    None,
    /// 0.5 unit, 2px
    XXSmall,
    /// 1 unit, 4px
    XSmall,
    /// 2 units, 8px (was 6px before the grid)
    Small,
    /// 2 units, 8px
    Medium,
    /// 3 units, 12px
    Large,
    /// 4 units, 16px
    XLarge,
    /// 5 units, 20px
    XXLarge,
    /// 6 units, 24px
    XXXLarge,
}

impl Spacing {
    pub fn pixels(self) -> Pixels {
        px(self.value())
    }

    /// The raw pixel count.
    pub fn value(self) -> f32 {
        with(|t| self.units(t) * t.grid.unit)
    }

    /// The step in grid units, from `tokens`.
    pub fn units(self, tokens: &Tokens) -> f32 {
        let s = &tokens.spacing;
        match self {
            Self::None => 0.0,
            Self::XXSmall => s.xxsmall,
            Self::XSmall => s.xsmall,
            Self::Small => s.small,
            Self::Medium => s.medium,
            Self::Large => s.large,
            Self::XLarge => s.xlarge,
            Self::XXLarge => s.xxlarge,
            Self::XXXLarge => s.xxxlarge,
        }
    }
}

/// Semantic text size, expressed as a ratio of the configured base font size.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextSize {
    /// 0.77 rem (~10px at a 13px base)
    XSmall,
    /// 0.85 rem (~11px at a 13px base)
    Small,
    /// 1 rem - the configured base font size
    #[default]
    Default,
    /// 1.08 rem (~14px at a 13px base)
    Medium,
    /// 1.23 rem (~16px at a 13px base)
    Large,
    /// 1.38 rem (~18px at a 13px base)
    XLarge,
}

impl TextSize {
    pub fn rems(self) -> Rems {
        rems(self.ratio())
    }

    /// This size's multiplier over the base font size, from `[tokens.text]`.
    pub fn ratio(self) -> f32 {
        with(|t| self.ratio_in(t))
    }

    /// [`ratio`](Self::ratio) from explicit tokens.
    pub fn ratio_in(self, tokens: &Tokens) -> f32 {
        let t = &tokens.text;
        match self {
            Self::XSmall => t.xsmall,
            Self::Small => t.small,
            Self::Default => 1.0,
            Self::Medium => t.medium,
            Self::Large => t.large,
            Self::XLarge => t.xlarge,
        }
    }

    /// Resolve to absolute pixels against an explicit base font size.
    pub fn pixels(self, base: Pixels) -> Pixels {
        base * self.ratio()
    }
}

/// Semantic icon size; each preset is `[tokens.icon]` grid units.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum IconSize {
    /// 3 units, 12px (was 10px) - status dots and other decorations.
    Indicator,
    /// 3 units, 12px
    XSmall,
    /// 4 units, 16px (was 14px)
    Small,
    /// 4 units, 16px
    #[default]
    Medium,
    /// 5 units, 20px (was 18px)
    Large,
    /// 5 units, 20px
    XLarge,
    /// 12 units, 48px
    XXLarge,
    /// A caller-specified size in [`Rems`], bypassing the preset ladder.
    Custom(Rems),
    /// A caller-specified size in absolute pixels, which does *not* scale
    /// with the window's rem size.
    Exact(f32),
    /// The whole of the parent, for an icon inside a box that is sized -
    /// or resized on hover - by its container.
    Fill,
}

impl IconSize {
    /// `px` at the default font size: the presets assume a 16px rem, not 13.
    pub fn design(px: f32) -> Self {
        Self::Custom(rems(px / f32::from(Theme::DEFAULT_FONT_SIZE)))
    }

    pub fn pixels(self) -> Pixels {
        match self {
            // `Custom` is authored in rems; converting back assumes the
            // nominal 16px rem. Prefer `rems()` when going through a
            // rem-aware API.
            Self::Custom(r) => px(r.0 * NOMINAL_REM_PX),
            Self::Exact(p) => px(p),
            other => px(other.value()),
        }
    }

    /// Size in rems, so icons scale with the window's rem size the way text does.
    pub fn rems(self) -> Rems {
        match self {
            Self::Custom(r) => r,
            Self::Exact(p) => rems(p / NOMINAL_REM_PX),
            other => rems(other.value() / NOMINAL_REM_PX),
        }
    }

    /// The raw pixel count of a preset; `Fill` has none and reads as `Medium`.
    pub fn value(self) -> f32 {
        match self {
            Self::Custom(_) | Self::Fill => NOMINAL_REM_PX,
            Self::Exact(p) => p,
            preset => with(|t| {
                let i = &t.icon;
                let units = match preset {
                    Self::Indicator => i.indicator,
                    Self::XSmall => i.xsmall,
                    Self::Small => i.small,
                    Self::Large => i.large,
                    Self::XLarge => i.xlarge,
                    Self::XXLarge => i.xxlarge,
                    _ => i.medium,
                };
                units * t.grid.unit
            }),
        }
    }
}

/// Semantic border radius; each step is `[tokens.radius]` grid units.
///
/// Every value is multiplied by the theme's `radius_scale`, so `0` is square
/// everywhere (pills and circles included) and `>1` is rounder.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Radius {
    /// 0px
    None,
    /// 0.5 unit, 2px
    XSmall,
    /// 1 unit, 4px
    Small,
    /// 2 units, 8px (was 6px before the grid)
    #[default]
    Medium,
    /// 2 units, 8px
    Large,
    /// 3 units, 12px
    XLarge,
    /// 4 units, 16px
    XXLarge,
    /// Fully rounded (pill).
    Full,
}

/// The multiplier every [`Radius`] currently resolves through.
pub fn radius_scale() -> f32 {
    with(|t| t.radius.scale)
}

impl Radius {
    /// The largest scale the theme accepts; past it every corner is a pill.
    pub const MAX_SCALE: f32 = 4.0;

    pub fn pixels(self) -> Pixels {
        px(self.value())
    }

    /// The pixel count after the theme scale.
    pub fn value(self) -> f32 {
        with(|t| self.base_in(t) * t.radius.scale)
    }

    /// The pixel count before scaling.
    pub fn base(self) -> f32 {
        with(|t| self.base_in(t))
    }

    /// [`base`](Self::base) from explicit tokens.
    pub fn base_in(self, tokens: &Tokens) -> f32 {
        let r = &tokens.radius;
        let units = match self {
            Self::None => 0.0,
            Self::XSmall => r.xsmall,
            Self::Small => r.small,
            Self::Medium => r.medium,
            Self::Large => r.large,
            Self::XLarge => r.xlarge,
            Self::XXLarge => r.xxlarge,
            Self::Full => return 9999.0,
        };
        units * tokens.grid.unit
    }

    /// `base` at an explicit scale; what [`value`](Self::value) does with
    /// the theme's.
    pub fn scaled(self, scale: f32) -> f32 {
        self.base() * scale.clamp(0.0, Self::MAX_SCALE)
    }

    /// The radius of something `padding` inside a corner of this radius,
    /// so the two curves share a centre. Never below zero.
    pub fn inset(self, padding: Pixels) -> Pixels {
        inset_radius(self.pixels(), padding)
    }
}

pub fn radius_px(value: f32) -> Pixels {
    px(value * radius_scale())
}

/// `outer` minus `padding`, floored at zero: the inner radius that keeps a
/// nested corner concentric with the one around it.
pub fn inset_radius(outer: Pixels, padding: Pixels) -> Pixels {
    (outer - padding).max(px(0.))
}

/// [`inset_radius`] for a card or row inside a padded surface: concentric,
/// but never sharper than `[tokens.radius] nested_floor` while the surface
/// itself is rounded, so a panel padded by its own radius keeps soft, round
/// cards.
pub fn nested_radius(outer: Pixels, padding: Pixels) -> Pixels {
    let floor = with(|t| px(t.radius.nested_floor * t.grid.unit * t.radius.scale));
    inset_radius(outer, padding).max(floor.min(outer))
}

/// Semantic alpha for UI states. These fade text, borders and fills within a
/// surface; the surface's own translucency is `Theme::surface` and is never
/// multiplied into content. Values from `[tokens.opacity]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Opacity {
    /// 0: a gradient's transparent end.
    Hidden,
    /// 0.08: a drop shadow's ink.
    Shadow,
    /// 0.15: a tint behind text (subtle button fill, error background, hover wash).
    Faint,
    /// 0.3: a quiet border or focus ring.
    Subtle,
    /// 0.5: a selected fill, a secondary border, an underline.
    Muted,
    /// 0.7: a disabled control, a strong border tint.
    Soft,
}

impl Opacity {
    pub fn value(self) -> f32 {
        with(|t| self.value_in(&t.opacity, Appearance::Dark))
    }

    /// Borders need more alpha on a light surface to read at all, shadows
    /// less; the rest are the same either way.
    pub fn on(self, appearance: Appearance) -> f32 {
        with(|t| self.value_in(&t.opacity, appearance))
    }

    /// [`on`](Self::on) from explicit tokens.
    pub fn value_in(self, o: &OpacityTokens, appearance: Appearance) -> f32 {
        let light = appearance == Appearance::Light;
        match self {
            Self::Hidden => o.hidden,
            Self::Shadow if light => o.shadow_light,
            Self::Shadow => o.shadow,
            Self::Faint => o.faint,
            Self::Subtle if light => o.subtle_light,
            Self::Subtle => o.subtle,
            Self::Muted if light => o.muted_light,
            Self::Muted => o.muted,
            Self::Soft => o.soft,
        }
    }
}

/// `color.fade(Opacity::Muted)` in place of `color.opacity(0.5)`.
pub trait Fade {
    fn fade(self, opacity: Opacity) -> Self;
    /// [`fade`](Self::fade) with the light/dark variant of the token.
    fn fade_on(self, opacity: Opacity, appearance: Appearance) -> Self;
}

impl Fade for Hsla {
    fn fade(self, opacity: Opacity) -> Self {
        self.opacity(opacity.value())
    }

    fn fade_on(self, opacity: Opacity, appearance: Appearance) -> Self {
        self.opacity(opacity.on(appearance))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steps never shrink; `Small` and `Medium` share 8px since the grid.
    #[test]
    fn spacing_never_decreases() {
        let steps = [
            Spacing::None,
            Spacing::XXSmall,
            Spacing::XSmall,
            Spacing::Small,
            Spacing::Medium,
            Spacing::Large,
            Spacing::XLarge,
            Spacing::XXLarge,
            Spacing::XXXLarge,
        ];
        for window in steps.windows(2) {
            assert!(
                window[0].pixels() <= window[1].pixels(),
                "{:?} ({:?}) should not exceed {:?} ({:?})",
                window[0],
                window[0].pixels(),
                window[1],
                window[1].pixels(),
            );
        }
    }

    #[test]
    fn radius_never_decreases() {
        let steps = [
            Radius::None,
            Radius::XSmall,
            Radius::Small,
            Radius::Medium,
            Radius::Large,
            Radius::XLarge,
            Radius::XXLarge,
            Radius::Full,
        ];
        for window in steps.windows(2) {
            assert!(
                window[0].base() <= window[1].base(),
                "{:?} should not exceed {:?}",
                window[0],
                window[1],
            );
        }
    }

    /// Scale zero is square everywhere - the pill included - and the scale
    /// never goes negative or past the cap.
    #[test]
    fn radius_scale_applies_to_every_token() {
        for radius in [Radius::XSmall, Radius::XLarge, Radius::Full] {
            assert_eq!(radius.scaled(0.0), 0.0, "{radius:?}");
            assert_eq!(radius.scaled(-1.0), 0.0, "{radius:?}");
            assert_eq!(radius.scaled(1.0), radius.base(), "{radius:?}");
            assert_eq!(radius.scaled(1.5), radius.base() * 1.5, "{radius:?}");
            assert_eq!(
                radius.scaled(99.0),
                radius.base() * Radius::MAX_SCALE,
                "{radius:?}"
            );
        }
    }

    #[test]
    fn inset_radius_stays_concentric_and_never_negative() {
        assert_eq!(inset_radius(px(12.), px(4.)), px(8.));
        assert_eq!(inset_radius(px(2.), px(4.)), px(0.));
    }

    /// A nested corner is concentric when there is room, floors at the
    /// large token otherwise, and stays square inside a square surface.
    #[test]
    fn nested_radius_floors_at_large_unless_square() {
        let large = Radius::Large.pixels();
        assert_eq!(nested_radius(px(24.), px(12.)), px(12.));
        assert_eq!(nested_radius(px(12.), px(12.)), large);
        assert_eq!(nested_radius(px(0.), px(12.)), px(0.));
        assert_eq!(nested_radius(px(2.), px(0.)), px(2.));
    }

    #[test]
    fn opacity_tokens_are_distinct_and_ordered() {
        let steps = [
            Opacity::Hidden,
            Opacity::Shadow,
            Opacity::Faint,
            Opacity::Subtle,
            Opacity::Muted,
            Opacity::Soft,
        ];
        for window in steps.windows(2) {
            assert!(window[0].value() < window[1].value(), "{window:?}");
        }
        assert!(Opacity::Subtle.on(Appearance::Light) > Opacity::Subtle.value());
        assert_eq!(Opacity::Faint.on(Appearance::Light), Opacity::Faint.value());
    }

    #[test]
    fn text_size_is_monotonically_increasing() {
        let steps = [
            TextSize::XSmall,
            TextSize::Small,
            TextSize::Default,
            TextSize::Medium,
            TextSize::Large,
            TextSize::XLarge,
        ];
        for window in steps.windows(2) {
            assert!(
                window[0].ratio() < window[1].ratio(),
                "{:?} should be smaller than {:?}",
                window[0],
                window[1],
            );
        }
    }

    #[test]
    fn text_size_default_is_exactly_the_base() {
        assert_eq!(TextSize::Default.ratio(), 1.0);
        assert_eq!(TextSize::Default.pixels(px(13.0)), px(13.0));
    }

    /// The ratios must keep reproducing the scale the shell shipped before
    /// (`FontSizes::new(13.0)`), or every module silently reflows.
    #[test]
    fn text_size_reproduces_the_previous_font_scale() {
        let base = px(13.0);
        for (size, expected) in [
            (TextSize::XSmall, 10.01),
            (TextSize::Small, 11.05),
            (TextSize::Default, 13.0),
            (TextSize::Medium, 14.04),
            (TextSize::Large, 15.99),
            (TextSize::XLarge, 17.94),
        ] {
            let got: f32 = size.pixels(base).into();
            assert!(
                (got - expected).abs() < 0.01,
                "{size:?}: got {got}, expected {expected}"
            );
        }
    }
}
