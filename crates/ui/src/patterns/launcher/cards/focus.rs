use gpui::{App, IntoElement, Pixels, RenderOnce, SharedString, Window, prelude::*, px, size};

use super::{CardButton, CardFace, capsule, capsule_outline, card_body, dot, glyph, line, ring};
use crate::theme::border_width;
use crate::{ActiveTheme, IconName, Spacing, TextRole, h_flex, v_flex};

/// The most capsules in the row.
const CAPSULES: usize = 25;
const CAPSULE: (Pixels, Pixels) = (px(8.), px(40.));
const CAPSULE_COMPACT: Pixels = px(6.);

/// The rounds of a cycle.
pub const FOCUS_ROUNDS: usize = 4;
const ROUND: Pixels = px(8.);
const ROUND_RING: Pixels = px(10.);
const ROUND_LINE: Pixels = px(2.);
/// The distance between the centres of two rounds.
const ROUND_PITCH: Pixels = px(16.);

const BUTTON: Pixels = px(28.);
const BUTTON_RADIUS: Pixels = px(7.);
const BUTTON_GLYPH: Pixels = px(18.);
const BUTTON_ICON: Pixels = px(14.);

/// A focus that runs or waits.
pub struct FocusRun {
    /// `17:42`.
    pub time: SharedString,
    /// The rounds that are done.
    pub rounds: usize,
    pub minutes: usize,
    /// The part of the time that is over, from 0 to 1.
    pub spent: f32,
    pub paused: bool,
}

impl FocusRun {
    /// The capsules of the row, and which one is the current one.
    fn capsules(&self) -> (usize, usize) {
        let count = self.minutes.clamp(1, CAPSULES);
        (count, ((self.spent * count as f32) as usize).min(count - 1))
    }
}

/// The time left of a focus, or the lengths to start one.
#[derive(IntoElement)]
#[must_use = "FocusCard does nothing unless rendered"]
pub struct FocusCard {
    pub face: CardFace,
    /// `None` with no focus.
    pub run: Option<FocusRun>,
    /// Pause and stop with a focus, else one for each length, with its text.
    pub buttons: Vec<(SharedString, CardButton)>,
}

impl RenderOnce for FocusCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, palette) = (*cx.theme().colors(), cx.theme().palette);
        let compact = self.face.compact;
        let side = size(if compact { CAPSULE_COMPACT } else { CAPSULE.0 }, CAPSULE.1);
        let (count, current) = match &self.run {
            Some(run) => run.capsules(),
            None => (CAPSULES, 0),
        };
        let running = self.run.is_some();
        let capsules = (0..count).map(|ix| match ix {
            _ if !running => capsule(side, palette.base01),
            ix if ix < current => capsule_outline(side, border_width(), palette.base03),
            ix if ix == current => capsule(side, colors.accent),
            _ => capsule(side, colors.text),
        });
        let paused = self.run.as_ref().is_some_and(|run| run.paused);
        let buttons = self
            .buttons
            .into_iter()
            .enumerate()
            .map(|(ix, (text, button))| {
                let button = button
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(BUTTON)
                    .rounded(BUTTON_RADIUS)
                    .bg(palette.base01);
                match (running, ix) {
                    (false, _) => button.px(Spacing::Medium.pixels()).child(line(
                        text,
                        TextRole::Action,
                        colors.text,
                    )),
                    (true, 0) if paused => {
                        button
                            .w(BUTTON)
                            .child(glyph(IconName::Play, BUTTON_ICON, colors.text))
                    }
                    (true, 0) => button.w(BUTTON).child(glyph(
                        IconName::GlyphPills,
                        BUTTON_GLYPH,
                        colors.text,
                    )),
                    (true, _) => button.w(BUTTON).child(glyph(
                        IconName::GlyphSquircle,
                        BUTTON_GLYPH,
                        colors.text_muted,
                    )),
                }
            });
        let title = h_flex().min_w_0().gap(Spacing::Large.pixels());
        let title = match self.run {
            None => title.child(line("Start a focus", TextRole::Action, colors.text)),
            Some(run) => {
                let rounds = (0..FOCUS_ROUNDS).map(|round| {
                    let mark = match round {
                        round if round < run.rounds => dot(ROUND, colors.accent),
                        round if round == run.rounds => ring(ROUND_RING, ROUND_LINE, colors.accent),
                        _ => ring(ROUND_RING, ROUND_LINE, palette.base03),
                    };
                    h_flex().w(ROUND_PITCH).justify_center().child(mark)
                });
                title
                    .child(line(run.time, TextRole::Prefix, colors.text).flex_none())
                    .child(line("Focus", TextRole::Action, colors.text))
                    .when(!compact, |el| el.child(h_flex().children(rounds)))
            }
        };
        card_body(self.face).child(
            v_flex()
                .debug_selector(|| "focus".into())
                .w_full()
                .gap(Spacing::Large.pixels())
                .child(
                    h_flex()
                        .justify_between()
                        .gap(Spacing::XSmall.pixels())
                        .child(title.debug_selector(|| "focus-title".into()))
                        .child(
                            h_flex()
                                .debug_selector(|| "focus-buttons".into())
                                .flex_none()
                                .gap(Spacing::XSmall.pixels())
                                .children(buttons),
                        ),
                )
                .child(
                    h_flex()
                        .debug_selector(|| "focus-capsules".into())
                        .justify_between()
                        .children(capsules),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capsule_is_a_minute_or_a_part_of_a_long_focus() {
        let row = |minutes, spent: f32| {
            let run = FocusRun {
                time: "".into(),
                rounds: 0,
                minutes,
                spent,
                paused: false,
            };
            run.capsules()
        };
        // 17:42 left of 25 min.
        assert_eq!(row(25, 438. / 1500.), (25, 7));
        assert_eq!(row(15, 0.), (15, 0));
        assert_eq!(row(50, 0.5), (25, 12));
        assert_eq!(row(25, 1.), (25, 24));
    }
}
