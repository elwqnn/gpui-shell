//! Banner - an inline alert strip. The toast is the shell's notification popup.

use std::rc::Rc;

use crate::theme::{ActiveTheme, Color, Level, Radius, Spacing, TextRole, border_width};
use gpui::{
    AnyElement, App, ClickEvent, IntoElement, ParentElement, RenderOnce, SharedString, Window, div,
    prelude::*,
};
use smallvec::SmallVec;

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::{h_flex, v_flex};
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
                        .size(TextRole::Body)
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
                                    .child(Label::new(self.title).size(TextRole::Body)),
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
                                .child(Label::new(desc).size(TextRole::Tag).color(Color::Muted)),
                        )
                    }),
            )
            .into_any_element()
    }
}
