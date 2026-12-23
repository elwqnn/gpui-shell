//! Shared UI layer for the shell: the base16 theme system and the component
//! set built on top of it.

pub mod components;
pub mod media;
pub mod patterns;
mod svg_budget;
mod theme;
pub mod thumbnail;
pub mod traits;

pub use components::*;
// `patterns` is intentionally not re-exported: composite, shell-specific
// surfaces stay behind `ui::patterns::` so they never blend into the
// primitive set. See the module docs.
pub use media::{expand_home, image_source};
pub use theme::motion;
pub use theme::{
    ActiveTheme, Appearance, BarLook, Base16Palette, BorderTokens, CONTRAST_PAIRS, Clamped, Color,
    DEFAULT_SCHEME, Fade, FontFamily, GridTokens, IconSize, IconTokens, Leaf, Level, LevelColors,
    MotionTokens, Opacity, OpacityTokens, Profile, Radius, RadiusTokens, RoleSpec, RoleTokens,
    ShadowTokens, SizeTokens, Slot, Spacing, SpacingTokens, SpringTokens, StateTokens,
    StatusColors, StatusColorsRefinement, StoredTheme, Surface, SurfaceTokens, TextRole, TextSize,
    TextTokens, Theme, ThemeColors, ThemeColorsRefinement, ThemeScheme, Thresholds, Token, Tokens,
    TokensPartial, TransitionTokens, WallpaperPalettes, Weight, WeightTokens, border_width,
    builtin_schemes, composite, contrast_ratio, contrast_violations, dimension, dimension_opt,
    edge_alpha, edge_shadow, glow_shadow, grid, inset_radius, nested_radius, popover_shadow,
    profiles, radius_px, radius_scale, state_backgrounds, tokens,
};
pub use thumbnail::{Thumbnail, ThumbnailCache, ThumbnailKey};
pub use traits::*;

/// Register the default keybindings for components that need them -
/// [`TextField`] (navigation, selection, clipboard, submit) and [`Menu`]
/// (arrow navigation, Enter / Escape).
///
/// Call once at startup, after the theme is installed. Idempotent.
pub fn init(cx: &mut gpui::App) {
    use components::{menu, text_field};

    if cx.has_global::<UiInitialized>() {
        return;
    }
    text_field::bind_text_field_keys(cx);
    menu::bind_menu_keys(cx);
    cx.set_global(UiInitialized);
}

/// Where something was painted, for a click handler or a popover that
/// anchors to it.
pub type BoundsSlot = std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>;

/// An invisible child that records its `relative()` parent's bounds into
/// `slot` on each paint.
pub fn bounds_of(slot: &BoundsSlot) -> impl gpui::IntoElement {
    use gpui::Styled;
    let slot = slot.clone();
    gpui::canvas(move |bounds, _, _| slot.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .size_full()
}

struct UiInitialized;
impl gpui::Global for UiInitialized {}
