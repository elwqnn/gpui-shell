//! Chrome for the shell's floating surfaces.

use gpui::{App, Hsla, Pixels, Styled};

use crate::{ActiveTheme, Spacing, StyledExt, nested_radius, radius_px};

/// The two surface levels the shell paints with. Neither sets padding or
/// gap: a surface lays out its own content with [`surface_padding`] and
/// [`surface_gap`].
pub trait PanelSurface: Styled + Sized {
    /// A floating panel: the control center, a bar popup, a notification.
    /// Filled at the theme's surface opacity, and sets the UI font of its
    /// content.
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
            .ui_font()
    }

    /// A card *inside* a panel - one slider, one expanded section - padded
    /// from the panel's edge by [`surface_padding`]: a well with no border.
    fn panel_card(self, cx: &App) -> Self {
        self.bg(cx.theme().colors().background)
            .rounded(card_radius())
    }
}

impl<T: Styled> PanelSurface for T {}

/// The fill of [`PanelSurface::panel_surface_with`].
pub fn panel_fill(opacity: Option<f32>, cx: &App) -> Hsla {
    let theme = cx.theme();
    theme
        .colors()
        .surface_background
        .opacity(theme.surface_opacity(opacity))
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

/// The space between the groups of a surface, and inside a card.
pub fn surface_gap() -> Pixels {
    Spacing::Medium.pixels()
}

/// The corner of a card or row sitting [`surface_padding`] inside a surface:
/// concentric with it, never sharper than the large token.
pub fn card_radius() -> Pixels {
    nested_radius(surface_radius(), surface_padding())
}
