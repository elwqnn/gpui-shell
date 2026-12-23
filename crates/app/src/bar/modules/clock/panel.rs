//! The calendar that the clock opens.

use std::rc::Rc;

use chrono::{Datelike, Days, Local, Months, NaiveDate};
use gpui::{Context, ScrollHandle, Window, prelude::*};
use ui::Handler;
use ui::patterns::calendar::{Calendar, CalendarDay, WEEK, WEEKS};

use crate::config::ActiveConfig;

pub struct CalendarPanel {
    /// Any day of the month shown.
    month: NaiveDate,
    scroll: ScrollHandle,
}

impl CalendarPanel {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            month: Local::now().date_naive(),
            scroll: ScrollHandle::new(),
        }
    }

    fn show(month: Option<NaiveDate>, cx: &Context<Self>) -> Option<Handler> {
        let month = month?;
        let listener = cx.listener(move |this, _: &(), _, cx| {
            this.month = month;
            cx.notify();
        });
        Some(Rc::new(move |window, cx| listener(&(), window, cx)))
    }
}

/// The weeks that hold the month of `date`, from the first day of a week.
fn weeks(date: NaiveDate, sunday_first: bool) -> impl Iterator<Item = NaiveDate> {
    let first = date.with_day(1).unwrap_or(date);
    let weekday = first.weekday();
    let before = if sunday_first {
        weekday.num_days_from_sunday()
    } else {
        weekday.num_days_from_monday()
    };
    let start = first
        .checked_sub_days(Days::new(before.into()))
        .unwrap_or(first);
    start.iter_days().take(WEEKS * WEEK)
}

impl Render for CalendarPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sunday_first = cx.config().bar.modules.clock.week_starts_on_sunday;
        let today = Local::now().date_naive();
        let month = self.month;
        let days: Vec<_> = weeks(month, sunday_first).collect();
        Calendar {
            scroll: self.scroll.clone(),
            title: month.format("%B %Y").to_string().into(),
            week_days: days
                .iter()
                .take(WEEK)
                .map(|day| day.format("%a").to_string().into())
                .collect(),
            days: days
                .iter()
                .map(|day| CalendarDay {
                    day: day.day(),
                    in_month: (day.year(), day.month()) == (month.year(), month.month()),
                    today: *day == today,
                })
                .collect(),
            on_previous: Self::show(month.checked_sub_months(Months::new(1)), cx),
            on_next: Self::show(month.checked_add_months(Months::new(1)), cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn six_weeks_hold_each_month_from_the_first_week_day() {
        for (month, sunday_first, start) in [
            // A leap month: 1 February 2028 is a Tuesday.
            (date(2028, 2, 29), false, date(2028, 1, 31)),
            (date(2028, 2, 29), true, date(2028, 1, 30)),
            // 1 June 2026 is a Monday.
            (date(2026, 6, 15), false, date(2026, 6, 1)),
            (date(2026, 6, 15), true, date(2026, 5, 31)),
            // 1 November 2026 is a Sunday.
            (date(2026, 11, 30), false, date(2026, 10, 26)),
            (date(2026, 11, 30), true, date(2026, 11, 1)),
            // Over the new year.
            (date(2026, 12, 23), false, date(2026, 11, 30)),
            (date(2027, 1, 23), false, date(2026, 12, 28)),
        ] {
            let days: Vec<_> = weeks(month, sunday_first).collect();
            assert_eq!(days.len(), 42);
            assert_eq!(days[0], start, "{month} {sunday_first}");
            let shown = days.iter().filter(|day| day.month() == month.month());
            let length = month.num_days_in_month();
            assert_eq!(shown.count(), usize::from(length), "{month}");
        }
    }

    #[gpui::test]
    fn the_arrows_step_over_the_new_year(cx: &mut gpui::TestAppContext) {
        let panel = cx.new(|_| CalendarPanel {
            month: date(2026, 12, 31),
            scroll: ScrollHandle::new(),
        });
        let cx = cx.add_empty_window();
        let mut step = |by: fn(NaiveDate) -> Option<NaiveDate>| {
            cx.update(|window, cx| {
                let handler = panel.update(cx, |this, cx| CalendarPanel::show(by(this.month), cx));
                handler.unwrap()(window, cx);
                panel.read(cx).month
            })
        };
        let next = |month: NaiveDate| month.checked_add_months(Months::new(1));
        let previous = |month: NaiveDate| month.checked_sub_months(Months::new(1));
        assert_eq!(step(next), date(2027, 1, 31));
        assert_eq!(step(next), date(2027, 2, 28));
        assert_eq!(step(previous), date(2027, 1, 28));
        assert_eq!(step(previous), date(2026, 12, 28));
    }
}
