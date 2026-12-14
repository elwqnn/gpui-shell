//! Spacing, typography, radius and opacity tokens, resolved through the
//! process-wide token store.

use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use gpui::{BoxShadow, DefiniteLength, Hsla, Pixels, Rems, point, px, relative, rems};

use super::Appearance;

mod model;
mod profiles;

pub use model::*;
pub use profiles::{BarLook, Profile, profiles};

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

/// A named size token in px: `dimension(|s| s.bar_thickness)`.
pub fn dimension(pick: impl FnOnce(&SizeTokens) -> f32) -> Pixels {
    px(with(|t| pick(&t.size) * t.grid.unit))
}

/// An optional size token in px, `None` while unset.
pub fn dimension_opt(pick: impl FnOnce(&SizeTokens) -> Option<f32>) -> Option<Pixels> {
    with(|t| pick(&t.size).map(|units| px(units * t.grid.unit)))
}

/// Every border and hairline.
pub fn border_width() -> Pixels {
    px(with(|t| t.border.width))
}

/// The shadow under tooltips and floating cards.
pub fn popover_shadow(color: Hsla) -> Vec<BoxShadow> {
    with(|t| shadow(color, t.shadow.popover_y, t.shadow.popover_blur, 0.))
}

/// The hard edge under keys, thumbs and split buttons.
pub fn edge_shadow(color: Hsla) -> Vec<BoxShadow> {
    with(|t| shadow(color, t.shadow.edge_y, 0., 0.))
}

/// The glow around a focused element.
pub fn glow_shadow(color: Hsla) -> Vec<BoxShadow> {
    with(|t| shadow(color, 0., t.shadow.glow_blur, t.shadow.glow_spread))
}

/// The ink of an [`edge_shadow`].
pub fn edge_alpha() -> f32 {
    with(|t| t.shadow.edge_alpha)
}

fn shadow(color: Hsla, y: f32, blur: f32, spread: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color,
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset: false,
    }]
}

/// Semantic spacing step used for gaps, padding, and margins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum Spacing {
    None,
    XXSmall,
    XSmall,
    Medium,
    Large,
    XLarge,
    XXLarge,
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
            Self::Medium => s.medium,
            Self::Large => s.large,
            Self::XLarge => s.xlarge,
            Self::XXLarge => s.xxlarge,
            Self::XXXLarge => s.xxxlarge,
        }
    }
}

/// Semantic text size, a ratio of the base font size.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum TextSize {
    XSmall,
    Small,
    /// The configured base font size.
    #[default]
    Default,
    Medium,
    Large,
    XLarge,
}

impl TextSize {
    pub fn rems(self) -> Rems {
        rems(self.ratio())
    }

    /// This size's multiplier over the base font size.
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

/// The share of its slot an icon fills: fixed art proportions, not tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IconFill {
    /// An app image or letter tile in a dock cell.
    Image,
    /// A glyph in a dock cell, smaller so its strokes weigh like an image.
    Glyph,
    /// An icon standing in for a launcher picture, so it scales with it.
    Picture,
}

impl IconFill {
    pub fn relative(self) -> DefiniteLength {
        relative(match self {
            Self::Image => 0.75,
            Self::Glyph => 0.6,
            Self::Picture => 0.5,
        })
    }
}

/// Semantic icon size, a grid dimension: it does not follow the base font size.
#[derive(Debug, Default, Clone, Copy, PartialEq, strum::EnumIter)]
pub enum IconSize {
    XSmall,
    #[default]
    Medium,
    Large,
    XLarge,
    XXLarge,
    /// The whole of the parent, for an icon inside a box that is sized -
    /// or resized on hover - by its container.
    Fill,
}

impl IconSize {
    pub fn pixels(self) -> Pixels {
        px(self.value())
    }

    /// The raw pixel count of a preset; `Fill` has none and reads as `Medium`.
    pub fn value(self) -> f32 {
        with(|t| {
            let i = &t.icon;
            let units = match self {
                Self::XSmall => i.xsmall,
                Self::Large => i.large,
                Self::XLarge => i.xlarge,
                Self::XXLarge => i.xxlarge,
                Self::Medium | Self::Fill => i.medium,
            };
            units * t.grid.unit
        })
    }
}

/// Semantic border radius. Every value goes through the radius scale, so
/// `0` is square everywhere (pills and circles included).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum Radius {
    None,
    XSmall,
    Small,
    #[default]
    Large,
    XLarge,
    XXLarge,
    /// Fully rounded (pill).
    Full,
    /// A shell surface: bar island, panel, launcher.
    Surface,
    /// A floating bar's corners.
    BarFloating,
    /// The screen frame's inner corners.
    BarFrame,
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
            Self::Large => r.large,
            Self::XLarge => r.xlarge,
            Self::XXLarge => r.xxlarge,
            Self::Full => return 9999.0,
            Self::Surface => r.surface,
            Self::BarFloating => r.bar_floating,
            Self::BarFrame => r.bar_frame,
        };
        units * tokens.grid.unit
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
/// multiplied into content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Opacity {
    /// A gradient's transparent end.
    Hidden,
    /// A drop shadow's ink.
    Shadow,
    /// A tint behind text (subtle button fill, error background, hover wash).
    Faint,
    /// A quiet border or focus ring.
    Subtle,
    /// A selected fill, a secondary border, an underline.
    Muted,
    /// A disabled control, a strong border tint.
    Soft,
    /// The dimmed backdrop behind a modal or sheet.
    Scrim,
    /// A filled control on hover.
    Hover,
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
            Self::Scrim => o.scrim,
            Self::Hover => o.hover,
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

    /// Steps never shrink.
    #[test]
    fn spacing_never_decreases() {
        let steps = [
            Spacing::None,
            Spacing::XXSmall,
            Spacing::XSmall,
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
