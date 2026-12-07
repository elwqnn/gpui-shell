//! Checkbox - tri-state (unchecked / checked / indeterminate) interactive box
//! with optional inline label.

use std::rc::Rc;

use crate::theme::{ActiveTheme, Color, Radius, Spacing, border_width, motion};
use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*};

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;
use crate::theme::TextSize;
use crate::traits::{Disableable, ToggleHandler, ToggleState, Toggleable};

/// Size of a [`Checkbox`]. Affects the box side length and label text size.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CheckboxSize {
    Small,
    #[default]
    Default,
    Large,
}

impl CheckboxSize {
    fn box_size(self) -> gpui::Pixels {
        match self {
            Self::Small => IconSize::XSmall.pixels(),
            Self::Default => IconSize::Medium.pixels(),
            Self::Large => IconSize::Large.pixels(),
        }
    }

    const fn icon_size(self) -> IconSize {
        match self {
            // The 12 px box has no room for a 12 px glyph inside its border.
            Self::Small => IconSize::Fill,
            Self::Default => IconSize::XSmall,
            Self::Large => IconSize::Medium,
        }
    }

    const fn label_size(self) -> TextSize {
        match self {
            Self::Small | Self::Default => TextSize::XSmall,
            Self::Large => TextSize::Small,
        }
    }
}

/// A checkbox with optional inline label.
#[derive(IntoElement)]
#[must_use = "Checkbox does nothing unless rendered"]
pub struct Checkbox {
    id: ElementId,
    state: ToggleState,
    size: CheckboxSize,
    disabled: bool,
    label: Option<SharedString>,
    on_click: Option<ToggleHandler>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>, state: impl Into<ToggleState>) -> Self {
        Self {
            id: id.into(),
            state: state.into(),
            size: CheckboxSize::default(),
            disabled: false,
            label: None,
            on_click: None,
        }
    }

    pub fn size(mut self, size: CheckboxSize) -> Self {
        self.size = size;
        self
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

impl Disableable for Checkbox {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Toggleable for Checkbox {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.state = state.into();
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = *cx.theme().colors();
        let indeterminate = matches!(self.state, ToggleState::Indeterminate);
        let active = self.state.selected() || indeterminate;
        let disabled = self.disabled;

        // (background, border) unchecked and checked.
        let (off, on) = if disabled {
            let tone = (colors.element_disabled, colors.border_variant);
            (tone, tone)
        } else {
            (
                (colors.element_background, colors.border),
                (colors.accent, colors.accent),
            )
        };
        let glyph = if indeterminate {
            IconName::Dash
        } else {
            IconName::Check
        };
        // On the filled accent background we need a contrasting glyph.
        let glyph_color = if disabled {
            colors.text_disabled
        } else {
            colors.background
        };

        let box_size = self.size.box_size();
        let icon_size = self.size.icon_size();
        let label_size = self.size.label_size();
        let label_color = if disabled {
            Color::Disabled
        } else {
            Color::Default
        };

        let checkbox_box = div()
            .id(self.id)
            .size(box_size)
            .flex()
            .items_center()
            .justify_center()
            .rounded(Radius::XSmall.pixels())
            .border(border_width())
            .when(!disabled, |this| this.cursor_pointer())
            .when_some(
                (!disabled).then_some(self.on_click).flatten(),
                |this, handler| {
                    let next_state = self.state.inverse();
                    this.on_click(move |_event, window, cx| handler(&next_state, window, cx))
                },
            );
        let checkbox_box =
            motion::hover_toggle(checkbox_box, active, window, cx, move |this, hovered, t| {
                let border = motion::mix(off.1, on.1, t);
                let hover = if disabled {
                    border
                } else {
                    colors.border_focused
                };
                this.bg(motion::mix(off.0, on.0, t))
                    .border_color(motion::mix(border, hover, hovered))
                    .child(
                        Icon::new(glyph)
                            .size(icon_size)
                            .color(Color::Custom(motion::mix(
                                gpui::transparent_black(),
                                glyph_color,
                                t,
                            ))),
                    )
            });

        h_flex()
            .gap(Spacing::Medium.pixels())
            .child(checkbox_box)
            .when_some(self.label, |this, label| {
                this.child(Label::new(label).size(label_size).color(label_color))
            })
    }
}
