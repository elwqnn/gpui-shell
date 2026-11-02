//! [`EmptyState`] - what an empty list shows: the fact, no instruction.

use gpui::{App, IntoElement, RenderOnce, SharedString, Window, prelude::*};

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::v_flex;
use crate::theme::{Color, Spacing, TextRole};

/// A centred message under a 20px ring glyph.
#[derive(IntoElement)]
#[must_use = "EmptyState does nothing unless rendered"]
pub struct EmptyState {
    message: SharedString,
    glyph: bool,
}

impl EmptyState {
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self {
            message: message.into(),
            glyph: true,
        }
    }

    pub fn glyph(mut self, glyph: bool) -> Self {
        self.glyph = glyph;
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        v_flex()
            .w_full()
            .items_center()
            .gap(Spacing::Medium.pixels())
            .px(Spacing::Large.pixels())
            .py(Spacing::XXXLarge.pixels())
            .when(self.glyph, |this| {
                this.child(
                    Icon::new(IconName::GlyphRing)
                        .size(IconSize::design(20.))
                        .color(Color::Disabled),
                )
            })
            .child(
                Label::new(self.message)
                    .role(TextRole::Body)
                    .color(Color::Muted),
            )
    }
}
