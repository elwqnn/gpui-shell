//! Banner / Notification - surface alerts inline (`Banner`) or as a
//! short-lived toast card (`Notification`).

use std::rc::Rc;

use crate::theme::{ActiveTheme, Color, Level, Radius, Spacing, TextRole, border_width, dimension};
use gpui::{
    AnyElement, App, ClickEvent, IntoElement, ParentElement, RenderOnce, SharedString, Window, div,
    prelude::*,
};
use smallvec::SmallVec;

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::{h_flex, v_flex};
use crate::theme::TextSize;
use crate::traits::ClickHandler;

fn level_icon(level: Level) -> IconName {
    match level {
        Level::Success => IconName::Check,
        Level::Warning => IconName::Warning,
        Level::Error => IconName::CircleAlert,
        Level::Neutral | Level::Accent | Level::Muted => IconName::Info,
    }
}

/// An inline message strip with an icon, title, optional description, and
/// optional action area on the right (e.g. a Button).
#[derive(IntoElement)]
#[must_use = "Banner does nothing unless rendered"]
pub struct Banner {
    level: Level,
    line: bool,
    title: SharedString,
    description: Option<SharedString>,
    actions: SmallVec<[AnyElement; 2]>,
    on_dismiss: Option<ClickHandler>,
}

impl Banner {
    pub fn new(level: Level, title: impl Into<SharedString>) -> Self {
        Self {
            level,
            line: false,
            title: title.into(),
            description: None,
            actions: SmallVec::new(),
            on_dismiss: None,
        }
    }

    pub fn line(mut self) -> Self {
        self.line = true;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn on_dismiss(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Banner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let level_color = Color::Level(self.level);
        if self.line {
            return h_flex()
                .gap(Spacing::Medium.pixels())
                .child(
                    Icon::new(level_icon(self.level))
                        .size(IconSize::Medium)
                        .color(level_color),
                )
                .child(
                    Label::new(self.title)
                        .role(TextRole::Body)
                        .color(level_color),
                )
                .into_any_element();
        }
        // Indent the description so it lines up under the title text
        // (skipping past where the icon sits in the row above).
        let description_indent = IconSize::Medium.pixels() + Spacing::Medium.pixels();
        div()
            .w_full()
            .px(Spacing::Large.pixels())
            .py(Spacing::Medium.pixels())
            .rounded(Radius::Large.pixels())
            .border(border_width())
            .border_color(level_color.hsla(colors))
            .bg(colors.background)
            .child(
                v_flex()
                    .gap(Spacing::XXSmall.pixels())
                    .child(
                        // Title row: icon, title, spacer, actions, dismiss
                        // all on one line so they stay vertically aligned.
                        h_flex()
                            .items_center()
                            .gap(Spacing::Medium.pixels())
                            .child(
                                Icon::new(level_icon(self.level))
                                    .size(IconSize::Medium)
                                    .color(level_color),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .child(Label::new(self.title).role(TextRole::Body)),
                            )
                            .children(self.actions)
                            .when_some(self.on_dismiss, |this, dismiss| {
                                this.child(
                                    div()
                                        .id("banner-dismiss")
                                        .cursor_pointer()
                                        .ml(Spacing::Medium.pixels())
                                        .child(
                                            Icon::new(IconName::Close)
                                                .size(IconSize::XSmall)
                                                .color(Color::Muted),
                                        )
                                        .on_click(move |event, window, cx| {
                                            dismiss(event, window, cx)
                                        }),
                                )
                            }),
                    )
                    .when_some(self.description, |this, desc| {
                        this.child(
                            div()
                                .pl(description_indent)
                                .child(Label::new(desc).role(TextRole::Tag).color(Color::Muted)),
                        )
                    }),
            )
            .into_any_element()
    }
}

/// A floating, dismissible alert card.
#[derive(IntoElement)]
#[must_use = "Notification does nothing unless rendered"]
pub struct Notification {
    level: Level,
    title: SharedString,
    description: Option<SharedString>,
    on_dismiss: Option<ClickHandler>,
}

impl Notification {
    pub fn new(level: Level, title: impl Into<SharedString>) -> Self {
        Self {
            level,
            title: title.into(),
            description: None,
            on_dismiss: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn on_dismiss(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Notification {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let level_color = Color::Level(self.level);
        let description_indent = IconSize::XSmall.pixels() + Spacing::Medium.pixels();
        let has_description = self.description.is_some();
        h_flex()
            .min_w(dimension(|s| s.toast_min_width))
            .max_w(dimension(|s| s.toast_width))
            .when(has_description, |this| this.items_start())
            .gap(Spacing::Medium.pixels())
            .p(Spacing::Medium.pixels())
            .rounded(Radius::Small.pixels())
            .border(border_width())
            .border_color(colors.border)
            .bg(colors.elevated_surface_background)
            .child(
                v_flex()
                    .flex_grow(1.)
                    .gap(Spacing::XXSmall.pixels())
                    .child(
                        h_flex()
                            .gap(Spacing::Medium.pixels())
                            .child(
                                Icon::new(level_icon(self.level))
                                    .size(IconSize::XSmall)
                                    .color(level_color),
                            )
                            .child(Label::new(self.title)),
                    )
                    .when_some(self.description, |this, desc| {
                        this.child(
                            div()
                                .pl(description_indent)
                                .child(Label::new(desc).size(TextSize::Small).color(Color::Muted)),
                        )
                    }),
            )
            .when_some(self.on_dismiss, |this, dismiss| {
                this.child(
                    div()
                        .id("notification-dismiss")
                        .cursor_pointer()
                        .ml(Spacing::Medium.pixels())
                        .child(
                            Icon::new(IconName::Close)
                                .size(IconSize::XSmall)
                                .color(Color::Muted),
                        )
                        .on_click(move |event, window, cx| dismiss(event, window, cx)),
                )
            })
    }
}
