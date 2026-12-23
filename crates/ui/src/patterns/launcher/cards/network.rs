use gpui::{App, IntoElement, Pixels, RenderOnce, SharedString, Window, prelude::*, px, size};

use super::{CardFace, capsule, card_body, glyph, line};
use crate::{ActiveTheme, IconName, Spacing, TextRole, format, h_flex, v_flex};

const GLYPH: Pixels = px(20.);
/// The capsule before "Down" and "Up".
const KEY: (Pixels, Pixels) = (px(5.), px(12.));
/// The width of a bar, and the distance between two bars.
const BAR: (Pixels, Pixels) = (px(5.), px(8.));
/// The longest bar over and under the axis.
const DOWN: Pixels = px(54.);
const UP: Pixels = px(30.);
const AXIS: Pixels = px(3.);
/// From the name to the rates, and from "Down" to its rate.
const GAP: Pixels = px(10.);
const BARS: usize = 21;
const BARS_COMPACT: usize = 12;

/// A rate in KB/s.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rates {
    pub down: u32,
    pub up: u32,
}

/// The last `count` samples, with empty ones before a short history.
fn last(samples: &[Rates], count: usize) -> Vec<Rates> {
    let samples = &samples[samples.len().saturating_sub(count)..];
    let mut bars = vec![Rates::default(); count - samples.len()];
    bars.extend(samples);
    bars
}

/// The length of a bar: `peak` has `longest`, and nothing is under a dot.
fn length(rate: u32, peak: u32, longest: Pixels) -> Pixels {
    (longest * (rate as f32 / peak.max(1) as f32)).max(BAR.0)
}

/// The network link, its rates now and their last minutes.
#[derive(IntoElement)]
#[must_use = "NetworkCard does nothing unless rendered"]
pub struct NetworkCard {
    pub face: CardFace,
    /// The name of the link, `None` when offline.
    pub link: Option<SharedString>,
    pub now: Rates,
    /// Oldest first.
    pub samples: Vec<Rates>,
}

impl RenderOnce for NetworkCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, palette) = (*cx.theme().colors(), &cx.theme().palette);
        let online = self.link.is_some();
        let (text, mark, down, up) = if online {
            (colors.text, colors.text, palette.base0c, palette.base0e)
        } else {
            let off = palette.base02;
            (colors.text_muted, off, off, off)
        };
        let (now, samples) = if online {
            (self.now, self.samples)
        } else {
            Default::default()
        };

        let title = h_flex()
            .gap(Spacing::Medium.pixels())
            .child(glyph(IconName::GlyphRings, GLYPH, mark))
            .child(line(
                self.link.unwrap_or_else(|| "Offline".into()),
                TextRole::Action,
                text,
            ));
        let keys = [("Down", down), ("Up", up)].map(|(name, color)| {
            h_flex()
                .gap(Spacing::Medium.pixels())
                .child(capsule(size(KEY.0, KEY.1), color))
                .child(line(name, TextRole::Tag, colors.text_muted))
        });
        let rates = [now.down, now.up].map(|rate| line(format::rate(rate), TextRole::DataSm, text));
        let rows = || v_flex().flex_none().gap(Spacing::XSmall.pixels());

        let count = if self.face.compact {
            BARS_COMPACT
        } else {
            BARS
        };
        let samples = last(&samples, count);
        let peak = |rate: fn(&Rates) -> u32| samples.iter().map(rate).max().unwrap_or(0);
        let (peak_down, peak_up) = (peak(|s| s.down), peak(|s| s.up));
        let bars = samples.iter().map(|sample| {
            let bar = |length, color| capsule(size(BAR.0, length), color);
            v_flex()
                .gap(AXIS)
                .child(
                    v_flex()
                        .h(DOWN)
                        .justify_end()
                        .child(bar(length(sample.down, peak_down, DOWN), down)),
                )
                .child(
                    v_flex()
                        .h(UP)
                        .child(bar(length(sample.up, peak_up, UP), up)),
                )
        });

        card_body(self.face)
            .gap(Spacing::Medium.pixels())
            .child(
                v_flex()
                    .debug_selector(|| "network-link".into())
                    .min_w_0()
                    .gap(GAP)
                    .child(title)
                    .child(
                        h_flex()
                            .gap(GAP)
                            .child(rows().children(keys))
                            .child(rows().children(rates)),
                    ),
            )
            .child(
                // A gap would round to whole pixels, and the row to a wrong width.
                h_flex()
                    .debug_selector(|| "network-bars".into())
                    .flex_none()
                    .w(BAR.1 * (count - 1) as f32 + BAR.0)
                    .justify_between()
                    .children(bars),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_has_the_length_of_its_rate() {
        assert_eq!(length(200, 200, DOWN), DOWN);
        assert_eq!(length(100, 200, UP), px(15.));
        for (rate, peak) in [(0, 200), (1, 200), (0, 0)] {
            assert_eq!(length(rate, peak, DOWN), px(5.));
        }
    }

    #[test]
    fn the_newest_sample_is_the_last_bar() {
        let sample = |down| Rates { down, up: 0 };
        let samples = [1, 2, 3].map(sample);
        assert_eq!(last(&samples, 2), [2, 3].map(sample));
        assert_eq!(last(&samples, 5), [0, 0, 1, 2, 3].map(sample));
    }
}
