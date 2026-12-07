use gpui::{Div, div};
use ui::patterns::OsdIndicator;
use ui::patterns::osd::window_size;

use crate::prelude::*;

struct OsdState {
    icon: IconName,
    level: u8,
    muted: bool,
    vertical: bool,
}

/// The OSD window, as the shell sizes it.
pub fn pill(icon: IconName, level: u8, muted: bool, vertical: bool) -> Div {
    let size = window_size(vertical);
    div().w(size.width).h(size.height).child(
        OsdIndicator::new(icon, level)
            .vertical(vertical)
            .muted(muted),
    )
}

impl Render for OsdState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().p(Spacing::XLarge.pixels()).child(pill(
            self.icon,
            self.level,
            self.muted,
            self.vertical,
        ))
    }
}

fn view(icon: IconName, level: u8, muted: bool, vertical: bool, cx: &mut App) -> AnyView {
    cx.new(|_| OsdState {
        icon,
        level,
        muted,
        vertical,
    })
    .into()
}

pub fn volume_right(_: &mut Window, cx: &mut App) -> AnyView {
    view(IconName::Volume, 64, false, true, cx)
}

pub fn volume_bottom(_: &mut Window, cx: &mut App) -> AnyView {
    view(IconName::Volume, 64, false, false, cx)
}

pub fn brightness(_: &mut Window, cx: &mut App) -> AnyView {
    view(IconName::Sun, 70, false, true, cx)
}

pub fn muted(_: &mut Window, cx: &mut App) -> AnyView {
    view(IconName::VolumeOff, 64, true, true, cx)
}

pub fn over_100(_: &mut Window, cx: &mut App) -> AnyView {
    view(IconName::Volume, 125, false, true, cx)
}
