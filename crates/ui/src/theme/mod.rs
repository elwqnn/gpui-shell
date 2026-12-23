//! The theme system.

use std::sync::Arc;

use gpui::{App, Global, Hsla, Pixels, SharedString, px};
use serde::{Deserialize, Serialize};

mod base16;
mod color_string;
mod colors;
mod contrast;
mod level;
pub mod motion;
#[macro_use]
mod refineable;
mod refinement;
mod schemes;
mod tokens;
mod typography;

pub use base16::{Base16Palette, WallpaperPalettes};
pub use color_string::parse as parse_color;
pub use colors::{Color, StatusColors, ThemeColors};
pub use contrast::{
    CONTRAST_PAIRS, composite, contrast_ratio, contrast_violations, state_backgrounds,
};
pub use level::{Level, LevelColors, Thresholds};
pub use refinement::{StatusColorsRefinement, ThemeColorsRefinement};
pub use schemes::{DEFAULT_SCHEME, ThemeScheme, builtin_schemes};
pub use tokens::{
    BarLook, BorderTokens, Clamped, Fade, GridTokens, IconFill, IconSize, IconTokens, Leaf,
    MotionTokens, Opacity, OpacityTokens, Profile, Radius, RadiusTokens, RoleSpec, RoleTokens,
    ShadowTokens, SizeTokens, Slot, Spacing, SpacingTokens, SpringTokens, StateTokens,
    SurfaceTokens, TextSize, TextTokens, Token, Tokens, TokensPartial, TransitionTokens, Weight,
    WeightTokens, border_width, dimension, dimension_opt, edge_alpha, edge_shadow, glow_shadow,
    grid, inset_radius, nested_radius, popover_shadow, profiles, radius_px, radius_scale, tokens,
};
pub use typography::{FontFamily, TextRole};

/// Whether a theme is a light or a dark variant.
///
/// Derived from the palette's background lightness - components branch on
/// it for the handful of decisions that genuinely differ (shadow strength,
/// overlay direction).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
}

impl Appearance {
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }
}

/// A shell surface with its own `tokens.surface` opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter)]
pub enum Surface {
    Bar,
    Launcher,
    Panel,
    Osd,
    Notification,
    Dock,
    Frame,
}

impl SurfaceTokens {
    /// `surface`'s own entry; an unset frame matches the bar it extends.
    pub fn entry(&self, surface: Surface) -> Option<f32> {
        match surface {
            Surface::Bar => self.bar,
            Surface::Launcher => self.launcher,
            Surface::Panel => self.panel,
            Surface::Osd => self.osd,
            Surface::Notification => self.notification,
            Surface::Dock => self.dock,
            Surface::Frame => self.frame.or(self.bar),
        }
    }

    /// An entry, or the shell-wide opacity when unset. The one place the
    /// `0.0..=1.0` clamp lives.
    fn resolve(&self, entry: Option<f32>) -> f32 {
        entry.unwrap_or(self.opacity).clamp(0.0, 1.0)
    }

    /// The opacity `surface` draws at.
    pub fn of(&self, surface: Surface) -> f32 {
        self.resolve(self.entry(surface))
    }
}

/// The active theme, stored as a gpui [`Global`].
///
/// Holds the resolved [`ThemeColors`] plus the palette and overrides they
/// were derived from, so the theme can be written back without losing the
/// distinction between the scheme and the pinned tokens.
#[derive(Debug, Clone)]
pub struct Theme {
    /// Display name of the underlying scheme.
    pub name: SharedString,
    /// Light or dark, derived from the palette.
    pub appearance: Appearance,
    /// Resolved semantic tokens: palette expansion with `overrides` applied.
    pub colors: ThemeColors,
    /// The palette `colors` was derived from.
    pub palette: Base16Palette,
    /// User overrides layered on top of the palette expansion.
    pub overrides: ThemeColorsRefinement,
    /// Whether transitions run; see [`motion`].
    pub animations: bool,
    high_contrast: bool,
    /// The defaults refined by `fallback`, then by `token_file`.
    tokens: Arc<Tokens>,
    /// The `[tokens]` keys the theme sets.
    token_file: TokensPartial,
    /// Keys set from elsewhere (old `config.toml` keys), under `token_file`;
    /// never saved.
    fallback: TokensPartial,
}

impl Global for Theme {}

impl Theme {
    pub const DEFAULT_RADIUS_SCALE: f32 = 1.0;
    pub const DEFAULT_OPACITY: f32 = 1.0;
    /// The least OSD fill alpha that keeps its label and gauge legible over
    /// pure white and pure black in every built-in scheme.
    pub const OSD_MIN_OPACITY: f32 = 0.95;

    /// Build a theme from a palette, with no overrides.
    pub fn from_palette(name: impl Into<SharedString>, palette: Base16Palette) -> Self {
        Self {
            name: name.into(),
            appearance: palette.appearance(),
            colors: palette.into_colors(),
            palette,
            overrides: ThemeColorsRefinement::default(),
            animations: true,
            high_contrast: false,
            tokens: Arc::default(),
            token_file: TokensPartial::default(),
            fallback: TokensPartial::default(),
        }
    }

    /// The resolved tokens.
    pub fn tokens(&self) -> &Tokens {
        &self.tokens
    }

    /// The `[tokens]` keys this theme sets, as its file holds them.
    pub fn token_file(&self) -> &TokensPartial {
        &self.token_file
    }

    /// The keys set from elsewhere, under [`Self::token_file`].
    pub fn token_fallback(&self) -> &TokensPartial {
        &self.fallback
    }

    /// Replace the `[tokens]` keys; returns the values that had to be clamped.
    pub fn set_token_file(&mut self, file: TokensPartial) -> Vec<Clamped> {
        self.token_file = file;
        let clamped = self.resolve_tokens();
        self.resolve();
        clamped
    }

    /// Replace the keys the file's own keys override; returns what had to
    /// be clamped.
    pub fn set_token_fallback(&mut self, fallback: TokensPartial) -> Vec<Clamped> {
        self.fallback = fallback;
        let clamped = self.resolve_tokens();
        self.resolve();
        clamped
    }

    fn resolve_tokens(&mut self) -> Vec<Clamped> {
        let mut clamped = Vec::new();
        let under = Tokens::default().refine(&self.fallback, None, "tokens", &mut clamped);
        let tokens = under.refine(&self.token_file, None, "tokens", &mut clamped);
        self.tokens = Arc::new(tokens);
        clamped
    }

    /// Sets one `[tokens]` key in range, or unsets it with `None`; a key at
    /// its default is left out unless the fallback sets it.
    pub fn set_token(
        &mut self,
        key: fn(&mut TokensPartial) -> &mut Option<f32>,
        value: Option<f32>,
    ) {
        *key(&mut self.token_file) = value;
        self.resolve_tokens();
        let used = key(&mut self.tokens.fill()).take();
        let default = key(&mut Tokens::default().fill()).take();
        let fallback = key(&mut self.fallback).is_some();
        *key(&mut self.token_file) = value.and(used).filter(|&v| fallback || Some(v) != default);
    }

    /// Base font size, the window rem.
    pub fn font_size(&self) -> Pixels {
        px(self.tokens.text.base_size)
    }

    pub fn set_font_size(&mut self, size: Pixels) {
        self.set_token(|f| &mut f.text.base_size, Some(size.into()));
    }

    /// Multiplier on every [`Radius`]: `0` square, `1` the token values.
    pub fn radius_scale(&self) -> f32 {
        self.tokens.radius.scale
    }

    pub fn set_radius_scale(&mut self, scale: f32) {
        self.set_token(|f| &mut f.radius.scale, Some(scale));
    }

    /// Shell-wide surface opacity; see [`surface`](Self::surface).
    pub fn opacity(&self) -> f32 {
        self.tokens.surface.opacity
    }

    pub fn set_opacity(&mut self, opacity: f32) {
        self.set_token(|f| &mut f.surface.opacity, Some(opacity));
    }

    /// The fill of a shell surface (bar, panel, launcher, OSD, popup, dock):
    /// the surface background at `opacity`, or at the theme's own opacity when
    /// a surface sets none.
    pub fn surface(&self, opacity: Option<f32>) -> Hsla {
        self.colors
            .surface_background
            .opacity(self.surface_opacity(opacity))
    }

    /// The fill of `surface` from its own `tokens.surface` entry.
    pub fn surface_for(&self, surface: Surface) -> Hsla {
        self.surface(self.tokens.surface.entry(surface))
    }

    /// The opacity [`surface`](Self::surface) would use.
    pub fn surface_opacity(&self, opacity: Option<f32>) -> f32 {
        self.tokens.surface.resolve(opacity)
    }

    /// The resolved semantic tokens.
    #[inline(always)]
    pub fn colors(&self) -> &ThemeColors {
        &self.colors
    }

    /// Whether this theme is light or dark.
    #[inline(always)]
    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    /// The darkest colour of the scheme, which inks shadows and scrims.
    pub fn ink(&self) -> Hsla {
        match self.appearance {
            Appearance::Light => self.colors.text,
            Appearance::Dark => self.colors.background,
        }
    }

    /// Swap the palette, keeping the current overrides and tokens.
    pub fn set_palette(&mut self, name: impl Into<SharedString>, palette: Base16Palette) {
        self.name = name.into();
        self.appearance = palette.appearance();
        self.palette = palette;
        self.resolve();
    }

    /// Whether the status colours leave the palette's own to read better.
    pub fn high_contrast(&self) -> bool {
        self.high_contrast
    }

    pub fn set_high_contrast(&mut self, on: bool) {
        self.high_contrast = on;
        self.resolve();
    }

    /// Replace the user overrides, keeping the current palette.
    pub fn set_overrides(&mut self, overrides: ThemeColorsRefinement) {
        self.overrides = overrides;
        self.resolve();
    }

    /// Recompute [`colors`](Self::colors) from the palette, the state
    /// tokens and the overrides.
    fn resolve(&mut self) {
        self.colors = self
            .palette
            .into_colors_with(&self.tokens.state, self.high_contrast);
        self.overrides.refine(&mut self.colors);
    }

    /// Initialize the global theme. Call once at startup.
    pub fn init(cx: &mut App) {
        Theme::set(Theme::default(), cx);
    }

    /// Borrow the global theme.
    #[inline(always)]
    pub fn global(cx: &App) -> &Theme {
        cx.global::<Theme>()
    }

    /// Mutably borrow the global theme.
    #[inline(always)]
    pub fn global_mut(cx: &mut App) -> &mut Theme {
        cx.global_mut::<Theme>()
    }

    /// Replace the global theme. The only way to install one: it also hands
    /// the tokens to the store, which call sites read without a context, and
    /// repaints every window - the bar and dock would otherwise keep the old
    /// look until something else dirtied them.
    pub fn set(theme: Theme, cx: &mut App) {
        tokens::store(theme.tokens.clone());
        cx.set_reduce_motion(!theme.animations);
        cx.set_global(theme);
        cx.refresh_windows();
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_palette(schemes::DEFAULT_SCHEME, Base16Palette::default())
    }
}

/// Convenient access to the active theme.
pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    #[inline(always)]
    fn theme(&self) -> &Theme {
        Theme::global(self)
    }
}

/// On-disk representation of a theme (`theme.toml`).
///
/// Stores the palette and the overrides, never the resolved tokens: those
/// would go stale the moment the derivation changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StoredTheme {
    pub name: String,
    /// Old spelling of `[tokens.text] base_size`: read, never written.
    #[serde(skip_serializing)]
    pub font_size: Option<f32>,
    /// Old spelling of `[tokens.radius] scale`: read, never written.
    #[serde(skip_serializing)]
    pub radius_scale: Option<f32>,
    /// Old spelling of `[tokens.surface] opacity`: read, never written.
    #[serde(skip_serializing)]
    pub opacity: Option<f32>,
    /// `false` snaps every transition to its end.
    pub animations: bool,
    /// `true` lightens or darkens the status colours until they read.
    pub high_contrast: bool,
    pub base16: Base16Palette,
    #[serde(skip_serializing_if = "ThemeColorsRefinement::is_empty")]
    pub colors: ThemeColorsRefinement,
    /// Every key optional; an empty table gives the defaults.
    #[serde(skip_serializing_if = "refineable::is_default")]
    pub tokens: TokensPartial,
}

impl Default for StoredTheme {
    fn default() -> Self {
        Self::from_theme(&Theme::default())
    }
}

impl StoredTheme {
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            name: theme.name.to_string(),
            font_size: None,
            radius_scale: None,
            opacity: None,
            animations: theme.animations,
            high_contrast: theme.high_contrast,
            base16: theme.palette,
            colors: theme.overrides,
            tokens: theme.token_file.clone(),
        }
    }

    /// `[tokens]` with the old top-level keys folded in where it lacks them.
    pub fn token_file(&self) -> TokensPartial {
        let mut file = self.tokens.clone();
        file.text.base_size = file.text.base_size.or(self.font_size);
        file.radius.scale = file.radius.scale.or(self.radius_scale);
        file.surface.opacity = file.surface.opacity.or(self.opacity);
        file.icon.tray = file.icon.tray.or(file.size.tray_icon);
        file.size.inspector_room = None;
        file.size.toast_min_width = None;
        file.size.tray_icon = None;
        file
    }

    /// Keys still read but no longer used, for the log and `--validate`.
    pub fn retired(&self) -> Vec<String> {
        let size = &self.tokens.size;
        let room = size.inspector_room.map(|_| {
            "tokens.size.inspector_room is retired and ignored, and dropped on the next \
             theme save: the inspector's room follows launcher_height"
                .to_string()
        });
        let toast = size.toast_min_width.map(|_| {
            "tokens.size.toast_min_width is retired and ignored, and dropped on the next \
             theme save: the toast is the notification popup, sized by its window"
                .to_string()
        });
        let tray = size.tray_icon.map(|_| {
            "tokens.size.tray_icon moved to tokens.icon.tray: still read, and written there \
             on the next theme save"
                .to_string()
        });
        room.into_iter().chain(toast).chain(tray).collect()
    }

    /// The token values out of range, for `--validate`.
    pub fn clamped(&self) -> Vec<Clamped> {
        Tokens::resolve(&self.token_file()).1
    }

    pub fn into_theme(self) -> Theme {
        let file = self.token_file();
        for note in self.retired() {
            tracing::warn!("theme.toml: {note}");
        }
        let mut theme = match schemes::retired_palette(&self.name) {
            Some(retired) if retired == self.base16 => {
                tracing::warn!(
                    "theme.toml names the retired scheme \"{}\": loading {DEFAULT_SCHEME}",
                    self.name
                );
                Theme::default()
            }
            Some(_) => {
                tracing::warn!(
                    "theme.toml names the retired scheme \"{}\": keeping its edited palette",
                    self.name
                );
                Theme::from_palette(self.name, self.base16)
            }
            None => Theme::from_palette(self.name, self.base16),
        };
        theme.animations = self.animations;
        theme.high_contrast = self.high_contrast;
        theme.overrides = self.colors;
        for clamped in theme.set_token_file(file) {
            tracing::warn!("theme.toml: {clamped}");
        }
        theme
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_win_over_the_palette_derivation() {
        let mut theme = Theme::default();
        let derived_accent = theme.colors().accent;

        let overrides = ThemeColorsRefinement {
            accent: Some(gpui::hsla(0.0, 1.0, 0.5, 1.0)),
            ..Default::default()
        };
        theme.set_overrides(overrides);

        assert_ne!(theme.colors().accent, derived_accent);
        // Untouched tokens still come from the palette.
        assert_eq!(theme.colors().background, theme.palette.base00);
    }

    /// The point of keeping palette and overrides separate: changing scheme
    /// must not silently discard what the user pinned.
    #[test]
    fn overrides_survive_a_palette_swap() {
        let mut theme = Theme::default();
        let pinned = gpui::hsla(0.0, 1.0, 0.5, 1.0);
        theme.set_overrides(ThemeColorsRefinement {
            accent: Some(pinned),
            ..Default::default()
        });

        let mut light = Base16Palette::default();
        std::mem::swap(&mut light.base00, &mut light.base07);
        theme.set_palette("Swapped", light);

        assert_eq!(theme.colors().accent, pinned);
        assert_eq!(theme.appearance, Appearance::Light);
        assert_eq!(theme.colors().background, light.base00);
    }

    #[test]
    fn stored_theme_round_trips_through_toml() {
        let mut theme = Theme::default();
        theme.set_font_size(px(15.0));
        theme.set_overrides(ThemeColorsRefinement {
            text_accent: Some(gpui::hsla(0.5, 1.0, 0.5, 1.0)),
            ..Default::default()
        });

        let encoded = toml::to_string_pretty(&StoredTheme::from_theme(&theme)).unwrap();
        let decoded: StoredTheme = toml::from_str(&encoded).unwrap();
        let restored = decoded.into_theme();

        assert_eq!(restored.name, theme.name);
        assert_eq!(restored.font_size(), px(15.0));
        assert_eq!(restored.palette, theme.palette);
        assert_eq!(restored.colors, theme.colors);
    }

    /// A theme with no overrides should not litter the file with 50 nulls.
    #[test]
    fn a_plain_theme_serializes_without_a_colors_table() {
        let encoded = toml::to_string_pretty(&StoredTheme::from_theme(&Theme::default())).unwrap();
        assert!(!encoded.contains("[colors]"), "{encoded}");
        assert!(encoded.contains("base00"), "{encoded}");
    }

    #[test]
    fn a_setter_keeps_the_file_in_range_and_free_of_defaults() {
        let mut theme = Theme::default();
        theme.set_font_size(px(99.0));
        assert_eq!(theme.token_file().text.base_size, Some(32.0));
        theme.set_opacity(3.0);
        theme.set_font_size(Theme::default().font_size());
        assert_eq!(theme.token_file(), &TokensPartial::default());
    }

    #[test]
    fn font_size_is_independent_of_the_palette() {
        let mut theme = Theme::default();
        theme.set_font_size(px(18.0));
        theme.set_palette("Other", Base16Palette::default());
        assert_eq!(theme.font_size(), px(18.0));
    }

    /// Like the font size, the corner style and opacity are the user's, not
    /// the scheme's: a palette swap keeps them, and so does a save.
    #[test]
    fn radius_scale_and_opacity_survive_a_palette_swap_and_a_round_trip() {
        let mut theme = Theme::default();
        theme.set_radius_scale(0.0);
        theme.set_opacity(0.8);
        theme.animations = false;
        theme.set_palette("Other", Base16Palette::default());
        assert_eq!(theme.radius_scale(), 0.0);
        assert_eq!(theme.opacity(), 0.8);
        assert!(!theme.animations);

        let encoded = toml::to_string_pretty(&StoredTheme::from_theme(&theme)).unwrap();
        let restored: StoredTheme = toml::from_str(&encoded).unwrap();
        let restored = restored.into_theme();
        assert_eq!(restored.radius_scale(), 0.0);
        assert_eq!(restored.opacity(), 0.8);
        assert!(!restored.animations);
    }

    /// An accessibility choice outlives the palette and the profile.
    #[test]
    fn high_contrast_survives_a_palette_a_profile_and_a_round_trip() {
        let mut theme = Theme::default();
        assert_eq!(theme.colors.status.error, theme.palette.base08);
        theme.set_high_contrast(true);
        let lifted = theme.colors.status.error;
        assert_ne!(lifted, theme.palette.base08);

        theme.set_token_file((profiles()[1].tokens)().to_partial());
        theme.set_palette("Other", Base16Palette::default());
        assert_eq!(theme.colors.status.error, lifted);

        let encoded = toml::to_string_pretty(&StoredTheme::from_theme(&theme)).unwrap();
        let mut restored = toml::from_str::<StoredTheme>(&encoded)
            .unwrap()
            .into_theme();
        assert_eq!(restored.colors.status.error, lifted);
        restored.set_high_contrast(false);
        assert_eq!(restored.colors.status.error, restored.palette.base08);
    }

    #[test]
    fn a_retired_token_still_loads_and_is_dropped() {
        let stored: StoredTheme =
            toml::from_str("[tokens.size]\ninspector_room = 146.0\ntoast_min_width = 70.0\n")
                .unwrap();
        assert_eq!(stored.retired().len(), 2);
        assert_eq!(stored.token_file(), TokensPartial::default());
    }

    #[test]
    fn a_moved_token_loads_under_its_new_key() {
        let stored: StoredTheme = toml::from_str("[tokens.size]\ntray_icon = 5.0\n").unwrap();
        assert_eq!(stored.retired().len(), 1);
        let file = stored.token_file();
        assert_eq!((file.icon.tray, file.size.tray_icon), (Some(5.0), None));
        let both: StoredTheme =
            toml::from_str("[tokens.size]\ntray_icon = 5.0\n[tokens.icon]\ntray = 6.0\n").unwrap();
        assert_eq!(both.token_file().icon.tray, Some(6.0));
    }

    #[test]
    fn an_untouched_retired_scheme_loads_the_default_scheme() {
        let stored = StoredTheme {
            name: "Default Dark".into(),
            opacity: Some(0.8),
            base16: schemes::retired_palette("Default Dark").unwrap(),
            ..StoredTheme::default()
        };
        let theme = stored.into_theme();
        assert_eq!(theme.name, DEFAULT_SCHEME);
        assert_eq!(theme.palette, Base16Palette::default());
        assert_eq!(theme.opacity(), 0.8);
    }

    #[test]
    fn an_edited_retired_scheme_keeps_its_palette() {
        let mut edited = schemes::retired_palette("Default Dark").unwrap();
        edited.base0a = gpui::hsla(0.5, 1.0, 0.5, 1.0);
        let stored = StoredTheme {
            name: "Default Dark".into(),
            base16: edited,
            ..StoredTheme::default()
        };
        let theme = stored.into_theme();
        assert_eq!(theme.name, "Default Dark");
        assert_eq!(theme.palette, edited);
    }

    /// A `theme.toml` written before these keys existed keeps today's look.
    #[test]
    fn a_theme_file_without_the_new_keys_gets_the_defaults() {
        let theme: StoredTheme = toml::from_str("name = \"Old\"\nfont_size = 13.0\n").unwrap();
        let theme = theme.into_theme();
        assert_eq!(theme.radius_scale(), Theme::DEFAULT_RADIUS_SCALE);
        assert_eq!(theme.opacity(), Theme::DEFAULT_OPACITY);
        assert!(theme.animations);
        assert!(!theme.high_contrast());
    }

    #[test]
    fn surface_clamps_once_and_prefers_the_override() {
        let mut theme = Theme::default();
        theme.set_opacity(0.5);
        assert_eq!(
            theme.surface(None),
            theme.colors.surface_background.opacity(0.5)
        );
        assert_eq!(theme.surface_opacity(Some(0.25)), 0.25);
        assert_eq!(theme.surface_opacity(Some(7.0)), 1.0);
        assert_eq!(theme.surface_opacity(Some(-1.0)), 0.0);
        theme.set_opacity(3.0);
        assert_eq!(theme.opacity(), 1.0);
    }

    #[test]
    fn each_surface_reads_its_own_token() {
        let mut theme = Theme::default();
        theme.set_opacity(0.5);
        let at = |o: f32| theme.colors.surface_background.opacity(o);
        let (half, quarter, most, tenth) = (at(0.5), at(0.25), at(0.75), at(0.1));
        assert_eq!(theme.surface_for(Surface::Dock), half);
        theme.set_token(|f| &mut f.surface.dock, Some(0.25));
        theme.set_token(|f| &mut f.surface.bar, Some(0.75));
        assert_eq!(theme.surface_for(Surface::Dock), quarter);
        assert_eq!(theme.surface_for(Surface::Panel), half);
        assert_eq!(theme.surface_for(Surface::Frame), most);
        theme.set_token(|f| &mut f.surface.frame, Some(0.1));
        assert_eq!(theme.surface_for(Surface::Frame), tenth);
    }

    #[test]
    fn a_nan_optional_token_stays_unset() {
        let mut file = TokensPartial::default();
        file.surface.bar = Some(f32::NAN);
        let (tokens, clamped) = Tokens::resolve(&file);
        assert_eq!(tokens.surface.bar, None);
        assert_eq!(
            clamped[0].to_string(),
            "tokens.surface.bar is not a number, left unset"
        );
    }
}
