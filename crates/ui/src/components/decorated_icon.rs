//! DecoratedIcon - an icon with an optional overlay decoration (badge dot).

use crate::theme::{Color, Level, Spacing};
use gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window, div};

use crate::components::icon::{Icon, IconSize};
use crate::components::indicator::Indicator;

/// An [`Indicator::dot`] pinned to the icon's bottom-right corner.
#[derive(IntoElement)]
#[must_use = "IconDecoration does nothing unless rendered"]
pub struct IconDecoration {
    level: Level,
}

impl IconDecoration {
    pub fn dot(level: Level) -> Self {
        Self { level }
    }
}

impl RenderOnce for IconDecoration {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let inset = -Spacing::XXSmall.pixels();
        div()
            .absolute()
            .bottom(inset)
            .right(inset)
            .child(Indicator::dot().color(Color::Level(self.level)))
    }
}

/// An icon with an optional decoration overlay.
#[derive(IntoElement)]
#[must_use = "DecoratedIcon does nothing unless rendered"]
pub struct DecoratedIcon {
    icon: Icon,
    icon_size: IconSize,
    decoration: Option<IconDecoration>,
}

impl DecoratedIcon {
    pub fn new(icon: Icon, icon_size: IconSize, decoration: Option<IconDecoration>) -> Self {
        Self {
            icon,
            icon_size,
            decoration,
        }
    }
}

impl RenderOnce for DecoratedIcon {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .relative()
            .size(self.icon_size.pixels())
            .child(self.icon.size(self.icon_size))
            .children(self.decoration)
    }
}
