use gpui::{App, IntoElement, Pixels, RenderOnce, SharedString, Window, prelude::*, px};

use super::{CardButton, CardFace, card_body, dot, edge_radius, glyph, line, ring};
use crate::{ActiveTheme, IconName, Spacing, TextRole, h_flex, v_flex};

const PITCH: Pixels = px(14.);
const NONE: Pixels = px(4.);
const FEW: Pixels = px(10.);
const SOME: Pixels = px(14.);
const MANY: Pixels = px(18.);
const TO_COME: Pixels = px(6.);
const TO_COME_LINE: Pixels = px(1.25);
/// More room before the current week.
const NOW_GAP: Pixels = px(4.);

/// How many weeks a card has room for, with a number of commits or with a
/// message at its left.
pub fn commit_weeks(face: CardFace, message: bool) -> usize {
    match (face.compact, message) {
        (false, false) => 16,
        (false, true) => 12,
        (true, false) => 8,
        (true, true) => 5,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitDay {
    Commits(u32),
    ToCome,
}

/// The commits of the week, and the last weeks as a grid.
#[derive(IntoElement)]
#[must_use = "CommitsCard does nothing unless rendered"]
pub struct CommitsCard {
    pub face: CardFace,
    /// `None` leaves its room to the text.
    pub total: Option<SharedString>,
    pub title: SharedString,
    pub detail: SharedString,
    /// From Monday, the current week last.
    pub weeks: Vec<[CommitDay; 7]>,
    /// A press on the whole card.
    pub set_up: Option<CardButton>,
}

impl RenderOnce for CommitsCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, palette) = (*cx.theme().colors(), cx.theme().palette);
        let last = self.weeks.len().saturating_sub(1);
        let weeks = self.weeks.into_iter().enumerate().map(|(ix, week)| {
            let now = ix == last;
            let ink = |color| if now { colors.accent } else { color };
            v_flex()
                .when(now, |el| el.ml(NOW_GAP))
                .children(week.map(|day| {
                    let mark = match day {
                        CommitDay::ToCome => ring(TO_COME, TO_COME_LINE, colors.accent),
                        CommitDay::Commits(0) => dot(NONE, ink(palette.base02)),
                        CommitDay::Commits(1..=2) => {
                            glyph(IconName::GlyphCircle, FEW, ink(palette.base03))
                        }
                        CommitDay::Commits(3..=6) => {
                            glyph(IconName::GlyphSquircle, SOME, ink(palette.base04))
                        }
                        CommitDay::Commits(_) => {
                            glyph(IconName::GlyphQuatrefoil, MANY, ink(palette.base05))
                        }
                    };
                    h_flex()
                        .flex_none()
                        .size(PITCH)
                        .justify_center()
                        .child(mark)
                }))
        });
        let total = self
            .total
            .map(|total| line(total, TextRole::Display, colors.text));
        let card = card_body(self.face)
            .gap(Spacing::XSmall.pixels())
            .child(
                v_flex()
                    .debug_selector(|| "commits-week".into())
                    .min_w_0()
                    .children(total)
                    .child(line(self.title, TextRole::Action, colors.text))
                    .child(line(self.detail, TextRole::Tag, colors.text_muted)),
            )
            .child(
                h_flex()
                    .debug_selector(|| "commits-weeks".into())
                    .flex_none()
                    .children(weeks),
            );
        match self.set_up {
            Some(button) => button
                .at_edge()
                .size_full()
                .rounded(edge_radius())
                .child(card)
                .into_any_element(),
            None => card.into_any_element(),
        }
    }
}
