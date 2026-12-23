//! [`ToggleTile`] - a quick toggle with an optional zone that expands a section.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, IntoElement, RenderOnce, Role, SharedString, Window, prelude::*,
};

use crate::components::disclosure::Expands;
use crate::components::focus;
use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::{h_flex, v_flex};
use crate::theme::{
    ActiveTheme, Color, Fade, Opacity, Radius, Spacing, TextRole, border_width, dimension, motion,
};
use crate::traits::{ClickHandler, ToggleState, Toggleable};

#[derive(IntoElement)]
#[must_use = "ToggleTile does nothing unless rendered"]
pub struct ToggleTile {
    id: ElementId,
    icon: IconName,
    label: SharedString,
    status: Option<SharedString>,
    on: bool,
    pressed: bool,
    expanded: Option<bool>,
    on_click: Option<ClickHandler>,
    on_expand: Option<ClickHandler>,
}

impl ToggleTile {
    pub fn new(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            status: None,
            on: false,
            pressed: false,
            expanded: None,
            on_click: None,
            on_expand: None,
        }
    }

    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// Draw the hover and the press of the toggle without a pointer.
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    /// Shows the chevron zone; `true` points it up.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_expand(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_expand = Some(Rc::new(handler));
        self
    }
}

impl Toggleable for ToggleTile {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.on = state.into().selected();
        self
    }
}

impl RenderOnce for ToggleTile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = *cx.theme().colors();
        let open = self.expanded == Some(true);
        let radius = Radius::Large.pixels();
        // The zones have no fill, so the tint lies over the tile's.
        let tint = colors.ghost_element_active;
        let fill = if self.on {
            colors.accent
        } else {
            colors.background
        };
        let toggle = h_flex()
            .id((self.id.clone(), "toggle"))
            .flex_1()
            .min_w_0()
            .rounded_l(radius)
            .when(self.expanded.is_none(), |this| this.rounded_r(radius));
        let toggle = match self.on_click {
            Some(handler) => {
                let name = Some(self.label.clone());
                focus::control_on(fill, toggle, Role::Switch, name, window, cx)
                    .aria_toggled(self.on.into())
                    .when_some(self.status.clone(), |this, status| {
                        this.aria_description(status)
                    })
                    .active(move |s| s.bg(tint))
                    .on_click(move |event, window, cx| handler(event, window, cx))
            }
            None => toggle,
        };
        let expand = self.expanded.map(|open| {
            let zone = h_flex()
                .id((self.id.clone(), "expand"))
                .w(dimension(|s| s.control_medium))
                .flex_none()
                .justify_center()
                .rounded_r(radius);
            let zone = match self.on_expand {
                Some(handler) => {
                    let name = Some(format!("{} options", self.label).into());
                    focus::control_on(fill, zone, Role::Button, name, window, cx)
                        .aria_expanded(open)
                        .active(move |s| s.bg(tint))
                        .on_click(move |event, window, cx| handler(event, window, cx))
                }
                None => zone,
            };
            (zone, Expands::Below.chevron(open))
        });
        let tile = h_flex()
            .id(self.id)
            .flex_1()
            .min_w_0()
            .items_stretch()
            .overflow_hidden()
            .rounded(radius)
            .when(open && !self.on, |this| {
                this.border(border_width()).border_color(colors.accent)
            });

        motion::hover_toggle(tile, self.on, window, cx, move |this, hovered, on| {
            let hovered = if self.pressed { 1. } else { hovered };
            let rest = motion::mix(colors.background, colors.accent, on);
            let hover = motion::mix(colors.element_hover, colors.accent.fade(Opacity::Hover), on);
            let ink = |color| Color::Custom(motion::mix(color, colors.background, on));
            this.bg(motion::mix(rest, hover, hovered))
                .child(
                    toggle
                        .gap(Spacing::Medium.pixels())
                        .pl(Spacing::Large.pixels())
                        .pr(Spacing::XSmall.pixels())
                        .py(Spacing::Medium.pixels())
                        .when(self.pressed, |this| this.bg(tint))
                        .cursor_pointer()
                        .child(
                            Icon::new(self.icon)
                                .size(IconSize::Medium)
                                .color(ink(colors.text)),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    Label::new(self.label)
                                        .size(TextRole::Action)
                                        .color(ink(colors.text))
                                        .truncate(),
                                )
                                .when_some(self.status, |this, status| {
                                    this.child(
                                        Label::new(status)
                                            .size(TextRole::Tag)
                                            .color(ink(colors.text_muted))
                                            .truncate(),
                                    )
                                }),
                        ),
                )
                .children(expand.map(|(zone, chevron)| {
                    zone.cursor_pointer().child(
                        Icon::new(chevron)
                            .size(IconSize::Medium)
                            .color(ink(colors.text)),
                    )
                }))
        })
    }
}
