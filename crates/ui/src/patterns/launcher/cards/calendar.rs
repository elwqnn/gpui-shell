use gpui::{App, IntoElement, Pixels, RenderOnce, SharedString, Window, prelude::*, px};

use super::{CardFace, card_body, dot, glyph, line, ring};
use crate::patterns::calendar::{CalendarDay, WEEK};
use crate::{ActiveTheme, IconName, Spacing, TextRole, h_flex, v_flex};

/// The side of a day, dot and room.
const CELL: Pixels = px(17.);
const DOT: Pixels = px(10.);
const RING_LINE: Pixels = px(1.5);
const TODAY: Pixels = px(18.);
/// Saturday and Sunday of a week that starts on Monday.
const WEEKEND: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// A day of another month.
    Empty,
    Past,
    Today,
    Future,
}

/// The marks of the weeks that hold a day of the month.
fn marks(days: &[CalendarDay]) -> Vec<Vec<Mark>> {
    let today = days.iter().position(|day| day.today);
    let mark = |(ix, day): (usize, &CalendarDay)| match day {
        day if !day.in_month => Mark::Empty,
        day if day.today => Mark::Today,
        _ if today.is_some_and(|today| ix < today) => Mark::Past,
        _ => Mark::Future,
    };
    let marks: Vec<Mark> = days.iter().enumerate().map(mark).collect();
    marks
        .chunks(WEEK)
        .filter(|week| week.iter().any(|mark| *mark != Mark::Empty))
        .map(<[Mark]>::to_vec)
        .collect()
}

/// The date, and its month as dots.
#[derive(IntoElement)]
#[must_use = "CalendarCard does nothing unless rendered"]
pub struct CalendarCard {
    pub face: CardFace,
    pub day: u32,
    pub weekday: SharedString,
    /// `December, week 52`.
    pub detail: SharedString,
    /// Whole weeks from Monday, one of them with today.
    pub days: Vec<CalendarDay>,
}

impl RenderOnce for CalendarCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (colors, palette) = (*cx.theme().colors(), &cx.theme().palette);
        let (workday, weekend) = (palette.base03, palette.base02);
        let weeks = marks(&self.days).into_iter().map(|week| {
            h_flex().children(week.into_iter().enumerate().map(|(column, mark)| {
                let color = if column < WEEKEND { workday } else { weekend };
                h_flex()
                    .flex_none()
                    .size(CELL)
                    .justify_center()
                    .children(match mark {
                        Mark::Empty => None,
                        Mark::Past => Some(dot(DOT, color)),
                        Mark::Today => Some(glyph(IconName::GlyphQuatrefoil, TODAY, colors.accent)),
                        Mark::Future => Some(ring(DOT, RING_LINE, color)),
                    })
            }))
        });
        card_body(self.face)
            .gap(Spacing::Medium.pixels())
            .child(
                v_flex()
                    .debug_selector(|| "calendar-date".into())
                    .min_w_0()
                    .child(line(self.day.to_string(), TextRole::Display, colors.text))
                    .child(line(self.weekday, TextRole::Action, colors.text))
                    .child(line(self.detail, TextRole::Tag, colors.text_muted)),
            )
            .child(
                v_flex()
                    .debug_selector(|| "calendar-month".into())
                    .flex_none()
                    .children(weeks),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A month of `length` days whose day 1 is `before` days after a Monday.
    fn month(before: u32, length: u32, today: u32) -> Vec<Vec<Mark>> {
        let days = (0..42).map(|ix| CalendarDay {
            day: ix,
            in_month: (before..before + length).contains(&ix),
            today: ix + 1 == before + today,
        });
        marks(&days.collect::<Vec<_>>())
    }

    #[test]
    fn a_month_has_only_its_own_weeks() {
        for (before, length, weeks) in [(0, 28, 4), (2, 28, 5), (1, 31, 5), (6, 30, 6), (5, 31, 6)]
        {
            for today in 1..=length {
                let marks = month(before, length, today);
                assert_eq!(marks.len(), weeks, "{length} days after {before}");
                let count = |mark| marks.iter().flatten().filter(|m| **m == mark).count() as u32;
                assert_eq!(count(Mark::Past), today - 1);
                assert_eq!(count(Mark::Today), 1);
                assert_eq!(count(Mark::Future), length - today);
            }
        }
    }
}
