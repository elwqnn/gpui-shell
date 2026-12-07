//! Sheet - a panel overlay that slides in from a window edge.

use crate::theme::{ActiveTheme, Fade, Opacity, Spacing, border_width, dimension};
use gpui::{
    AnyElement, App, FocusHandle, IntoElement, ParentElement, Pixels, RenderOnce, SharedString,
    Window, prelude::*,
};
use smallvec::SmallVec;

use crate::components::label::{Label, LabelCommon};
use crate::components::overlay::{
    OVERLAY_PRIORITY_MODAL, OverlayConfig, OverlayPlacement, overlay_shell,
};
use crate::components::stack::v_flex;
use crate::theme::TextSize;

/// Which window edge the sheet attaches to.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SheetSide {
    #[default]
    Right,
    Left,
    Bottom,
}

/// A panel overlay surface.
#[derive(IntoElement)]
#[must_use = "Sheet does nothing unless rendered"]
pub struct Sheet {
    side: SheetSide,
    title: Option<SharedString>,
    children: SmallVec<[AnyElement; 4]>,
    width: Pixels,
    /// Only used for `SheetSide::Bottom`.
    height: Pixels,
}

impl Sheet {
    pub fn new() -> Self {
        Self {
            side: SheetSide::default(),
            title: None,
            children: SmallVec::new(),
            width: dimension(|s| s.sheet_width),
            height: dimension(|s| s.sheet_height),
        }
    }

    pub fn side(mut self, side: SheetSide) -> Self {
        self.side = side;
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Set the panel width (used for Left/Right sides).
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    /// Set the panel height (used for Bottom side).
    pub fn height(mut self, height: Pixels) -> Self {
        self.height = height;
        self
    }
}

impl Default for Sheet {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Sheet {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for Sheet {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();

        let panel = v_flex()
            .gap(Spacing::Medium.pixels())
            .p(Spacing::Large.pixels())
            .bg(colors.elevated_surface_background)
            .border(border_width())
            .border_color(colors.border)
            .when_some(self.title, |this, title| {
                this.child(Label::new(title).size(TextSize::Large))
            })
            .child(
                v_flex()
                    .gap(Spacing::Medium.pixels())
                    .children(self.children),
            );

        // Size the panel based on the side it attaches to.
        match self.side {
            SheetSide::Right | SheetSide::Left => panel.w(self.width).h_full(),
            SheetSide::Bottom => panel.w_full().h(self.height),
        }
    }
}

/// Wrap a [`Sheet`] in a full-window backdrop layer, similar to
/// [`modal_overlay`](super::modal::modal_overlay).
pub fn sheet_overlay(
    focus_handle: FocusHandle,
    sheet: Sheet,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let side = sheet.side;
    overlay_shell(
        OverlayConfig {
            id: "sheet-backdrop",
            focus_handle,
            priority: OVERLAY_PRIORITY_MODAL,
            backdrop: Some(cx.theme().ink().fade(Opacity::Scrim)),
            placement: OverlayPlacement::Edge(side),
        },
        on_dismiss,
        sheet,
    )
}
