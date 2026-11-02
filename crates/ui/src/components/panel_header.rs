//! [`PanelHeader`] - the title row of a panel or an expanded section.

use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Window, div, prelude::*,
    px,
};
use smallvec::SmallVec;

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;
use crate::theme::{Color, Spacing, TextRole};

#[derive(IntoElement)]
#[must_use = "PanelHeader does nothing unless rendered"]
pub struct PanelHeader {
    title: SharedString,
    glyph: Option<IconName>,
    trailing: SmallVec<[AnyElement; 2]>,
}

impl PanelHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            glyph: None,
            trailing: SmallVec::new(),
        }
    }

    pub fn glyph(mut self, glyph: IconName) -> Self {
        self.glyph = Some(glyph);
        self
    }
}

impl ParentElement for PanelHeader {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.trailing.extend(elements);
    }
}

impl RenderOnce for PanelHeader {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        h_flex()
            .w_full()
            .min_h(px(32.))
            .pl(px(10.))
            .gap(Spacing::Medium.pixels())
            .when_some(self.glyph, |this, glyph| {
                this.child(
                    Icon::new(glyph)
                        .size(IconSize::design(14.))
                        .color(Color::Accent),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(self.title).role(TextRole::Title).truncate()),
            )
            .child(h_flex().flex_none().children(self.trailing))
    }
}
