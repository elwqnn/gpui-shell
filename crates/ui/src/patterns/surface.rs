//! Chrome for the shell's floating surfaces.

use gpui::{App, Hsla, IntoElement, Pixels, ScrollHandle, Styled, div, prelude::*, px};

use crate::{ActiveTheme, Scrollbar, Spacing, StyledExt, nested_radius, radius_px};

/// The two surface levels the shell paints with.
///
/// Neither sets padding: callers set theirs first, and this would override it.
pub trait PanelSurface: Styled + Sized {
    /// A floating panel: the control center, a bar popup, a notification.
    /// Filled at the theme's surface opacity.
    fn panel_surface(self, cx: &App) -> Self {
        self.panel_surface_with(None, cx)
    }

    /// [`panel_surface`](Self::panel_surface) at `opacity`, when a surface
    /// has its own setting (`[panels] opacity`, `[notification] opacity`).
    fn panel_surface_with(self, opacity: Option<f32>, cx: &App) -> Self {
        self.bg(panel_fill(opacity, cx))
            .border_1()
            .border_color(cx.theme().colors().border)
            .rounded(surface_radius())
            // Set here so a fitted panel measures its text in the same font.
            .ui_font()
    }

    /// A card *inside* a panel - one slider, one expanded section - padded
    /// from the panel's edge by [`surface_padding`].
    fn panel_card(self, cx: &App) -> Self {
        self.bg(cx.theme().colors().background)
            .rounded(card_radius())
    }

    /// A critical notification.
    fn error_tone(self, cx: &App) -> Self {
        self.border_1()
            .border_color(cx.theme().colors().status.error)
    }
}

impl<T: Styled> PanelSurface for T {}

pub fn panel_fill(opacity: Option<f32>, cx: &App) -> Hsla {
    let theme = cx.theme();
    theme
        .colors()
        .surface_background
        .opacity(theme.surface_opacity(opacity))
}

/// For a `relative()` panel: 2px above its content box, as the design draws it.
pub fn panel_scrollbar(handle: ScrollHandle) -> impl IntoElement {
    div()
        .absolute()
        .top(surface_padding() - px(2.))
        .bottom(surface_padding() + px(2.))
        .right(px(2.))
        .child(Scrollbar::vertical(handle).thickness(px(4.)))
}

/// Every top-level shell surface - floating bar, panel, launcher, OSD,
/// notification popup, dock - shares this corner.
pub fn surface_radius() -> Pixels {
    radius_px(20.)
}

/// The inset a surface keeps between its edge and its content.
pub fn surface_padding() -> Pixels {
    Spacing::Large.pixels()
}

pub fn surface_gap() -> Pixels {
    Spacing::Medium.pixels()
}

/// The corner of a card or row sitting [`surface_padding`] inside a surface:
/// concentric with it, never sharper than the large token.
pub fn card_radius() -> Pixels {
    nested_radius(surface_radius(), surface_padding())
}
