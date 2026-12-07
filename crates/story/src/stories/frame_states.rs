use gpui::div;
use ui::Surface;
use ui::patterns::frame::{self, FrameSides};
use ui::patterns::{BarEdge, ScreenFrame};

use super::{bar_states, dock_states};
use crate::prelude::*;

const SCREEN: (f32, f32) = (2560., 1440.);
/// The dock story keeps the screen's width and its bottom corners, but not
/// its height, so the bottom edge sits in the window.
const SHORT_SCREEN: f32 = 600.;
// The bar's depths are phase 2's: they move into ui with `BarSpec`.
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let taskbar =
            matches!(self.0, Layout::AttachedDock).then(|| dock_states::taskbar(window, cx));
        let band = frame::band(|_| f32::INFINITY);
        let height = match self.0 {
            Layout::AttachedDock => SHORT_SCREEN,
            _ => SCREEN.1,
        };
        let sides = match self.0 {
            Layout::FloatingBar => FrameSides::new(px(band), None, None),
            Layout::AttachedBar => {
                FrameSides::new(px(band), Some((BarEdge::Top, px(ATTACHED_BAR))), None)
            }
            Layout::AttachedDock => FrameSides::new(
                px(band),
                None,
                Some((BarEdge::Bottom, px(dock_states::taskbar_depth()))),
            ),
        };
        let merged = sides.bar.is_some();
        // A fresh config shows the bar's border.
        let frame = ScreenFrame::new(sides).bar_border(true);

        div().size_full().relative().overflow_hidden().child(
            div()
                .absolute()
                .w(px(SCREEN.0))
                .h(px(height))
                .child(div().absolute().size_full().child(frame))
                .child(
                    div()
                        .absolute()
                        .top(px(if merged { 0. } else { band }))
                        .left(px(band))
                        .w(px(SCREEN.0 - 2. * band))
                        .h(px(if merged { ATTACHED_BAR } else { BAR }))
                        .when(merged, |bar| bar.bg(cx.theme().surface_for(Surface::Bar)))
                        .child(if merged {
                            bar_states::islands(cx).inset(px(band))
                        } else {
                            bar_states::islands(cx)
                        }),
                )
                .when_some(taskbar, |screen, taskbar| {
                    screen.child(
                        div()
                            .absolute()
                            .bottom(px(0.))
                            .left(px(band))
                            .w(px(SCREEN.0 - 2. * band))
                            .h(px(dock_states::taskbar_depth()))
                            .flex()
                            .child(taskbar),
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
