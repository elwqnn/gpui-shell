use gpui::{Bounds, Edges, div, point, size};
use ui::patterns::frame::edge_strip;
use ui::patterns::{BarEdge, ScreenFrame};

use super::{bar_states, dock_states};
use crate::prelude::*;

const SCREEN: (f32, f32) = (2560., 1440.);
/// The dock story keeps the screen's width and its bottom corners, but not
/// its height, so the bottom edge sits in the window.
const SHORT_SCREEN: f32 = 600.;
const BAND: f32 = 6.;
const ATTACHED_BAR: f32 = 48.;
const BAR: f32 = 60.;

#[derive(Clone, Copy)]
enum Layout {
    FloatingBar,
    AttachedBar,
    AttachedDock,
}

/// The screen at 1:1 from its top left corner.
struct FrameState(Layout);

impl Render for FrameState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let height = match self.0 {
            Layout::AttachedDock => SHORT_SCREEN,
            _ => SCREEN.1,
        };
        let screen = Bounds::new(point(px(0.), px(0.)), size(px(SCREEN.0), px(height)));
        let mut depths = Edges::all(px(BAND));
        let mut cutouts = Vec::new();
        let mut border = None;
        let mut bar = (px(BAND), px(BAR), None);
        match self.0 {
            Layout::FloatingBar => {}
            Layout::AttachedBar => {
                depths.top = px(ATTACHED_BAR);
                border = Some(theme.colors().border);
                bar = (px(0.), px(ATTACHED_BAR), Some(px(BAND)));
            }
            Layout::AttachedDock => {
                depths.bottom = px(dock_states::taskbar_depth());
                let mut insets = depths;
                insets.bottom = px(0.);
                cutouts.push(edge_strip(screen, BarEdge::Bottom, depths.bottom, insets));
            }
        }
        let (bar_top, bar_height, bar_inset) = bar;
        let frame = ScreenFrame::new(theme.surface(None))
            .depths(depths)
            .cutouts(cutouts)
            .radius(Radius::XXLarge.pixels())
            .border(border);

        div().size_full().relative().overflow_hidden().child(
            div()
                .absolute()
                .w(px(SCREEN.0))
                .h(px(height))
                .child(div().absolute().size_full().child(frame))
                .child(
                    div()
                        .absolute()
                        .top(bar_top)
                        .left(px(BAND))
                        .w(px(SCREEN.0 - 2. * BAND))
                        .h(bar_height)
                        .child(match bar_inset {
                            Some(inset) => bar_states::islands(cx).inset(inset),
                            None => bar_states::islands(cx),
                        }),
                )
                .when(matches!(self.0, Layout::AttachedDock), |screen| {
                    screen.child(
                        div()
                            .absolute()
                            .bottom(px(0.))
                            .left(px(BAND))
                            .w(px(SCREEN.0 - 2. * BAND))
                            .h(px(dock_states::taskbar_depth()))
                            .flex()
                            .child(dock_states::taskbar(cx)),
                    )
                }),
        )
    }
}

fn view(layout: Layout, cx: &mut App) -> AnyView {
    cx.new(|_| FrameState(layout)).into()
}

pub fn floating_bar(_: &mut Window, cx: &mut App) -> AnyView {
    view(Layout::FloatingBar, cx)
}

pub fn attached_bar(_: &mut Window, cx: &mut App) -> AnyView {
    view(Layout::AttachedBar, cx)
}

pub fn attached_dock(_: &mut Window, cx: &mut App) -> AnyView {
    view(Layout::AttachedDock, cx)
}
