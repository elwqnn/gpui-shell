use gpui::{AnyElement, App, IntoElement, RenderOnce, Styled, Window, div, prelude::*, px};

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::stack::h_flex;
use crate::theme::{ActiveTheme, Color, Radius, Spacing, TextRole};
use crate::traits::StyledExt;

/// The well of a text field: base00, 32px high, a 1px border in base02, the
/// accent when focused, base08 on an error.
pub(crate) fn field_chrome<E: Styled>(el: E, focused: bool, error: bool, cx: &App) -> E {
    let colors = cx.theme().colors();
    let border = if error {
        colors.status.error
    } else if focused {
        colors.border_focused
    } else {
        colors.border
    };
    el.px(px(10.))
        .gap(Spacing::Medium.pixels())
        .rounded(Radius::Large.pixels())
        .border_1()
        .border_color(border)
        .bg(colors.background)
        .text_role(TextRole::Body)
}

/// A text field around an input line, such as [`render_masked_input_line`]
/// for a password.
///
/// [`render_masked_input_line`]: super::render_masked_input_line
#[derive(IntoElement)]
#[must_use = "InputField does nothing unless rendered"]
pub struct InputField {
    content: AnyElement,
    icon: Option<IconName>,
    focused: bool,
    error: bool,
}

impl InputField {
    pub fn new(content: impl IntoElement) -> Self {
        Self {
            content: content.into_any_element(),
            icon: None,
            focused: false,
            error: false,
        }
    }

    /// A 14px leading icon.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Pair it with a [`Banner::line`](crate::Banner::line) under the field.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }
}

impl RenderOnce for InputField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        field_chrome(h_flex().w_full().h(px(32.)), self.focused, self.error, cx)
            .text_color(cx.theme().colors().text)
            .when_some(self.icon, |this, icon| {
                this.child(
                    Icon::new(icon)
                        .size(IconSize::design(14.))
                        .color(Color::Muted),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(self.content),
            )
    }
}
