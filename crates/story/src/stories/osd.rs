//! OSD - the pill that flashes on a volume or brightness change.

use gpui::AnyElement;
use ui::IconName;

use super::osd_states::pill;
use crate::prelude::*;

/// Same icons the shell's own OSD uses.
const VOLUME: IconName = IconName::Volume;
const MUTED: IconName = IconName::VolumeOff;
const BRIGHT: IconName = IconName::Sun;

fn horizontal(icon: IconName, level: u8, muted: bool) -> AnyElement {
    pill(icon, level, muted, false).into_any_element()
}

pub struct OsdStory;

impl Render for OsdStory {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        v_flex().gap(Spacing::XLarge.pixels()).child(example_group(
            "OSD",
            vec![
                example("Volume", horizontal(VOLUME, 62, false)),
                example("Brightness", horizontal(BRIGHT, 35, false)),
                example("Muted", horizontal(MUTED, 64, true))
                    .description("Icon and track take the error colour; the level stays."),
                example("Overamplified", horizontal(VOLUME, 130, false)).description(
                    "The track is full and takes the warning colour; the number does not clamp.",
                ),
                example("Vertical", pill(VOLUME, 62, false, true).into_any_element())
                    .description("Value on top, fill still grows from the bottom."),
            ],
        ))
    }
}

pub fn build(_window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_cx| OsdStory).into()
}
