//! Base16 palettes offered by the gallery and the showcase.
//!
//! Shared by both binaries so the two views always exercise the same set.

use std::sync::OnceLock;

use ui::{Base16Palette, ThemeScheme, builtin_schemes};

/// Palettes offered by the switcher.
///
/// A deliberately varied set: the whole point of deriving ~50 tokens from
/// 16 colors is that the derivation has to hold up on palettes it was not
/// tuned against. A light scheme and a low-contrast one catch far more than
/// another dark grey would.
///
/// Parsed once. The switcher is rebuilt on every frame, and every animated
/// component on screen drives frames - so anything allocated here would be
/// allocated dozens of times a second for a list that never changes.
pub fn schemes() -> &'static [ThemeScheme] {
    static SCHEMES: OnceLock<Vec<ThemeScheme>> = OnceLock::new();
    SCHEMES.get_or_init(|| {
        let mut schemes = builtin_schemes();
        for (name, description, colors) in EXTRA_SCHEMES {
            match Base16Palette::from_hex(colors) {
                Ok(palette) => schemes.push(ThemeScheme::new(*name, *description, palette)),
                // A malformed palette here is a typo in this file, not user
                // input - surface it rather than silently showing fewer schemes.
                Err(err) => eprintln!("story: scheme `{name}` is malformed: {err}"),
            }
        }
        schemes
    })
}

type SchemeSpec = (&'static str, &'static str, &'static [&'static str; 16]);

static EXTRA_SCHEMES: &[SchemeSpec] = &[(
    "Solarized Light",
    "Light scheme - checks the derived tints invert correctly",
    &[
        "#fdf6e3", "#eee8d5", "#93a1a1", "#839496", "#657b83", "#586e75", "#073642", "#002b36",
        "#dc322f", "#cb4b16", "#b58900", "#859900", "#2aa198", "#268bd2", "#6c71c4", "#d33682",
    ],
)];
