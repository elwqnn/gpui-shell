//! [`IconButton`] - icon-only button, square or round.

use crate::theme::{Color, Radius};
use gpui::{
    AnyView, App, ClickEvent, CursorStyle, ElementId, IntoElement, ParentElement, RenderOnce,
    SharedString, Window,
};

use crate::components::button::button_like::{
    BUTTON_GROUP, ButtonCommon, ButtonLike, ButtonSize, ButtonStyle, SelectableButton,
};
use crate::components::icon::{Icon, IconSize, IconSource};
use crate::components::spinner::Spinner;
use crate::traits::{Clickable, Disableable, ToggleState, Toggleable};

#[derive(IntoElement)]
#[must_use = "IconButton does nothing unless rendered"]
pub struct IconButton {
    base: ButtonLike,
    icon: IconSource,
    icon_color: Option<Color>,
    icon_size: Option<IconSize>,
    spinner: Option<Spinner>,
    round: bool,
}

impl IconButton {
    /// Takes an [`IconSource`] rather than only an [`IconName`] so a
    /// user-configured icon (a path from `config.toml`) is still a button
    /// rather than a hand-rolled clickable div.
    pub fn new(id: impl Into<ElementId>, icon: impl Into<IconSource>) -> Self {
        Self {
            base: ButtonLike::new(id)
                .style(ButtonStyle::Ghost)
                .selected_style(ButtonStyle::Filled),
            icon: icon.into(),
            icon_color: None,
            icon_size: None,
            spinner: None,
            round: false,
        }
    }

    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    /// Busy: a spinner takes the place of the icon, and the button takes no click.
    pub fn busy(mut self, spinner: Spinner) -> Self {
        self.spinner = Some(spinner);
        self.disabled(true)
    }

    /// See [`ButtonLike::on_aux_click`].
    pub fn on_aux_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.base = self.base.on_aux_click(handler);
        self
    }

    /// Override the icon color. When unset, the color is derived from the
    /// button's disabled/selected state (mirrors zed's
    /// `IconButton::icon_color`).
    pub fn icon_color(mut self, color: Color) -> Self {
        self.icon_color = Some(color);
        self
    }

    /// Override the icon size. When unset, the size is derived from the
    /// button's [`ButtonSize`] (mirrors zed's `IconButton::icon_size`).
    pub fn icon_size(mut self, size: IconSize) -> Self {
        self.icon_size = Some(size);
        self
    }
}

impl Disableable for IconButton {
    fn disabled(mut self, disabled: bool) -> Self {
        self.base = self.base.disabled(disabled);
        self
    }
}

impl Toggleable for IconButton {
    fn toggle_state(mut self, state: impl Into<ToggleState>) -> Self {
        self.base = self.base.toggle_state(state);
        self
    }
}

impl SelectableButton for IconButton {
    fn selected_style(mut self, style: ButtonStyle) -> Self {
        self.base = self.base.selected_style(style);
        self
    }
}

impl Clickable for IconButton {
    fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.base = self.base.on_click(handler);
        self
    }

    fn cursor_style(mut self, cursor_style: CursorStyle) -> Self {
        self.base = self.base.cursor_style(cursor_style);
        self
    }
}

impl ButtonCommon for IconButton {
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

    fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.base = self.base.aria_label(label);
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_disabled = self.base.disabled;
        let is_selected = self.base.selected;
        let size = self.base.size;
        let style = self
            .base
            .selected_style
            .filter(|_| is_selected)
            .unwrap_or(self.base.style);
        let side = size.height();
        let icon_size = self.icon_size.unwrap_or(size.icon_size(true));

        // Disabled always wins; otherwise a caller-supplied `icon_color`
        // overrides the state-derived default.
        let ghost = matches!(style, ButtonStyle::Ghost | ButtonStyle::Transparent);
        let icon_color = if is_disabled {
            Color::Disabled
        } else if let Some(color) = self.icon_color {
            color
        } else if let Some(color) = style.label_color_override(cx) {
            color
        } else if is_selected {
            Color::Selected
        } else if ghost {
            Color::Muted
        } else {
            Color::Default
        };
        let icon = Icon::new(self.icon).size(icon_size).color(icon_color);
        let icon = match self.spinner {
            Some(spinner) => spinner.into_any_element(),
            None if ghost && !is_disabled && self.icon_color.is_none() => icon
                .group_hover_color(BUTTON_GROUP, Color::Default)
                .into_any_element(),
            None => icon.into_any_element(),
        };

        self.base
            .width(side)
            .height(side)
            .radius(if self.round {
                Radius::Full.pixels()
            } else {
                size.radius()
            })
            .child(icon)
    }
}
