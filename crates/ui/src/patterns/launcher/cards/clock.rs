use gpui::{App, IntoElement, Pixels, RenderOnce, Role, SharedString, Window, prelude::*, px};

use super::{CardFace, card_body, dot, line};
use crate::components::focus::named;
use crate::{ActiveTheme, Spacing, TextRole, format, h_flex, v_flex};

/// The side of a dot, and the distance between two dots.
const DOT: (Pixels, Pixels) = (px(8.), px(11.));
const DOT_COMPACT: (Pixels, Pixels) = (px(6.), px(8.));

const ROWS: usize = 7;
const COLUMNS: usize = 5;
/// The rows of the colon that are lit.
const COLON: [usize; 2] = [2, 4];

/// The 5 by 7 dots of each digit, a row in each byte, as the HD44780 has them.
const DIGITS: [[u8; ROWS]; 10] = [
    [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
    [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
    [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
    [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e],
    [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
    [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
    [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
    [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
    [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
    [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
];

/// Which dots of the last digit of `number` are lit, from the top left.
fn dots(number: u32) -> [[bool; COLUMNS]; ROWS] {
    DIGITS[number as usize % DIGITS.len()]
        .map(|row| std::array::from_fn(|column| row >> (COLUMNS - 1 - column) & 1 == 1))
}

/// The time in a dot matrix, and the date.
#[derive(IntoElement)]
#[must_use = "ClockCard does nothing unless rendered"]
pub struct ClockCard {
    pub face: CardFace,
    pub hour: u32,
    pub minute: u32,
    /// `WED`.
    pub weekday: SharedString,
    pub day: u32,
    /// `DEC`.
    pub month: SharedString,
}

impl RenderOnce for ClockCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, unlit) = (*cx.theme().colors(), cx.theme().palette.base01);
        let (side, pitch) = if self.face.compact { DOT_COMPACT } else { DOT };
        let gap = pitch - side;
        let digit = |number| {
            v_flex().gap(gap).children(dots(number).map(|row| {
                h_flex()
                    .gap(gap)
                    .children(row.map(|lit| dot(side, if lit { colors.text } else { unlit })))
            }))
        };
        let colon = v_flex().gap(gap).children((0..ROWS).map(|row| {
            let lit = COLON.contains(&row);
            dot(side, if lit { colors.accent } else { unlit })
        }));
        let matrix = h_flex()
            .flex_none()
            // One empty column between two parts.
            .gap(pitch + gap)
            .child(digit(self.hour / 10))
            .child(digit(self.hour))
            .child(colon)
            .child(digit(self.minute / 10))
            .child(digit(self.minute));
        let time = format::clock(self.hour, self.minute);

        card_body(self.face)
            .child(
                named(matrix.id("time"), Role::Image, Some(time.into()))
                    .debug_selector(|| "clock-matrix".into()),
            )
            .child(
                v_flex()
                    .debug_selector(|| "clock-date".into())
                    .flex_none()
                    .items_center()
                    .gap(Spacing::XXSmall.pixels())
                    .child(line(self.weekday, TextRole::DataSm, colors.text_muted))
                    .child(line(self.day.to_string(), TextRole::DataLg, colors.text))
                    .child(line(self.month, TextRole::DataSm, colors.text_muted)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_digit_has_its_dots() {
        let drawn = |number| {
            dots(number)
                .map(|row| row.map(|lit| if lit { '#' } else { '.' }).iter().collect())
                .to_vec()
        };
        let expected: [&str; 10] = [
            ".###. #...# #..## #.#.# ##..# #...# .###.",
            "..#.. .##.. ..#.. ..#.. ..#.. ..#.. .###.",
            ".###. #...# ....# ...#. ..#.. .#... #####",
            "##### ...#. ..#.. ...#. ....# #...# .###.",
            "...#. ..##. .#.#. #..#. ##### ...#. ...#.",
            "##### #.... ####. ....# ....# #...# .###.",
            "..##. .#... #.... ####. #...# #...# .###.",
            "##### ....# ...#. ..#.. .#... .#... .#...",
            ".###. #...# #...# .###. #...# #...# .###.",
            ".###. #...# #...# .#### ....# ...#. .##..",
        ];
        for (number, expected) in (0..).zip(expected) {
            let drawn: Vec<String> = drawn(number);
            assert_eq!(drawn.join(" "), expected, "{number}");
        }
        assert_eq!(dots(14), dots(4));
    }
}
