//! Switch - a two-state toggle (on / off) with optional inline label.

use std::rc::Rc;

use crate::theme::{
    ActiveTheme, Color, Fade, Opacity, Radius, Spacing, dimension, motion, popover_shadow,
};
use gpui::{
    AnimationExt as _, App, ElementId, IntoElement, Pixels, RenderOnce, SharedString, Window, div,
    prelude::*,
};

use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;
use crate::theme::TextSize;
use crate::traits::{Disableable, ToggleHandler, ToggleState, Toggleable};

/// Size variants for the switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SwitchSize {
    /// `size.switch_small_*` track.
    Small,
    /// `size.switch_*` track.
    #[default]
    Medium,
}

impl SwitchSize {
    /// `(track width, track height)`.
    fn dimensions(self) -> (Pixels, Pixels) {
        match self {
            Self::Small => (
                dimension(|s| s.switch_small_width),
                dimension(|s| s.switch_small_height),
            ),
            Self::Medium => (
                dimension(|s| s.switch_width),
                dimension(|s| s.switch_height),
            ),
        }
    }
}

#[derive(IntoElement)]
#[must_use = "Switch does nothing unless rendered"]
pub struct Switch {
    id: ElementId,
    state: ToggleState,
    size: SwitchSize,
    disabled: bool,
    label: Option<SharedString>,
    on_click: Option<ToggleHandler>,
}

impl Switch {
    pub fn new(id: impl Into<ElementId>, state: impl Into<ToggleState>) -> Self {
        Self {
            id: id.into(),
            state: state.into(),
            size: SwitchSize::default(),
            disabled: false,
            label: None,
            on_click: None,
        }
    }

    pub fn size(mut self, size: SwitchSize) -> Self {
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

impl Disableable for Switch {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Toggleable for Switch {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.state = state.into();
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_on = self.state.selected();
        let disabled = self.disabled;
        let colors = *cx.theme().colors();

        let label_color = if disabled {
            Color::Disabled
        } else {
            Color::Default
        };

        let (track_width, track_height) = self.size.dimensions();
        let inset = Spacing::XXSmall.pixels();
        let thumb_size = track_height - inset * 2.0;
        let shadow = popover_shadow(cx.theme().ink().fade(Opacity::Shadow));
        let travel = track_width - thumb_size - inset * 2.0;

        let switch = div()
            .id((self.id.clone(), "switch-track"))
            .w(track_width)
            .h(track_height)
            .rounded(Radius::Full.pixels())
            .border(inset)
            .relative()
            .flex()
            .items_center()
            .with_spring(
                (self.id.clone(), "switch-slide"),
                motion::spring_to(motion::Transition::Toggle, motion::smooth(), is_on),
                move |this, t| {
                    let t = t.0;
                    let (track, thumb) = if disabled {
                        (colors.element_disabled, colors.text_disabled)
                    } else {
                        (
                            motion::mix(colors.element_background, colors.accent, t),
                            motion::mix(colors.text_muted, colors.background, t),
                        )
                    };
                    this.bg(track)
                        .border_color(motion::mix(colors.border, colors.accent, t))
                        .child(
                            div()
                                .absolute()
                                .left(travel * t)
                                .size(thumb_size)
                                .rounded(Radius::Full.pixels())
                                .bg(thumb)
                                .shadow(shadow.clone()),
                        )
                },
            );

        h_flex()
            .id(self.id)
            .gap(Spacing::Medium.pixels())
            .when(!disabled, |this| this.cursor_pointer())
            .child(switch)
            .when_some(self.label, |this, label| {
                this.child(Label::new(label).size(TextSize::Small).color(label_color))
            })
            .when_some(
                (!disabled).then_some(self.on_click).flatten(),
                |this, handler| {
                    let next = self.state.inverse();
                    this.on_click(move |_event, window, cx| handler(&next, window, cx))
                },
            )
    }
}
