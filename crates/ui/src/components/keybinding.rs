//! KeyBinding - display-only keycap strip for keyboard shortcuts.

use crate::theme::{ActiveTheme, Color, Spacing, TextRole, radius_px};
use gpui::{IntoElement, RenderOnce, SharedString, prelude::*, px};

use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;

#[derive(IntoElement)]
#[must_use = "KeyBinding does nothing unless rendered"]
pub struct KeyBinding {
    keys: Vec<SharedString>,
}

impl KeyBinding {
    /// Build a binding from any iterable of key names. Use words, not
    /// symbols: `enter`, `shift enter`, `tab`, `esc`.
    pub fn new<I, S>(keys: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<SharedString>,
    {
        Self {
            keys: keys.into_iter().map(Into::into).collect(),
        }
    }
}

impl RenderOnce for KeyBinding {
    fn render(self, _window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let colors = cx.theme().colors();
        h_flex()
            .gap(Spacing::XXSmall.pixels())
            .children(self.keys.into_iter().map(|key| {
                h_flex()
                    .h(px(20.))
                    .min_w(px(20.))
                    .justify_center()
                    .px(Spacing::Small.pixels())
                    .rounded(radius_px(5.))
                    .border_1()
                    .border_color(colors.border)
                    .child(Label::new(key).role(TextRole::DataSm).color(Color::Muted))
            }))
    }
}
