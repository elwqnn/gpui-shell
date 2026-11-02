//! A named, selectable Base16 palette.

use gpui::{Hsla, SharedString};

use super::base16::Base16Palette;

/// A named Base16 scheme - built in, from Stylix, or fetched from a Tinted
/// Theming repository.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeScheme {
    /// Display name.
    pub name: SharedString,
    /// Short description (typically `"<provider> — <author>"`).
    pub description: SharedString,
    /// The 16 colors this scheme is made of.
    pub palette: Base16Palette,
}

impl ThemeScheme {
    pub fn new(
        name: impl Into<SharedString>,
        description: impl Into<SharedString>,
        palette: Base16Palette,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            palette,
        }
    }

    /// Colors for the preview strip on a scheme card: the surface ramp
    /// followed by the eight accents.
    pub fn preview_colors(&self) -> Vec<Hsla> {
        let p = &self.palette;
        vec![
            p.base00, p.base01, p.base02, p.base05, p.base08, p.base09, p.base0a, p.base0b,
            p.base0c, p.base0d, p.base0e, p.base0f,
        ]
    }
}

pub const DEFAULT_SCHEME: &str = "Earthy";

/// With their palette, so only an untouched copy moves to the default.
const RETIRED_SCHEMES: [(&str, [&str; 16]); 1] = [(
    "Default Dark",
    [
        "#181818", "#282828", "#383838", "#585858", "#b8b8b8", "#d8d8d8", "#e8e8e8", "#f8f8f8",
        "#ab4642", "#dc9656", "#f7ca88", "#a1b56c", "#86c1b9", "#7cafc2", "#ba8baf", "#a16946",
    ],
)];

pub(crate) fn retired_palette(name: &str) -> Option<Base16Palette> {
    RETIRED_SCHEMES
        .iter()
        .find(|(retired, _)| *retired == name)
        .map(|(_, colors)| Base16Palette::from_hex(colors).expect("the retired palettes parse"))
}

pub(crate) const EARTHY: [&str; 16] = [
    "#151513", "#282825", "#575851", "#7a7b72", "#9fa094", "#e4dcc8", "#efe8d8", "#f8f2e6",
    "#ba4c3e", "#b4744c", "#e49926", "#817e4c", "#a9bab3", "#596b63", "#9797ba", "#884b25",
];

const BUILTIN: [(&str, &str, [&str; 16]); 7] = [
    (DEFAULT_SCHEME, "Built-in — the shell's own scheme", EARTHY),
    (
        "Warm",
        "Built-in — deep red and amber",
        [
            "#2a080d", "#450e15", "#5c1a1e", "#8a4a44", "#c2a98f", "#f5e9ce", "#faf2e2", "#fffaf0",
            "#bc2d29", "#dd5533", "#ffa102", "#a89a5e", "#e0a17f", "#8a67bd", "#432e6f", "#6a2b11",
        ],
    ),
    (
        "Gruvbox Dark",
        "Built-in — the Gruvbox dark palette",
        [
            "#282828", "#3c3836", "#504945", "#665c54", "#bdae93", "#d5c4a1", "#ebdbb2", "#fbf1c7",
            "#fb4934", "#fe8019", "#fabd2f", "#b8bb26", "#8ec07c", "#83a598", "#d3869b", "#d65d0e",
        ],
    ),
    (
        "Rosé Pine",
        "Built-in — the Rosé Pine palette",
        [
            "#191724", "#1f1d2e", "#26233a", "#6e6a86", "#908caa", "#e0def4", "#e0def4", "#524f67",
            "#eb6f92", "#f6c177", "#ebbcba", "#31748f", "#9ccfd8", "#c4a7e7", "#f6c177", "#524f67",
        ],
    ),
    (
        "Catppuccin Mocha",
        "Built-in — the Catppuccin Mocha palette",
        [
            "#1e1e2e", "#181825", "#313244", "#45475a", "#585b70", "#cdd6f4", "#f5e0dc", "#b4befe",
            "#f38ba8", "#fab387", "#f9e2af", "#a6e3a1", "#94e2d5", "#89b4fa", "#cba6f7", "#f2cdcd",
        ],
    ),
    (
        "Everforest Dark",
        "Built-in — the Everforest dark palette",
        [
            "#1e2326", "#272e33", "#414b50", "#859289", "#9da9a0", "#d3c6aa", "#e4e1cd", "#fdf6e3",
            "#e67e80", "#e69875", "#dbbc7f", "#a7c080", "#83c092", "#7fbbb3", "#d699b6", "#9da9a0",
        ],
    ),
    (
        "Nord",
        "Built-in — the Nord palette",
        [
            "#2e3440", "#3b4252", "#434c5e", "#4c566a", "#d8dee9", "#e5e9f0", "#eceff4", "#8fbcbb",
            "#bf616a", "#d08770", "#ebcb8b", "#a3be8c", "#88c0d0", "#81a1c1", "#b48ead", "#5e81ac",
        ],
    ),
];

/// The schemes that ship with the shell, available before any theme
/// repository has been cloned.
pub fn builtin_schemes() -> Vec<ThemeScheme> {
    BUILTIN
        .iter()
        .map(|(name, description, colors)| {
            let palette =
                Base16Palette::from_hex(colors).expect("the built-in palettes must parse");
            ThemeScheme::new(*name, *description, palette)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_schemes_are_the_seven_figma_modes_with_earthy_first() {
        let schemes = builtin_schemes();
        let names: Vec<&str> = schemes.iter().map(|s| s.name.as_ref()).collect();
        assert_eq!(
            names,
            [
                "Earthy",
                "Warm",
                "Gruvbox Dark",
                "Rosé Pine",
                "Catppuccin Mocha",
                "Everforest Dark",
                "Nord"
            ]
        );
        assert_eq!(schemes[0].palette, Base16Palette::default());
        assert!(schemes.iter().all(|s| s.palette.appearance().is_dark()));
    }
}
