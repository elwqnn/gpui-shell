use gpui::{App, IntoElement, Pixels, RenderOnce, SharedString, Window, div, prelude::*, px};

use super::{CardFace, dot, line};
use crate::{ActiveTheme, Level, Spacing, TextRole, Thresholds, h_flex, v_flex};

/// The side of a dot, and the distance between two dots.
const DOT: (Pixels, Pixels) = (px(16.), px(23.));
/// The rows and the columns of a gauge.
const SIDE: u32 = 3;
const GAUGES_COMPACT: usize = 3;
/// The height of the line under a gauge.
const LABEL: Pixels = px(16.);

/// One measure of the system.
pub struct Gauge {
    pub name: SharedString,
    /// In percent of a full gauge, `None` with no sensor.
    pub value: Option<u32>,
    pub reading: SharedString,
}

/// How many dots of a gauge are lit.
fn lit(value: u32) -> u32 {
    (value * SIDE * SIDE).div_ceil(100)
}

/// Up to four gauges, the first three when compact.
#[derive(IntoElement)]
#[must_use = "SystemCard does nothing unless rendered"]
pub struct SystemCard {
    pub face: CardFace,
    pub gauges: Vec<Gauge>,
}

impl RenderOnce for SystemCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, unlit) = (*cx.theme().colors(), cx.theme().palette.base01);
        let (side, pitch) = DOT;
        let gauge = |(ix, gauge): (usize, Gauge)| {
            let value = gauge.value.unwrap_or(0);
            let level = Level::from_ratio(value as f32 / 100., &Thresholds::METER);
            let (on, lit) = (colors.level(level).fg, lit(value));
            let rows = (0..SIDE).rev().map(|row| {
                h_flex().gap(pitch - side).children(
                    (0..SIDE)
                        .map(|column| row * SIDE + column < lit)
                        .map(|lit| dot(side, if lit { on } else { unlit })),
                )
            });
            v_flex()
                .debug_selector(|| format!("system-gauge-{ix}"))
                .flex_none()
                .w(pitch * (SIDE - 1) as f32 + side)
                .gap(Spacing::Medium.pixels())
                .child(v_flex().gap(pitch - side).children(rows))
                .child(
                    h_flex()
                        .h(LABEL)
                        .justify_between()
                        .child(line(gauge.name, TextRole::ValueXs, colors.text_muted))
                        .child(line(gauge.reading, TextRole::ValueXs, colors.text)),
                )
        };
        let count = if self.face.compact {
            GAUGES_COMPACT
        } else {
            self.gauges.len()
        };
        // The gauges leave the same room between them and at the edges.
        div()
            .flex()
            .size_full()
            .items_center()
            .justify_evenly()
            .children(self.gauges.into_iter().take(count).enumerate().map(gauge))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gauge_has_a_dot_for_each_ninth_that_starts() {
        for (value, dots) in [(0, 0), (1, 1), (11, 1), (12, 2), (48, 5), (61, 6), (88, 8)] {
            assert_eq!(lit(value), dots, "{value}%");
        }
        assert_eq!((lit(89), lit(100)), (9, 9));
    }
}
