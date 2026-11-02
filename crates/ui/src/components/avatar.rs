//! Avatar / Facepile / Chip / CountBadge - small data-display primitives.
//!
//! - [`Avatar`]: an app icon via [`Avatar::image`], or initials in a square.
//! - [`Facepile`]: horizontal stack of overlapping avatars.
//! - [`Chip`]: a tag, filled when neutral, outlined in a status colour.
//! - [`CountBadge`]: numeric badge, caps large counts at "99+".

use crate::theme::{ActiveTheme, Color, Radius, Spacing, TextRole, TextSize, radius_px};
use gpui::{
    App, ImageSource, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, Styled, Window,
    div, img, prelude::*, px,
};
use smallvec::SmallVec;

use crate::components::label::{Label, LabelCommon, LineHeightStyle};
use crate::components::stack::h_flex;

// -------------------- Avatar --------------------

/// Avatar size, used by both [`Avatar`] and [`Facepile`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum AvatarSize {
    /// 18 px: a notification card header.
    XSmall,
    /// 24 px: a dock menu header.
    Small,
    /// 30 px: a dock icon.
    #[default]
    Medium,
    /// 40 px: a full dock cell.
    Large,
}

impl AvatarSize {
    fn side(self) -> Pixels {
        px(match self {
            Self::XSmall => 18.,
            Self::Small => 24.,
            Self::Medium => 30.,
            Self::Large => 40.,
        })
    }

    fn radius(self) -> Pixels {
        radius_px(match self {
            Self::XSmall => 5.,
            Self::Small => 6.,
            Self::Medium => 7.,
            Self::Large => 8.,
        })
    }

    fn role(self) -> TextRole {
        match self {
            Self::XSmall => TextRole::ValueXs,
            Self::Small => TextRole::Label,
            Self::Medium => TextRole::Title,
            Self::Large => TextRole::Heading,
        }
    }
}

/// An app icon, or the initials of its name in a base02 square when the app
/// has no icon.
#[derive(IntoElement)]
#[must_use = "Avatar does nothing unless rendered"]
pub struct Avatar {
    name: SharedString,
    size: AvatarSize,
    image: Option<ImageSource>,
}

impl Avatar {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            size: AvatarSize::default(),
            image: None,
        }
    }

    pub fn size(mut self, size: AvatarSize) -> Self {
        self.size = size;
        self
    }

    /// Render the app icon instead of the initials.
    pub fn image(mut self, source: impl Into<ImageSource>) -> Self {
        self.image = Some(source.into());
        self
    }
}

/// The first letter of the first two words, or the first two letters of a
/// single word: `Spotify` gives `SP`.
fn initials_of(name: &str) -> String {
    let mut words = name.split_whitespace();
    let initials: String = match (words.next(), words.next()) {
        (Some(first), Some(second)) => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
        (Some(word), None) => word.chars().take(2).collect(),
        _ => "?".into(),
    };
    initials.to_uppercase()
}

impl RenderOnce for Avatar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let side = self.size.side();
        let radius = self.size.radius();
        h_flex()
            .flex_none()
            .size(side)
            .justify_center()
            .rounded(radius)
            .map(|this| match self.image {
                Some(source) => this.child(img(source).size(side).rounded(radius)),
                None => this
                    .bg(cx.theme().colors().elevated_surface_background)
                    .child(
                        Label::new(initials_of(&self.name))
                            .role(self.size.role())
                            .line_height_style(LineHeightStyle::UiLabel),
                    ),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::initials_of;

    #[test]
    fn initials_take_two_words_or_two_letters() {
        assert_eq!(initials_of("Spotify"), "SP");
        assert_eq!(initials_of("Visual Studio Code"), "VS");
        assert_eq!(initials_of("x"), "X");
        assert_eq!(initials_of("  "), "?");
    }
}

// -------------------- Facepile --------------------

/// A horizontal stack of overlapping [`Avatar`]s.
#[derive(IntoElement)]
#[must_use = "Facepile does nothing unless rendered"]
pub struct Facepile {
    avatars: SmallVec<[Avatar; 4]>,
}

impl Facepile {
    pub fn new() -> Self {
        Self {
            avatars: SmallVec::new(),
        }
    }

    pub fn push(mut self, avatar: Avatar) -> Self {
        self.avatars.push(avatar);
        self
    }
}

impl Default for Facepile {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Facepile {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let avatars = self.avatars;
        h_flex().children(
            avatars
                .into_iter()
                .enumerate()
                .map(|(i, avatar)| div().when(i > 0, |this| this.ml(px(-8.0))).child(avatar)),
        )
    }
}

// -------------------- Chip --------------------

/// Tone of a [`Chip`]: `Default` is a filled base02 chip, the others an
/// outline in their colour.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ChipStyle {
    #[default]
    Default,
    Accent,
    Success,
    Warning,
    Error,
    Info,
}

/// A short state word (a tag): Active, Saved, Paired.
#[derive(IntoElement)]
#[must_use = "Chip does nothing unless rendered"]
pub struct Chip {
    label: SharedString,
    style: ChipStyle,
}

impl Chip {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            style: ChipStyle::Default,
        }
    }

    pub fn style(mut self, style: ChipStyle) -> Self {
        self.style = style;
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let color = match self.style {
            ChipStyle::Default => Color::Muted,
            ChipStyle::Accent => Color::Accent,
            ChipStyle::Success => Color::Success,
            ChipStyle::Warning => Color::Warning,
            ChipStyle::Error => Color::Error,
            ChipStyle::Info => Color::Info,
        };

        h_flex()
            .flex_none()
            .self_start()
            .h(px(20.))
            .px(Spacing::Medium.pixels())
            .rounded(Radius::Full.pixels())
            .map(|this| match self.style {
                ChipStyle::Default => this.bg(colors.elevated_surface_background),
                _ => this.border_1().border_color(color.hsla(colors)),
            })
            .child(Label::new(self.label).role(TextRole::Tag).color(color))
    }
}

// -------------------- CountBadge --------------------

/// A small numeric badge. Counts above 99 render as `99+`.
#[derive(IntoElement)]
#[must_use = "CountBadge does nothing unless rendered"]
pub struct CountBadge {
    count: usize,
}

impl CountBadge {
    pub fn new(count: usize) -> Self {
        Self { count }
    }
}

impl RenderOnce for CountBadge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let label: SharedString = if self.count > 99 {
            "99+".into()
        } else {
            self.count.to_string().into()
        };
        // Make the badge wider than tall but never narrower than it is tall,
        // so single-digit counts stay circular.
        div()
            .min_w(px(18.0))
            .h(px(18.0))
            .px(px(5.0))
            .rounded(Radius::Full.pixels())
            .bg(colors.accent)
            .flex()
            .items_center()
            .justify_center()
            .child(
                Label::new(label)
                    .size(TextSize::XSmall)
                    .color(Color::Custom(colors.background)),
            )
    }
}
