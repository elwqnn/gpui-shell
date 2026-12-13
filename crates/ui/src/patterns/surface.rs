//! Chrome for the shell's floating surfaces.

use crate::theme::{border_width, dimension};
use std::time::Instant;

use gpui::{
    AnimationElement, AnyElement, App, Div, ElementId, Global, Hsla, IntoElement, ParentElement,
    Pixels, RenderOnce, ScrollHandle, Styled, Window, div, prelude::*, px,
};
use smallvec::SmallVec;

use super::bar::BarEdge;
use super::launcher::Handler;

use crate::{
    ActiveTheme, Level, Radius, Scrollbar, Spacing, StyledExt, Surface, motion, nested_radius,
    v_flex,
};

/// The bar edge the open panel hangs from; the app sets it as a panel opens.
#[derive(Clone, Copy)]
pub struct PanelEdge(pub BarEdge);

impl Global for PanelEdge {}

/// When this panel first drew, the start of its cascade.
pub(super) fn panel_since(window: &mut Window, cx: &mut App) -> Instant {
    *window
        .use_keyed_state("panel-since", cx, |_, _| Instant::now())
        .read(cx)
}

/// Cascades `part` in from the bar side, `step` places after the panel opened.
pub(super) fn panel_part(
    part: impl IntoElement,
    id: impl Into<ElementId>,
    since: Instant,
    step: usize,
    cx: &App,
) -> AnimationElement<Div> {
    let edge = cx.try_global::<PanelEdge>().map_or(BarEdge::Top, |e| e.0);
    motion::cascade(
        div().child(part),
        id,
        since,
        step,
        edge.toward(dimension(|s| s.panel_enter).as_f32()),
    )
}

/// The two surface levels the shell paints with.
///
/// Neither sets padding.
pub trait PanelSurface: Styled + Sized {
    /// A floating popover, filled at the theme's surface opacity.
    fn panel_surface(self, cx: &App) -> Self {
        panel_chrome(self, cx.theme().surface(None), 1., cx)
    }

    /// [`panel_surface`](Self::panel_surface) filled as the shell fills `surface`.
    fn panel_surface_for(self, surface: Surface, cx: &App) -> Self {
        surface_chrome(self, surface, 1., cx)
    }

    /// A card *inside* a panel - one slider, one expanded section - padded
    /// from the panel's edge by [`surface_padding`].
    fn panel_card(self, cx: &App) -> Self {
        self.bg(cx.theme().colors().background)
            .rounded(card_radius())
    }

    /// A critical notification.
    fn error_tone(self, cx: &App) -> Self {
        self.border(border_width())
            .border_color(cx.theme().colors().level(Level::Error).fg)
    }
}

impl<T: Styled> PanelSurface for T {}

/// `surface`'s chrome with its corner at `scale`, for a miniature of it.
pub fn surface_chrome<S: Styled>(s: S, surface: Surface, scale: f32, cx: &App) -> S {
    panel_chrome(s, cx.theme().surface_for(surface), scale, cx)
}

fn panel_chrome<S: Styled>(surface: S, fill: Hsla, scale: f32, cx: &App) -> S {
    surface
        .bg(fill)
        .border(border_width())
        .border_color(cx.theme().colors().border)
        .rounded(surface_radius() * scale)
        // Set here so a fitted panel measures its text in the same font.
        .ui_font()
}

/// For a `relative()` panel: 2px above its content box, as the design draws it.
pub fn panel_scrollbar(handle: ScrollHandle) -> impl IntoElement {
    div()
        .absolute()
        .top(surface_padding() - Spacing::XXSmall.pixels())
        .bottom(surface_padding() + Spacing::XXSmall.pixels())
        .right(Spacing::XXSmall.pixels())
        .child(Scrollbar::vertical(handle).thickness(dimension(|s| s.track_thickness)))
}

/// Every top-level shell surface - floating bar, panel, launcher, OSD,
/// notification popup, dock - shares this corner.
pub fn surface_radius() -> Pixels {
    Radius::Surface.pixels()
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

/// The panel chrome. Its content scrolls once the window stops growing.
#[derive(IntoElement)]
pub struct PanelFrame {
    scroll: ScrollHandle,
    children: SmallVec<[AnyElement; 4]>,
}

impl PanelFrame {
    pub fn new(scroll: &ScrollHandle) -> Self {
        Self {
            scroll: scroll.clone(),
            children: SmallVec::new(),
        }
    }
}

impl ParentElement for PanelFrame {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for PanelFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let since = panel_since(window, cx);
        let parts: Vec<_> = self
            .children
            .into_iter()
            .enumerate()
            .map(|(ix, part)| panel_part(part, ("panel-part", ix), since, ix, cx))
            .collect();
        v_flex()
            .relative()
            .w_full()
            .max_h_full()
            .p(surface_padding())
            .panel_surface_for(Surface::Panel, cx)
            .text_color(cx.theme().colors().text)
            .child(
                v_flex()
                    .id("panel-scroll")
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .gap(surface_gap())
                    .children(parts),
            )
            .child(panel_scrollbar(self.scroll))
    }
}

pub(super) fn card(cx: &App) -> Div {
    v_flex()
        .w_full()
        .p(surface_padding())
        .gap(surface_gap())
        .panel_card(cx)
}

pub(super) fn on_click(
    handler: Option<Handler>,
) -> Option<impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static> {
    handler.map(|handler| {
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            // A button in a row must not also click the row.
            cx.stop_propagation();
            handler(window, cx)
        }
    })
}
