//! [`SectionLabel`] - the name and count of a group of rows.

use gpui::{App, IntoElement, RenderOnce, SharedString, Window, prelude::*, px};

use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;
use crate::theme::{Color, Spacing, TextRole};

#[derive(IntoElement)]
#[must_use = "SectionLabel does nothing unless rendered"]
pub struct SectionLabel {
    name: SharedString,
    count: Option<SharedString>,
    flush: bool,
}

impl SectionLabel {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            count: None,
            flush: false,
        }
    }

    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    /// No side padding, for a list that sits flush with its container.
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }
}

impl RenderOnce for SectionLabel {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        h_flex()
            .h(px(28.))
            .flex_none()
            .when(!self.flush, |this| this.px(px(10.)))
            .gap(Spacing::Medium.pixels())
            .child(
                Label::new(self.name.to_uppercase())
                    .role(TextRole::Label)
                    .color(Color::Muted),
            )
            .when_some(self.count, |this, count| {
                this.child(Label::new(count).role(TextRole::DataSm).color(Color::Muted))
            })
    }
}
