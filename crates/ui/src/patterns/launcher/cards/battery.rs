use gpui::{App, IntoElement, Pixels, RenderOnce, SharedString, Window, prelude::*, px, size};

use super::{CardFace, capsule, capsule_outline, card_body, glyph, line};
use crate::theme::border_width;
use crate::{ActiveTheme, IconName, Level, Spacing, TextRole, format, h_flex, v_flex};

const CAPSULES: usize = 10;
const CAPSULE: (Pixels, Pixels) = (px(12.), px(44.));
const CAPSULE_COMPACT: (Pixels, Pixels) = (px(8.), px(44.));
const GAP: Pixels = px(6.);
const GAP_COMPACT: Pixels = px(5.);
/// "100%" is one digit wider, and the narrowest card has no room for it.
const GAP_COMPACT_FULL: Pixels = px(3.);
/// From the capsules to the line under them.
const ROWS_GAP: Pixels = px(21.);
/// The icon of a device, its box, and the gap to its charge.
const DEVICE: (Pixels, Pixels) = (px(10.), px(16.));
const DEVICE_GAP: Pixels = px(6.);

/// How much of a battery is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charge {
    pub percent: u8,
    pub level: Level,
}

/// How many capsules are full: none only for an empty battery.
fn filled(percent: u8) -> usize {
    let round = (usize::from(percent) + 5) / 10;
    round.clamp(usize::from(percent > 0), CAPSULES)
}

/// The battery of the computer, and those of the devices around it.
#[derive(IntoElement)]
#[must_use = "BatteryCard does nothing unless rendered"]
pub struct BatteryCard {
    pub face: CardFace,
    /// `None` with no battery.
    pub charge: Option<Charge>,
    /// `3h 10m remaining`.
    pub detail: SharedString,
    pub devices: Vec<(IconName, Charge)>,
}

impl RenderOnce for BatteryCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, empty) = (*cx.theme().colors(), cx.theme().palette.base03);
        let ((width, height), gap) = match self.charge {
            _ if !self.face.compact => (CAPSULE, GAP),
            Some(Charge { percent: 100.., .. }) => (CAPSULE_COMPACT, GAP_COMPACT_FULL),
            _ => (CAPSULE_COMPACT, GAP_COMPACT),
        };
        let (title, role, full, color) = match self.charge {
            Some(Charge { percent, level }) => {
                let level = match level {
                    Level::Neutral => Level::Success,
                    level => level,
                };
                let title = format::percent(percent).into();
                let color = colors.level(level).fg;
                (title, TextRole::Display, filled(percent), color)
            }
            None => (
                SharedString::from("No battery"),
                TextRole::Title,
                0,
                colors.text,
            ),
        };
        let capsules = (0..CAPSULES).map(|ix| match ix < full {
            true => capsule(size(width, height), color),
            false => capsule_outline(size(width, height), border_width(), empty),
        });
        let devices = self.devices.into_iter().map(|(icon, charge)| {
            let (mark, text) = match charge.level {
                Level::Neutral => (colors.text_muted, colors.text),
                level => (colors.level(level).fg, colors.level(level).fg),
            };
            h_flex()
                .flex_none()
                .gap(DEVICE_GAP)
                .child(
                    h_flex()
                        .size(DEVICE.1)
                        .justify_center()
                        .child(glyph(icon, DEVICE.0, mark)),
                )
                .child(line(
                    format::percent(charge.percent),
                    TextRole::DataSm,
                    text,
                ))
        });
        let row = || h_flex().justify_between().gap(Spacing::Medium.pixels());

        card_body(self.face).child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(ROWS_GAP)
                .child(
                    // The line of the percent is taller than the capsules.
                    row()
                        .h(height)
                        .child(
                            line(title, role, colors.text)
                                .debug_selector(|| "battery-charge".into()),
                        )
                        .child(
                            h_flex()
                                .debug_selector(|| "battery-capsules".into())
                                .flex_none()
                                .gap(gap)
                                .children(capsules),
                        ),
                )
                .child(
                    row()
                        .child(
                            line(self.detail, TextRole::Tag, colors.text_muted)
                                .debug_selector(|| "battery-detail".into()),
                        )
                        .child(
                            h_flex()
                                .debug_selector(|| "battery-devices".into())
                                .flex_none()
                                .gap(Spacing::XLarge.pixels())
                                .children(devices),
                        ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capsule_is_a_tenth_of_the_battery() {
        for (percent, capsules) in [(0, 0), (1, 1), (9, 1), (82, 8), (95, 10), (100, 10)] {
            assert_eq!(filled(percent), capsules, "{percent}%");
        }
    }
}
