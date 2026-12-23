//! Base16 palette → [`ThemeColors`] derivation.

use gpui::Hsla;
use serde::{Deserialize, Serialize};

use super::color_string::{self, hsla_to_oklch, oklch_to_hsla_in_gamut};
use super::colors::{StatusColors, ThemeColors};
use super::contrast::{CONTRAST_PAIRS, composite, contrast_ratio, state_backgrounds};
use super::motion::mix;
use super::tokens::{Slot, StateTokens};
use super::{Appearance, Theme};

/// Fully transparent, for the token slots that are meant to be invisible.
const TRANSPARENT: Hsla = Hsla {
    h: 0.0,
    s: 0.0,
    l: 0.0,
    a: 0.0,
};

/// A Base16 color palette: the 16 slots, parsed into [`Hsla`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Base16Palette {
    #[serde(with = "super::color_string::required")]
    pub base00: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base01: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base02: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base03: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base04: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base05: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base06: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base07: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base08: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base09: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base0a: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base0b: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base0c: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base0d: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base0e: Hsla,
    #[serde(with = "super::color_string::required")]
    pub base0f: Hsla,
}

impl Base16Palette {
    /// Parse 16 color strings (`base00` through `base0F`, in order).
    pub fn from_hex(colors: &[&str; 16]) -> anyhow::Result<Self> {
        let parse = |idx: usize| -> anyhow::Result<Hsla> {
            color_string::parse(colors[idx]).map_err(|e| anyhow::anyhow!("base{idx:02x}: {e}"))
        };
        Ok(Self {
            base00: parse(0)?,
            base01: parse(1)?,
            base02: parse(2)?,
            base03: parse(3)?,
            base04: parse(4)?,
            base05: parse(5)?,
            base06: parse(6)?,
            base07: parse(7)?,
            base08: parse(8)?,
            base09: parse(9)?,
            base0a: parse(10)?,
            base0b: parse(11)?,
            base0c: parse(12)?,
            base0d: parse(13)?,
            base0e: parse(14)?,
            base0f: parse(15)?,
        })
    }

    /// Whether this palette is a light or a dark scheme, judged by the
    /// lightness of its default background.
    pub fn appearance(&self) -> Appearance {
        if self.base00.l < 0.5 {
            Appearance::Dark
        } else {
            Appearance::Light
        }
    }

    /// The 16 slots in order, for preview swatches.
    pub fn swatches(&self) -> [Hsla; 16] {
        [
            self.base00,
            self.base01,
            self.base02,
            self.base03,
            self.base04,
            self.base05,
            self.base06,
            self.base07,
            self.base08,
            self.base09,
            self.base0a,
            self.base0b,
            self.base0c,
            self.base0d,
            self.base0e,
            self.base0f,
        ]
    }

    /// The colour in `slot`.
    pub fn slot(&self, slot: Slot) -> Hsla {
        self.swatches()[slot as usize]
    }

    /// Expand this palette into the full semantic colour set, on the
    /// default state rules.
    pub fn into_colors(self) -> ThemeColors {
        self.into_colors_with(&StateTokens::default(), false)
    }

    /// Expand this palette into the full semantic colour set, on `state`.
    /// The status colours are the palette's own, or with `high_contrast` as
    /// light or dark as they must be to read.
    pub fn into_colors_with(self, state: &StateTokens, high_contrast: bool) -> ThemeColors {
        let at = |slot| self.slot(slot);
        let fg = at(state.text);
        let accent = at(state.accent);

        let mut colors = ThemeColors {
            background: at(state.background),
            surface_background: at(state.surface),
            elevated_surface_background: at(state.elevated),

            // `border_variant` is the *subtler* of the two - it separates
            // related content, so it sits one step closer to the surface than
            // `border` does.
            border: at(state.border),
            border_variant: at(state.border_variant),
            border_focused: accent,
            border_selected: accent,
            border_disabled: at(state.border_disabled),
            border_transparent: TRANSPARENT,

            text: fg,
            text_muted: at(state.text_muted),
            text_placeholder: at(state.text_placeholder),
            text_disabled: at(state.text_disabled),
            text_accent: accent,

            icon: at(state.icon),
            icon_muted: at(state.icon_muted),
            icon_disabled: at(state.icon_disabled),
            icon_accent: accent,

            // Filled controls reuse the surface ramp so they read as raised
            // chips against the background.
            element_background: at(state.element_background),
            element_hover: composite(fg.alpha(state.element_hover_alpha), at(state.element_hover)),
            element_active: at(state.element_active),
            element_selected: accent.alpha(state.element_selected_alpha),
            element_disabled: at(state.element_disabled),

            // Ghost controls tint with the foreground, so the same alphas
            // darken on a light scheme and lighten on a dark one.
            ghost_element_background: TRANSPARENT,
            ghost_element_hover: fg.alpha(state.ghost_hover_alpha),
            ghost_element_active: fg.alpha(state.ghost_active_alpha),
            ghost_element_selected: accent.alpha(state.ghost_selected_alpha),
            ghost_element_disabled: TRANSPARENT,

            status: self.status_colors(state, |color| color),

            accent,
        };
        let backgrounds: Vec<Hsla> = state_backgrounds(&colors)
            .into_iter()
            .map(|(_, bg)| bg)
            .collect();
        let over = |backgrounds: &[Hsla], c: Hsla, min: f32| {
            backgrounds.iter().all(|bg| contrast_ratio(c, *bg) >= min)
        };
        if state.lift_muted {
            for pair in &CONTRAST_PAIRS {
                if let Some(full) = pair.full {
                    let (full, min) = (full(&colors), (pair.min)(state));
                    let muted = pair.color(&colors);
                    *(pair.fg)(&mut colors) = lift(
                        muted,
                        |t| mix(muted, full, t),
                        |c| over(&backgrounds, c, min),
                    )
                    .unwrap_or(full);
                }
            }
        }
        if high_contrast {
            // `state_backgrounds` leads with the background and the surface.
            let reads = |c: Hsla| over(&backgrounds[..2], c, state.min_text_contrast);
            let shows = |c: Hsla| over(&backgrounds, c, state.min_icon_contrast);
            let end = match self.appearance() {
                Appearance::Dark => 1.,
                Appearance::Light => 0.,
            };
            colors.status = self.status_colors(state, |color| {
                // Only the lightness moves, so an error stays red and apart from a warning.
                let (l, c, h) = hsla_to_oklch(color);
                let toward = |t| oklch_to_hsla_in_gamut(l + (end - l) * t, c, h, color.a);
                lift(color, toward, |c| reads(c) && shows(c))
                    .or_else(|| lift(color, toward, shows))
                    .unwrap_or_else(|| toward(1.))
            });
        }
        colors
    }

    /// Each status flavor gets its foreground from the palette, through
    /// `legible` for the ones that say something, then a surface fill and a
    /// border derived by alpha.
    fn status_colors(self, state: &StateTokens, legible: impl Fn(Hsla) -> Hsla) -> StatusColors {
        let [
            (info, info_background, info_border),
            (success, success_background, success_border),
            (warning, warning_background, warning_border),
            (error, error_background, error_border),
            (hint, hint_background, hint_border),
            (hidden, hidden_background, hidden_border),
            (ignored, ignored_background, ignored_border),
        ] = [
            legible(self.slot(state.info)),
            legible(self.slot(state.success)),
            legible(self.slot(state.warning)),
            legible(self.slot(state.error)),
            legible(self.slot(state.hint)),
            self.slot(state.hidden),
            self.slot(state.ignored),
        ]
        .map(|fg| status_triplet(fg, state));

        StatusColors {
            info,
            info_background,
            info_border,
            success,
            success_background,
            success_border,
            warning,
            warning_background,
            warning_border,
            error,
            error_background,
            error_border,
            hint,
            hint_background,
            hint_border,
            hidden,
            hidden_background,
            hidden_border,
            ignored,
            ignored_background,
            ignored_border,
        }
    }

    /// Build a complete [`Theme`] from this palette, at the default font size.
    pub fn into_theme(self, name: impl Into<gpui::SharedString>) -> Theme {
        Theme::from_palette(name, self)
    }

    /// The dark and light palettes in one `matugen image --json hex` run's stdout.
    pub fn from_matugen_json(stdout: &[u8]) -> anyhow::Result<WallpaperPalettes> {
        let json: serde_json::Value = serde_json::from_slice(stdout)
            .map_err(|e| anyhow::anyhow!("Failed to parse matugen output: {e}"))?;

        // Matugen nests colors as base16.baseXX.{dark,light}.color
        let base16 = json
            .get("base16")
            .ok_or_else(|| anyhow::anyhow!("Missing base16 colors in matugen output"))?;
        let palette = |mode: &str| -> anyhow::Result<Self> {
            let colors: [&str; 16] = std::array::from_fn(|slot| {
                base16
                    .get(format!("base{slot:02x}"))
                    .and_then(|b| b.get(mode))
                    .and_then(|m| m.get("color"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("#000000")
            });
            Self::from_hex(&colors)
        };

        Ok(WallpaperPalettes {
            dark: palette("dark")?,
            light: palette("light")?,
        })
    }
}

/// Both modes of a wallpaper's generated theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallpaperPalettes {
    pub dark: Base16Palette,
    pub light: Base16Palette,
}

fn status_triplet(fg: Hsla, state: &StateTokens) -> (Hsla, Hsla, Hsla) {
    (
        fg,
        fg.alpha(state.status_background_alpha),
        fg.alpha(state.status_border_alpha),
    )
}

/// `from` when it `passes`, else the first colour of `toward` (0 to 1) that
/// does; `None` when even its end falls short.
fn lift(from: Hsla, toward: impl Fn(f32) -> Hsla, passes: impl Fn(Hsla) -> bool) -> Option<Hsla> {
    if passes(from) {
        return Some(from);
    }
    if !passes(toward(1.)) {
        return None;
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..20 {
        let t = (lo + hi) / 2.;
        if passes(toward(t)) {
            hi = t;
        } else {
            lo = t;
        }
    }
    Some(toward(hi))
}

impl Default for Base16Palette {
    /// Earthy, used when no theme file exists yet and as the fallback when
    /// one fails to parse.
    fn default() -> Self {
        Self::from_hex(&super::schemes::EARTHY).expect("the built-in default palette must parse")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_palette_parses_and_is_dark() {
        let palette = Base16Palette::default();
        assert_eq!(palette.appearance(), Appearance::Dark);
        assert_eq!(palette.swatches().len(), 16);
    }

    #[test]
    fn appearance_follows_background_lightness() {
        let mut light = Base16Palette::default();
        std::mem::swap(&mut light.base00, &mut light.base07);
        assert_eq!(light.appearance(), Appearance::Light);
    }

    /// A "variant" border must be subtler than the default one, i.e. closer
    /// to the surface it sits on.
    #[test]
    fn border_variant_is_subtler_than_border() {
        let colors = Base16Palette::default().into_colors();
        let contrast = |c: Hsla| (c.l - colors.surface_background.l).abs();
        assert!(
            contrast(colors.border_variant) < contrast(colors.border),
            "border_variant must sit closer to the surface than border"
        );
    }

    /// The other bug: `text` and `text_muted` both resolved to `base05`, so
    /// "muted" text was not actually muted.
    #[test]
    fn foreground_ramp_is_strictly_descending() {
        let colors = Base16Palette::default().into_colors();
        // Dark scheme: each step down the ramp gets darker.
        assert!(colors.text.l > colors.text_muted.l);
        assert!(colors.text_muted.l > colors.text_disabled.l);
    }

    #[test]
    fn status_surfaces_are_translucent_versions_of_their_foreground() {
        let colors = Base16Palette::default().into_colors();
        for (fg, bg, border) in [
            (
                colors.status.error,
                colors.status.error_background,
                colors.status.error_border,
            ),
            (
                colors.status.success,
                colors.status.success_background,
                colors.status.success_border,
            ),
        ] {
            assert_eq!(fg.a, 1.0);
            assert_eq!(bg.h, fg.h);
            assert!(bg.a < border.a && border.a < fg.a);
        }
    }

    /// Light schemes darken, dark ones lighten, and the hue holds.
    #[test]
    fn a_lifted_status_keeps_its_hue() {
        let dark = Base16Palette::default();
        let mut light = dark;
        std::mem::swap(&mut light.base00, &mut light.base07);
        std::mem::swap(&mut light.base01, &mut light.base06);
        std::mem::swap(&mut light.base02, &mut light.base05);
        light.base0b = dark.base0c;
        // Leaves the gamut on the way down: a clipped channel turns it red.
        light.base09 = gpui::rgb(0xff8800).into();
        let state = StateTokens::default();
        let status = |palette: Base16Palette| palette.into_colors_with(&state, true).status;
        for (palette, slot, status, lighter) in [
            (light, light.base09, status(light).warning, false),
            (dark, dark.base08, status(dark).error, true),
            (light, light.base0b, status(light).success, false),
        ] {
            let (from, to) = (hsla_to_oklch(slot), hsla_to_oklch(status));
            assert_eq!(to.0 > from.0, lighter, "{:?}", palette.appearance());
            assert!((to.0 - from.0).abs() > 0.01);
            assert!((to.2 - from.2).abs() < 1., "{from:?} {to:?}");
        }
    }

    /// On a grey where no lightness reaches the text minimum, a status still
    /// reaches the icon one.
    #[test]
    fn a_status_shows_on_a_mid_grey_scheme() {
        let state = StateTokens::default();
        let grey = Base16Palette {
            base00: gpui::rgb(0x707070).into(),
            base01: gpui::rgb(0x7c7c7c).into(),
            base02: gpui::rgb(0x808080).into(),
            base08: gpui::rgb(0xab4642).into(),
            ..Default::default()
        };
        let colors = grey.into_colors_with(&state, true);
        for (on, bg) in state_backgrounds(&colors) {
            let ratio = contrast_ratio(colors.status.error, bg);
            assert!(ratio >= state.min_icon_contrast, "{on}: {ratio:.2}");
        }
        // Not all the way to white, which says nothing.
        assert!(hsla_to_oklch(colors.status.error).0 < 0.99);
    }

    #[test]
    fn ghost_states_are_transparent_at_rest_and_tint_when_interactive() {
        let colors = Base16Palette::default().into_colors();
        assert_eq!(colors.ghost_element_background.a, 0.0);
        assert!(colors.ghost_element_hover.a > 0.0);
        assert!(colors.ghost_element_active.a > colors.ghost_element_hover.a);
    }

    #[test]
    fn from_hex_reports_which_slot_failed() {
        let mut colors = ["#000000"; 16];
        colors[9] = "not-a-color";
        let err = Base16Palette::from_hex(&colors).unwrap_err().to_string();
        assert!(err.contains("base09"), "unhelpful error: {err}");
    }
}
