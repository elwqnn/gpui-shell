use gpui::div;
use ui::patterns::frame::{self, FrameSides};
use ui::patterns::{BarEdge, BarStyle, ScreenFrame};

use super::{bar_states, dock_states};
use crate::prelude::*;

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
        let screen = bar_states::SCREEN;
        let height = match self.0 {
            Layout::AttachedDock => px(SHORT_SCREEN),
            _ => screen.height,
        };
        let mut bar = bar_states::spec(cx);
        if matches!(self.0, Layout::AttachedBar) {
            // This layout shows a frame side, which only an attached bar draws.
            bar.style = BarStyle::Attached;
        }
        // `Config::bar_spec`: with the frame on, an attached bar is one of its sides.
        bar.framed = matches!(bar.style, BarStyle::Attached | BarStyle::Frame);
        let thickness = bar.fit(f32::INFINITY).1;
        // `Config::dock_is_frame_side`: an edge the bar already frames keeps the bar.
        let dock_side =
            matches!(self.0, Layout::AttachedDock) && !(bar.framed && bar.edge == BarEdge::Bottom);
        let sides = FrameSides::new(
            px(band),
            bar.framed.then(|| (bar.edge, px(thickness))),
            dock_side.then(|| (BarEdge::Bottom, px(dock_states::taskbar_depth()))),
        );
        let frame = ScreenFrame::new(sides).bar_border(bar.show_border);

        div().size_full().relative().overflow_hidden().child(
            div()
                .absolute()
                .w(screen.width)
                .h(height)
                .child(div().absolute().size_full().child(frame))
                // The frame's strips reserve their band first, so the bar
                // window opens inside them, or flush with its edge as a side.
                .child(bar.window(px(band), 1.).child(bar_states::surface(bar, cx)))
                .when_some(taskbar, |el, taskbar| {
                    el.child(
                        div()
                            .absolute()
                            .bottom(px(0.))
                            .left(px(band))
                            .w(screen.width - px(band) * 2.)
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
