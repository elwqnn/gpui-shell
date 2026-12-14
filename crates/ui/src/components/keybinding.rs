//! KeyBinding - the one shortcut display: keycaps, or inline text in a menu row.

use crate::theme::{ActiveTheme, Color, Radius, Spacing, TextRole, border_width, dimension};
use gpui::{IntoElement, RenderOnce, SharedString, prelude::*};

use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;

#[derive(IntoElement)]
#[must_use = "KeyBinding does nothing unless rendered"]
pub struct KeyBinding {
    keys: Vec<SharedString>,
    inline: Option<Color>,
}

impl KeyBinding {
    /// Build a binding from any iterable of key names.
    pub fn new<I, S>(keys: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<SharedString>,
    {
        Self {
            keys: keys.into_iter().map(Into::into).collect(),
            inline: None,
        }
    }

    /// Plain text in `color`, keys joined by spaces, for a row that already has chrome.
    pub fn inline(mut self, color: Color) -> Self {
        self.inline = Some(color);
        self
    }
}

impl RenderOnce for KeyBinding {
    fn render(self, _window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        if let Some(color) = self.inline {
            return Label::new(self.keys.join(" "))
                .size(TextRole::DataSm)
                .color(color)
                .into_any_element();
        }
        let colors = cx.theme().colors();
        h_flex()
            .gap(Spacing::XXSmall.pixels())
            .children(self.keys.into_iter().map(|key| {
                h_flex()
                    .h(dimension(|s| s.control_xsmall))
                    .min_w(dimension(|s| s.control_xsmall))
                    .justify_center()
                    .px(Spacing::Medium.pixels())
                    .rounded(Radius::Small.pixels())
                    .border(border_width())
                    .border_color(colors.border)
                    .child(Label::new(key).size(TextRole::DataSm).color(Color::Muted))
            }))
            .into_any_element()
    }
}
