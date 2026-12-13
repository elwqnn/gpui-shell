use gpui::{AnyElement, App, IntoElement, RenderOnce, Styled, Window, div, prelude::*};

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::stack::h_flex;
use crate::theme::{ActiveTheme, Color, Level, Radius, Spacing, TextRole, border_width, dimension};
use crate::traits::StyledExt;

pub(crate) fn field_chrome<E: Styled>(el: E, focused: bool, error: bool, cx: &App) -> E {
    let colors = cx.theme().colors();
    let border = if error {
        colors.level(Level::Error).fg
    } else if focused {
        colors.border_focused
    } else {
        colors.border
    };
    el.px(Spacing::Large.pixels())
        .gap(Spacing::Medium.pixels())
        .rounded(Radius::Large.pixels())
        .border(border_width())
        .border_color(border)
        .bg(colors.background)
        .text_role(TextRole::Body)
}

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

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }
}

impl RenderOnce for InputField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        field_chrome(
            h_flex().w_full().h(dimension(|s| s.control_large)),
            self.focused,
            self.error,
            cx,
        )
        .text_color(cx.theme().colors().text)
        .when_some(self.icon, |this, icon| {
            this.child(Icon::new(icon).size(IconSize::Medium).color(Color::Muted))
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
