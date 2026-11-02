//! [`ToggleTile`] - a quick toggle with an optional zone that expands a section.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Window, prelude::*, px,
};

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::{h_flex, v_flex};
use crate::theme::{ActiveTheme, Color, Radius, Spacing, TextRole};
use crate::traits::{ClickHandler, ToggleState, Toggleable};

/// A quick toggle (WiFi, Bluetooth, VPN, Mic): an icon, a label and a
/// status line. Off, a base00 well; on, the accent fill. With
/// [`expanded`](Self::expanded), a 28px chevron zone on the right opens a
/// section, and an expanded tile that is off gets an accent border.
#[derive(IntoElement)]
#[must_use = "ToggleTile does nothing unless rendered"]
pub struct ToggleTile {
    id: ElementId,
    icon: IconName,
    label: SharedString,
    status: Option<SharedString>,
    on: bool,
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
            expanded: None,
            on_click: None,
            on_expand: None,
        }
    }

    pub fn status(mut self, status: impl Into<SharedString>) -> Self {
        self.status = Some(status.into());
        self
    }

    /// Show the chevron zone, up when the section is open.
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
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let ink = |color: Color| {
            if self.on {
                Color::Custom(colors.background)
            } else {
                color
            }
        };
        let open = self.expanded == Some(true);

        h_flex()
            .id(self.id.clone())
            .flex_1()
            .min_w_0()
            .items_stretch()
            .overflow_hidden()
            .rounded(Radius::Large.pixels())
            .bg(if self.on {
                colors.accent
            } else {
                colors.background
            })
            .when(open && !self.on, |this| {
                this.border_1().border_color(colors.accent)
            })
            .child(
                h_flex()
                    .id("toggle")
                    .flex_1()
                    .min_w_0()
                    .gap(px(10.))
                    .pl(px(10.))
                    .pr(Spacing::XSmall.pixels())
                    .py(Spacing::Small.pixels())
                    .cursor_pointer()
                    .child(
                        Icon::new(self.icon)
                            .size(IconSize::design(16.))
                            .color(ink(Color::Default)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Label::new(self.label)
                                    .role(TextRole::Action)
                                    .color(ink(Color::Default))
                                    .truncate(),
                            )
                            .when_some(self.status, |this, status| {
                                this.child(
                                    Label::new(status)
                                        .role(TextRole::Tag)
                                        .color(ink(Color::Muted))
                                        .truncate(),
                                )
                            }),
                    )
                    .when_some(self.on_click, |this, handler| {
                        this.on_click(move |event, window, cx| handler(event, window, cx))
                    }),
            )
            .when_some(self.expanded, |this, open| {
                let icon = if open {
                    IconName::ChevronUp
                } else {
                    IconName::ChevronDown
                };
                this.child(
                    h_flex()
                        .id("expand")
                        .w(px(28.))
                        .flex_none()
                        .justify_center()
                        .cursor_pointer()
                        .child(
                            Icon::new(icon)
                                .size(IconSize::design(14.))
                                .color(ink(Color::Default)),
                        )
                        .when_some(self.on_expand, |this, handler| {
                            this.on_click(move |event, window, cx| handler(event, window, cx))
                        }),
                )
            })
    }
}
