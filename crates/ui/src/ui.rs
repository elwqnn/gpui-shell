//! Shared UI layer for the shell: the base16 theme system and the component
//! set built on top of it.

pub mod components;
pub mod media;
pub mod patterns;
mod theme;
pub mod thumbnail;
pub mod traits;

pub use components::*;
// `patterns` is intentionally not re-exported: composite, shell-specific
// surfaces stay behind `ui::patterns::` so they never blend into the
// primitive set. See the module docs.
pub use media::{format_track_time, image_source};
pub use theme::motion;
pub use theme::{
    ActiveTheme, Appearance, Base16Palette, BorderTokens, BorderTokensPartial, Clamped, Color,
    DEFAULT_SCHEME, Fade, FontFamily, GridTokens, GridTokensPartial, IconSize, IconTokens,
    IconTokensPartial, MotionTokens, MotionTokensPartial, Opacity, OpacityTokens,
    OpacityTokensPartial, Radius, RadiusTokens, RadiusTokensPartial, RoleSpec, RoleSpecPartial,
    RoleTokens, RoleTokensPartial, ShadowTokens, ShadowTokensPartial, SizeTokens,
    SizeTokensPartial, Slot, Spacing, SpacingTokens, SpacingTokensPartial, SpringTokens,
    SpringTokensPartial, StateTokens, StateTokensPartial, StatusColors, StatusColorsRefinement,
    StoredTheme, SurfaceTokens, SurfaceTokensPartial, TextRole, TextSize, TextTokens,
    TextTokensPartial, Theme, ThemeColors, ThemeColorsRefinement, ThemeScheme, Token, Tokens,
    TokensPartial, TransitionTokens, TransitionTokensPartial, WallpaperPalettes, Weight,
    WeightTokens, WeightTokensPartial, builtin_schemes, composite, contrast_ratio,
    contrast_violations, grid, inset_radius, nested_radius, radius_px, radius_scale,
    state_backgrounds, tokens,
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

struct UiInitialized;
impl gpui::Global for UiInitialized {}
