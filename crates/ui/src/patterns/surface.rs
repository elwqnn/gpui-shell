//! Chrome for the shell's floating surfaces.

use crate::theme::{border_width, dimension, popover_shadow};
use std::time::Instant;

use gpui::{
    AnimationElement, AnyElement, App, Corners, Div, Edges, ElementId, Global, Hsla, IntoElement,
    ParentElement, Pixels, RenderOnce, ScrollHandle, Styled, Window, div, prelude::*, px,
};
use smallvec::SmallVec;

use super::bar::BarEdge;
use crate::components::focus::FocusScroll;
use crate::traits::Handler;

use crate::{
    ActiveTheme, Level, Radius, Scrollbar, Spacing, StyledExt, Surface, Theme, motion,
    nested_radius, v_flex,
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
    motion::enter(
        div().child(part),
        id,
        motion::Enter::Cascade {
            since,
            step,
            from: edge.toward(motion::lift().as_f32()),
        },
    )
}

/// The one recipe for a shell surface or floating card: fill, corner,
/// hairline and shadow, resolved from tokens. Sets no padding.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceChrome {
    pub fill: Option<Hsla>,
    pub corners: Corners<Pixels>,
    /// The sides with a hairline and its colour.
    pub border: Option<(Edges<bool>, Hsla)>,
    /// The popover shadow's base colour, for a card with no hairline to set it apart.
    pub shadow: Option<Hsla>,
}

impl SurfaceChrome {
    /// A top-level shell surface, filled as the shell fills `surface`.
    pub fn shell(surface: Surface, cx: &App) -> Self {
        Self::shell_for(surface, cx.theme())
    }

    /// [`Self::shell`] under `theme` rather than the live one.
    pub fn shell_for(surface: Surface, theme: &Theme) -> Self {
        Self {
            fill: Some(theme.surface_for(surface)),
            corners: Corners::all(surface_radius()),
            border: Some((Edges::all(true), theme.colors().border)),
            shadow: None,
        }
    }

    /// A floating popover, filled at the theme's surface opacity.
    pub fn popover(cx: &App) -> Self {
        Self::shell(Surface::Panel, cx).fill(cx.theme().surface(None))
    }

    /// A card floating over content: hover card, modal, sheet, tooltip.
    pub fn card(cx: &App) -> Self {
        let colors = cx.theme().colors();
        Self {
            fill: Some(colors.elevated_surface_background),
            corners: Corners::all(Radius::Large.pixels()),
            border: Some((Edges::all(true), colors.border)),
            shadow: None,
        }
    }

    /// A card *inside* a panel, padded from its edge by [`surface_padding`].
    pub fn inner_card(cx: &App) -> Self {
        Self {
            fill: Some(cx.theme().colors().background),
            corners: Corners::all(card_radius()),
            border: None,
            shadow: None,
        }
    }

    pub fn fill(mut self, fill: impl Into<Option<Hsla>>) -> Self {
        self.fill = fill.into();
        self
    }

    pub fn corner(self, radius: Pixels) -> Self {
        self.corners(Corners::all(radius))
    }

    pub fn corners(mut self, corners: Corners<Pixels>) -> Self {
        self.corners = corners;
        self
    }

    /// Corners at `scale`, for a miniature.
    pub fn scale(mut self, scale: f32) -> Self {
        self.corners = self.corners.map(|r| *r * scale);
        self
    }

    /// The hairline on `sides` only; none if no side is set.
    pub fn sides(mut self, sides: Edges<bool>) -> Self {
        let any = sides.top || sides.right || sides.bottom || sides.left;
        self.border = self.border.filter(|_| any).map(|(_, color)| (sides, color));
        self
    }

    pub fn no_border(mut self) -> Self {
        self.border = None;
        self
    }

    /// The popover shadow under it.
    pub fn shadow(mut self, cx: &App) -> Self {
        self.shadow = Some(cx.theme().colors().background);
        self
    }

    pub fn paint<S: Styled>(self, s: S) -> S {
        let Corners {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        } = self.corners;
        let mut s = s;
        for (r, set) in [
            (top_left, S::rounded_tl as fn(S, Pixels) -> S),
            (top_right, S::rounded_tr),
            (bottom_right, S::rounded_br),
            (bottom_left, S::rounded_bl),
        ] {
            if r > px(0.) {
                s = set(s, r);
            }
        }
        if let Some(fill) = self.fill {
            s = s.bg(fill);
        }
        if let Some((sides, color)) = self.border {
            let w = border_width();
            for (on, set) in [
                (sides.top, S::border_t as fn(S, Pixels) -> S),
                (sides.right, S::border_r),
                (sides.bottom, S::border_b),
                (sides.left, S::border_l),
            ] {
                if on {
                    s = set(s, w);
                }
            }
            s = s.border_color(color);
        }
        match self.shadow {
            Some(base) => s.shadow(popover_shadow(base)),
            None => s,
        }
    }
}

/// The two surface levels the shell paints with.
///
/// Neither sets padding.
pub trait PanelSurface: Styled + Sized {
    // Both set the UI font so a fitted panel measures its text in the same font.
    /// A floating popover, filled at the theme's surface opacity.
    fn panel_surface(self, cx: &App) -> Self {
        SurfaceChrome::popover(cx).paint(self).ui_font()
    }

    /// [`panel_surface`](Self::panel_surface) filled as the shell fills `surface`.
    fn panel_surface_for(self, surface: Surface, cx: &App) -> Self {
        SurfaceChrome::shell(surface, cx).paint(self).ui_font()
    }

    /// A card *inside* a panel - one slider, one expanded section.
    fn panel_card(self, cx: &App) -> Self {
        SurfaceChrome::inner_card(cx).paint(self)
    }

    /// A critical notification.
    fn error_tone(self, cx: &App) -> Self {
        self.border(border_width())
            .border_color(cx.theme().colors().level(Level::Error).fg)
    }
}

impl<T: Styled> PanelSurface for T {}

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

/// An inset well sunk into a surface: the page background behind a large corner.
pub fn well<S: Styled>(s: S, cx: &App) -> S {
    s.rounded(Radius::Large.pixels())
        .bg(cx.theme().colors().background)
}

/// The frame cover art and pictures sit in: `side` square, a large corner, clipped.
pub fn artwork(side: Pixels) -> Div {
    div()
        .flex_none()
        .size(side)
        .rounded(Radius::Large.pixels())
        .overflow_hidden()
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
        cx.set_global(FocusScroll(self.scroll.clone()));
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
