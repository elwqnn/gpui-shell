//! Font families and text roles: the one place to change the UI fonts.
//!
//! Each [`TextRole`] is one local text style of the Figma file. The files of
//! both families ship in `crates/assets/fonts`.

use gpui::{FontFeatures, FontWeight, Rems, rems};

use super::Theme;

/// Labels. Booton swaps in here with the features `ss02`, `ss05`, `ss06`,
/// `ss12` and `ss15`.
const SANS: (&str, &[&str]) = ("DM Sans", &[]);
/// Values.
const MONO: (&str, &[&str]) = ("DM Mono", &[]);

/// Line height of an "auto" Figma style: the ascender plus the descender of
/// the DM fonts (992 + 310 per 1000 em).
const AUTO_LINE_HEIGHT: f32 = 1.302;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFamily {
    Sans,
    Mono,
}

impl FontFamily {
    fn spec(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Sans => SANS,
            Self::Mono => MONO,
        }
    }

    pub fn name(self) -> &'static str {
        self.spec().0
    }

    pub fn features(self) -> FontFeatures {
        FontFeatures(
            self.spec()
                .1
                .iter()
                .map(|tag| (tag.to_string(), 1))
                .collect::<Vec<_>>()
                .into(),
        )
    }
}

/// A text style of the design: family, size, weight and line height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextRole {
    Query,
    Prefix,
    Heading,
    Title,
    Body,
    Action,
    Label,
    Tag,
    Subtitle,
    Lead,
    Preview,
    DataSm,
    DataMd,
    DataLg,
    Output,
    Log,
    Display,
    Module,
    ModuleStrong,
    ValueXs,
    ValueSm,
    ValueMd,
    Clock,
    ClockStacked,
    MiniSm,
    MiniMd,
}

impl TextRole {
    /// Family, size and line height in px (`None` is auto), weight.
    const fn spec(self) -> (FontFamily, f32, Option<f32>, FontWeight) {
        use FontFamily::{Mono, Sans};
        const MEDIUM: FontWeight = FontWeight::MEDIUM;
        const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;
        match self {
            Self::Query => (Sans, 20., Some(26.), MEDIUM),
            Self::Prefix => (Mono, 20., Some(26.), MEDIUM),
            Self::Heading => (Sans, 18., Some(24.), SEMIBOLD),
            Self::Title => (Sans, 15., Some(20.), SEMIBOLD),
            Self::Body => (Sans, 13., Some(18.), MEDIUM),
            Self::Action => (Sans, 13., Some(18.), SEMIBOLD),
            Self::Label => (Sans, 12., Some(16.), SEMIBOLD),
            Self::Tag => (Sans, 12., Some(16.), MEDIUM),
            Self::Subtitle => (Sans, 13., Some(16.), MEDIUM),
            Self::Lead => (Sans, 15., Some(20.), MEDIUM),
            Self::Preview => (Sans, 15., Some(22.), MEDIUM),
            Self::DataSm => (Mono, 12., Some(16.), MEDIUM),
            Self::DataMd => (Mono, 13., Some(18.), MEDIUM),
            Self::DataLg => (Mono, 15., Some(20.), MEDIUM),
            Self::Output => (Mono, 15., Some(24.), MEDIUM),
            Self::Log => (Mono, 13., Some(20.), MEDIUM),
            Self::Display => (Mono, 44., Some(52.), MEDIUM),
            Self::Module => (Sans, 13., None, MEDIUM),
            Self::ModuleStrong => (Sans, 13., None, SEMIBOLD),
            Self::ValueXs => (Mono, 11., None, MEDIUM),
            Self::ValueSm => (Mono, 12., None, MEDIUM),
            Self::ValueMd => (Mono, 13., None, MEDIUM),
            Self::Clock => (Mono, 14., None, MEDIUM),
            Self::ClockStacked => (Mono, 13., Some(17.), MEDIUM),
            Self::MiniSm => (Mono, 8., None, MEDIUM),
            Self::MiniMd => (Mono, 9., None, MEDIUM),
        }
    }

    pub fn family(self) -> FontFamily {
        self.spec().0
    }

    /// Size in rems, so a role follows the theme's font size: the design
    /// sizes assume the default 13 px base.
    pub fn size(self) -> Rems {
        rems(self.spec().1 / Self::base())
    }

    pub fn line_height(self) -> Rems {
        let (_, size, line_height, _) = self.spec();
        rems(line_height.unwrap_or(size * AUTO_LINE_HEIGHT) / Self::base())
    }

    pub fn weight(self) -> FontWeight {
        self.spec().3
    }

    fn base() -> f32 {
        Theme::DEFAULT_FONT_SIZE.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_is_the_base_size_and_values_are_mono() {
        assert_eq!(TextRole::Body.size(), rems(1.));
        assert_eq!(TextRole::Body.family(), FontFamily::Sans);
        for role in [TextRole::DataSm, TextRole::DataMd, TextRole::ValueXs] {
            assert_eq!(role.family(), FontFamily::Mono, "{role:?}");
        }
    }

    #[test]
    fn auto_line_height_follows_the_font_metrics() {
        let line: f32 = TextRole::Clock.line_height().0 * 13.;
        assert!((line - 14. * AUTO_LINE_HEIGHT).abs() < 0.01);
    }
}
