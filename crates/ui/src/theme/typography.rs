//! The UI fonts and the Figma text styles: the one place to switch to Booton.

use gpui::{FontFeatures, FontWeight, Pixels, Rems, px, rems};

use super::tokens::{self, RoleSpec, TextSize, Tokens, Weight};

/// Booton takes `ss02`, `ss05`, `ss06`, `ss12` and `ss15`.
const SANS: (&str, &[&str]) = ("DM Sans", &[]);
const MONO: (&str, &[&str]) = ("DM Mono", &[]);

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

/// The one text scale: a Figma text style, or a bare [`TextSize`] step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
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
    /// A step of the `[tokens.text]` scale: sets the size only, the rest inherits.
    #[strum(disabled)]
    Step(TextSize),
}

impl From<TextSize> for TextRole {
    fn from(size: TextSize) -> Self {
        Self::Step(size)
    }
}

impl TextRole {
    pub fn family(self) -> FontFamily {
        use FontFamily::{Mono, Sans};
        match self {
            Self::Query
            | Self::Heading
            | Self::Title
            | Self::Body
            | Self::Action
            | Self::Label
            | Self::Tag
            | Self::Subtitle
            | Self::Lead
            | Self::Preview
            | Self::Module
            | Self::ModuleStrong
            | Self::Step(_) => Sans,
            Self::Prefix
            | Self::DataSm
            | Self::DataMd
            | Self::DataLg
            | Self::Output
            | Self::Log
            | Self::Display
            | Self::ValueXs
            | Self::ValueSm
            | Self::ValueMd
            | Self::Clock
            | Self::ClockStacked
            | Self::MiniSm
            | Self::MiniMd => Mono,
        }
    }

    pub fn spec(self, tokens: &Tokens) -> RoleSpec {
        let r = &tokens.roles;
        let spec = match self {
            Self::Step(size) => {
                return RoleSpec {
                    size: size.ratio_in(tokens),
                    line_height: 0.0,
                    weight: Weight::Medium,
                };
            }
            Self::Query => &r.query,
            Self::Prefix => &r.prefix,
            Self::Heading => &r.heading,
            Self::Title => &r.title,
            Self::Body => &r.body,
            Self::Action => &r.action,
            Self::Label => &r.label,
            Self::Tag => &r.tag,
            Self::Subtitle => &r.subtitle,
            Self::Lead => &r.lead,
            Self::Preview => &r.preview,
            Self::DataSm => &r.data_sm,
            Self::DataMd => &r.data_md,
            Self::DataLg => &r.data_lg,
            Self::Output => &r.output,
            Self::Log => &r.log,
            Self::Display => &r.display,
            Self::Module => &r.module,
            Self::ModuleStrong => &r.module_strong,
            Self::ValueXs => &r.value_xs,
            Self::ValueSm => &r.value_sm,
            Self::ValueMd => &r.value_md,
            Self::Clock => &r.clock,
            Self::ClockStacked => &r.clock_stacked,
            Self::MiniSm => &r.mini_sm,
            Self::MiniMd => &r.mini_md,
        };
        spec.clone()
    }

    pub fn size(self) -> Rems {
        rems(tokens::with(|t| self.spec(t).size))
    }

    pub fn line_height(self) -> Rems {
        rems(tokens::with(|t| {
            let spec = self.spec(t);
            if spec.line_height > 0. {
                spec.line_height
            } else {
                spec.size * t.text.auto_line_height
            }
        }))
    }

    /// The line height in px at the base size, for layout that counts lines.
    pub fn line_pixels(self) -> Pixels {
        px(self.line_height().0 * tokens::with(|t| t.text.base_size))
    }

    pub fn weight(self) -> FontWeight {
        FontWeight(tokens::with(|t| {
            let w = &t.weight;
            match self.spec(t).weight {
                Weight::Normal => w.normal,
                Weight::Medium => w.medium,
                Weight::Semibold => w.semibold,
                Weight::Bold => w.bold,
            }
        }))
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
        assert!((line - 14. * 1.302).abs() < 0.01);
    }

    #[test]
    fn roles_keep_their_px_sizes_and_weights() {
        let px = |rems: Rems| rems.0 * 13.;
        assert!((px(TextRole::Query.size()) - 20.).abs() < 1e-4);
        assert!((px(TextRole::Query.line_height()) - 26.).abs() < 1e-4);
        assert!((px(TextRole::MiniSm.size()) - 8.).abs() < 1e-4);
        assert_eq!(TextRole::Heading.weight(), FontWeight::SEMIBOLD);
        assert_eq!(TextRole::Body.weight(), FontWeight::MEDIUM);
    }

    #[test]
    fn a_step_is_its_text_size() {
        use strum::IntoEnumIterator;
        for step in TextSize::iter() {
            assert_eq!(TextRole::from(step).size(), step.rems());
        }
    }
}
