//! Thin separator line used to delineate regions.

use crate::theme::{ActiveTheme, border_width};
use gpui::{App, Hsla, IntoElement, Pixels, RenderOnce, Window, div, prelude::*};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividerOrientation {
    Horizontal,
    Vertical,
}

/// A 1px hairline in the theme's `border` color (base02).
#[derive(IntoElement)]
#[must_use = "Divider does nothing unless rendered"]
pub struct Divider {
    orientation: DividerOrientation,
    color: Option<Hsla>,
    length: Option<Pixels>,
}

impl Divider {
    pub fn horizontal() -> Self {
        Self {
            orientation: DividerOrientation::Horizontal,
            color: None,
            length: None,
        }
    }

    pub fn vertical() -> Self {
        Self {
            orientation: DividerOrientation::Vertical,
            color: None,
            length: None,
        }
    }

    /// Override the line color.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Give the line a fixed extent instead of spanning its parent.
    pub fn length(mut self, length: Pixels) -> Self {
        self.length = Some(length);
        self
    }
}

impl RenderOnce for Divider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or_else(|| cx.theme().colors().border);
        match self.orientation {
            DividerOrientation::Horizontal => div()
                .h(border_width())
                .map(|el| match self.length {
                    Some(length) => el.w(length),
                    None => el.w_full(),
                })
                .bg(color),
            DividerOrientation::Vertical => div()
                .w(border_width())
                .map(|el| match self.length {
                    Some(length) => el.h(length),
                    None => el.h_full(),
                })
                .bg(color),
        }
    }
}
