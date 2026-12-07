//! Radio - a two-state circle toggle for mutually exclusive choices.

use std::rc::Rc;

use crate::theme::{
    ActiveTheme, Color, IconSize, Radius, Spacing, border_width, dimension, motion,
};
use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*};

use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;
use crate::theme::TextSize;
use crate::traits::{Disableable, ToggleHandler, ToggleState, Toggleable};

/// A radio button with optional inline label.
#[derive(IntoElement)]
#[must_use = "Radio does nothing unless rendered"]
pub struct Radio {
    id: ElementId,
    state: ToggleState,
    disabled: bool,
    label: Option<SharedString>,
    on_click: Option<ToggleHandler>,
}

impl Radio {
    pub fn new(id: impl Into<ElementId>, state: impl Into<ToggleState>) -> Self {
        Self {
            id: id.into(),
            state: state.into(),
            disabled: false,
            label: None,
            on_click: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Register a click handler.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ToggleState, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Disableable for Radio {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Toggleable for Radio {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.state = state.into();
        self
    }
}

impl RenderOnce for Radio {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = *cx.theme().colors();
        let selected = self.state.selected();
        let disabled = self.disabled;

        // Ring border unselected and selected.
        let (ring_off, ring_on) = if disabled {
            (colors.border_variant, colors.border_variant)
        } else {
            (colors.border, colors.accent)
        };

        let ring_bg = if self.disabled {
            colors.element_disabled
        } else {
            colors.element_background
        };

        let dot_color = if self.disabled {
            colors.text_disabled
        } else {
            colors.accent
        };

        let label_color = if self.disabled {
            Color::Disabled
        } else {
            Color::Default
        };

        let outer = IconSize::Medium.pixels();
        let dot = dimension(|s| s.dot);

        let radio_circle = div()
            .id(self.id.clone())
            .size(outer)
            .rounded(Radius::Full.pixels())
            .border(border_width())
            .bg(ring_bg)
            .flex()
            .items_center()
            .justify_center()
            .when(!disabled, |this| this.cursor_pointer())
            .when_some(
                (!self.disabled).then_some(self.on_click).flatten(),
                |this, handler| {
                    let next = ToggleState::Selected;
                    this.on_click(move |_event, window, cx| handler(&next, window, cx))
                },
            );
        let radio_circle = motion::hover_toggle(
            radio_circle,
            selected,
            window,
            cx,
            move |this, hovered, t| {
                let ring = motion::mix(ring_off, ring_on, t);
                let hover = if disabled {
                    ring
                } else {
                    colors.border_focused
                };
                this.border_color(motion::mix(ring, hover, hovered))
                    .when(t > 0.01, |this| {
                        this.child(
                            div()
                                .size(dot * t)
                                .rounded(Radius::Full.pixels())
                                .bg(dot_color),
                        )
                    })
            },
        );

        h_flex()
            .gap(Spacing::Medium.pixels())
            .child(radio_circle)
            .when_some(self.label, |this, label| {
                this.child(Label::new(label).size(TextSize::Small).color(label_color))
            })
    }
}
