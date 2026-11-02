//! Tooltip - a small chip shown when hovering an interactive element.

use crate::theme::{ActiveTheme, Color, Radius, Spacing, TextRole};
use gpui::{
    AnyView, App, BoxShadow, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, point, prelude::*, px,
};

use crate::components::label::{Label, LabelCommon};
use crate::components::stack::v_flex;
use crate::traits::StyledExt;

/// A base02 chip with a title and optional metadata line. The only part of
/// the shell with a shadow.
pub struct Tooltip {
    title: SharedString,
    meta: Option<SharedString>,
}

impl Tooltip {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            meta: None,
        }
    }

    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    /// Build a tooltip-builder closure for a plain text title.
    pub fn text(
        title: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let title = title.into();
        move |_window, cx| cx.new(|_| Self::new(title.clone())).into()
    }

    /// Build a tooltip-builder closure for a title plus a secondary metadata
    /// line (useful for shortcut hints, descriptions, etc.).
    pub fn with_meta(
        title: impl Into<SharedString>,
        meta: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let title = title.into();
        let meta = meta.into();
        move |_window, cx| {
            cx.new(|_| Self::new(title.clone()).meta(meta.clone()))
                .into()
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();

        // Outer offset keeps the card from appearing directly under the cursor.
        div()
            .pl(Spacing::XSmall.pixels())
            .pt(Spacing::Small.pixels())
            .child(
                v_flex()
                    .ui_font()
                    .px(Spacing::Medium.pixels())
                    .py(Spacing::XSmall.pixels())
                    .rounded(Radius::Medium.pixels())
                    .bg(colors.elevated_surface_background)
                    .shadow(vec![BoxShadow {
                        color: colors.background,
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(8.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .child(Label::new(self.title.clone()).role(TextRole::Tag))
                    .when_some(self.meta.clone(), |this, meta| {
                        this.child(Label::new(meta).role(TextRole::Tag).color(Color::Muted))
                    }),
            )
    }
}
