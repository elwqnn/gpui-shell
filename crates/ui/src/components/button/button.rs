//! [`Button`] - text button with an optional leading icon and trailing mark.

use crate::theme::{Color, Radius, Spacing, TextRole, dimension};
use gpui::{
    AnyView, App, ClickEvent, CursorStyle, ElementId, FocusHandle, IntoElement, ParentElement,
    Pixels, RenderOnce, SharedString, Styled, Window, prelude::FluentBuilder, px,
};

use crate::components::button::button_like::{
    ButtonCommon, ButtonLike, ButtonSize, ButtonStyle, SelectableButton,
};
use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;
use crate::traits::{Clickable, Disableable, ToggleState, Toggleable};

#[derive(IntoElement)]
#[must_use = "Button does nothing unless rendered"]
pub struct Button {
    base: ButtonLike,
    label: SharedString,
    icon: Option<IconName>,
    end_icon: Option<IconName>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            base: ButtonLike::new(id),
            label: label.into(),
            icon: None,
            end_icon: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn end_icon(mut self, icon: IconName) -> Self {
        self.end_icon = Some(icon);
        self
    }
}

impl Disableable for Button {
    fn disabled(mut self, disabled: bool) -> Self {
        self.base = self.base.disabled(disabled);
        self
    }
}

impl Toggleable for Button {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.base = self.base.toggle_state(state);
        self
    }
}

impl SelectableButton for Button {
    fn selected_style(mut self, style: ButtonStyle) -> Self {
        self.base = self.base.selected_style(style);
        self
    }
}

impl Clickable for Button {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.base = self.base.on_click(handler);
        self
    }

    fn cursor_style(mut self, cursor_style: CursorStyle) -> Self {
        self.base = self.base.cursor_style(cursor_style);
        self
    }
}

impl ButtonCommon for Button {
    fn id(&self) -> &ElementId {
        self.base.id()
    }

    fn style(mut self, style: ButtonStyle) -> Self {
        self.base = self.base.style(style);
        self
    }

    fn size(mut self, size: ButtonSize) -> Self {
        self.base = self.base.size(size);
        self
    }

    fn tooltip(mut self, tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.base = self.base.tooltip(tooltip);
        self
    }

    fn tab_index(mut self, tab_index: isize) -> Self {
        self.base = self.base.tab_index(tab_index);
        self
    }

    fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
        self.base = self.base.track_focus(focus_handle);
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_disabled = self.base.disabled;
        let is_selected = self.base.selected;
        let size = self.base.size;
        let style = self.base.style;
        let metrics = metrics_for(size);

        let label_color = if is_disabled {
            Color::Disabled
        } else if is_selected {
            Color::Selected
        } else {
            style.label_color_override(cx).unwrap_or(Color::Default)
        };

        let has_end_icon = self.end_icon.is_some();
        let icon = |name| Icon::new(name).size(metrics.icon).color(label_color);

        self.base
            .height(metrics.height)
            .radius(metrics.radius)
            .padding(metrics.padding_x, px(0.))
            .child(
                h_flex()
                    .when(has_end_icon, |this| this.mr(-Spacing::XXSmall.pixels()))
                    .gap(if has_end_icon {
                        Spacing::Medium.pixels()
                    } else {
                        Spacing::XSmall.pixels()
                    })
                    .when_some(self.icon, |this, name| this.child(icon(name)))
                    .child(
                        Label::new(self.label)
                            .size(metrics.role)
                            .color(label_color)
                            .single_line(),
                    )
                    .when_some(self.end_icon, |this, name| this.child(icon(name))),
            )
    }
}

struct Metrics {
    height: Pixels,
    padding_x: Pixels,
    radius: Pixels,
    role: TextRole,
    icon: IconSize,
}

fn metrics_for(size: ButtonSize) -> Metrics {
    match size {
        ButtonSize::Compact => Metrics {
            height: dimension(|s| s.control_small),
            padding_x: Spacing::Medium.pixels(),
            radius: Radius::Small.pixels(),
            role: TextRole::Tag,
            icon: IconSize::XSmall,
        },
        ButtonSize::Default => Metrics {
            height: dimension(|s| s.control_medium),
            padding_x: Spacing::Large.pixels(),
            radius: Radius::Large.pixels(),
            role: TextRole::Action,
            icon: IconSize::Medium,
        },
        ButtonSize::Large => Metrics {
            height: dimension(|s| s.control_xlarge),
            padding_x: Spacing::XLarge.pixels(),
            radius: Radius::XLarge.pixels(),
            role: TextRole::Action,
            icon: IconSize::Medium,
        },
    }
}
