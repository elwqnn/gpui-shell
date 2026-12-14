//! [`StyledExt`] - layout, border and font shorthands on top of [`gpui::Styled`].

use crate::theme::{ActiveTheme, FontFamily, TextRole};
use gpui::{App, Styled};

/// Shorthand methods on top of [`gpui::Styled`].
pub trait StyledExt: Styled + Sized {
    /// Horizontal flex row with centered children.
    fn h_flex(self) -> Self {
        self.flex().flex_row().items_center()
    }

    /// Vertical flex column.
    fn v_flex(self) -> Self {
        self.flex().flex_col()
    }

    /// Theme border color.
    fn border_primary(self, cx: &App) -> Self {
        self.border_color(cx.theme().colors().border)
    }

    /// Theme muted border color.
    fn border_muted(self, cx: &App) -> Self {
        self.border_color(cx.theme().colors().border_variant)
    }

    /// Theme keyboard-focus border color.
    fn border_focused(self, cx: &App) -> Self {
        self.border_color(cx.theme().colors().border_focused)
    }

    fn ui_font(self) -> Self {
        self.font_family(FontFamily::Sans.name())
            .font_features(FontFamily::Sans.features())
            .font_weight(TextRole::Body.weight())
    }

    fn text_role(self, role: impl Into<TextRole>) -> Self {
        let role = role.into();
        if let TextRole::Step(_) = role {
            return self.text_size(role.size());
        }
        let family = role.family();
        self.font_family(family.name())
            .font_features(family.features())
            .text_size(role.size())
            .line_height(role.line_height())
            .font_weight(role.weight())
    }
}

impl<E: Styled + Sized> StyledExt for E {}
