use gpui::div;
use ui::patterns::frame::{self, FrameSides};
use ui::patterns::{BarEdge, BarSpec, BarStyle, ScreenFrame};

use super::{bar_states, dock_states};
use crate::prelude::*;

const SCREEN: (f32, f32) = (2560., 1440.);
/// The dock story keeps the screen's width and its bottom corners, but not
/// its height, so the bottom edge sits in the window.
const SHORT_SCREEN: f32 = 600.;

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
        // The workbench's bar: a frame side in the attached layout, islands otherwise.
        let merged = matches!(self.0, Layout::AttachedBar);
        let bar = BarSpec {
            edge: BarEdge::Top,
            style: if merged {
                BarStyle::Attached
            } else {
                BarStyle::Bubbles
            },
            framed: merged,
            ..bar_states::spec(cx)
        };
        let depth = bar.fit(f32::INFINITY).1;
        let sides = FrameSides::new(
            px(band),
            merged.then(|| (BarEdge::Top, px(depth))),
            matches!(self.0, Layout::AttachedDock)
                .then(|| (BarEdge::Bottom, px(dock_states::taskbar_depth()))),
        );
        let frame = ScreenFrame::new(sides).bar_border(bar.show_border);

        div().size_full().relative().overflow_hidden().child(
            div()
                .absolute()
                .w(px(SCREEN.0))
                .h(px(height))
                .child(div().absolute().size_full().child(frame))
                // The frame's strips reserve their band first, so the bar
                // window opens inside them, flush with the top when it is
                // a frame side.
                .child(
                    div()
                        .absolute()
                        .top(px(if merged { 0. } else { band }))
                        .left(px(band))
                        .w(px(SCREEN.0 - 2. * band))
                        .h(px(depth))
                        .child(bar_states::surface(bar, cx)),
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
