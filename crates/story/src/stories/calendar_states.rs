use std::rc::Rc;

use ui::Handler;
use ui::patterns::calendar::{Calendar, CalendarDay, WEEK, WEEKS, panel_size};

use crate::prelude::*;

#[derive(Clone, Copy)]
struct Month {
    title: &'static str,
    /// The days of the month before that share its first week.
    before: u32,
    previous_length: u32,
    length: u32,
    today: Option<u32>,
}

fn noop() -> Option<Handler> {
    Some(Rc::new(|_, _| {}))
}

fn day(month: Month, cell: u32) -> CalendarDay {
    let Month { before, length, .. } = month;
    let in_month = (before..before + length).contains(&cell);
    let day = if cell < before {
        month.previous_length - before + cell + 1
    } else {
        (cell - before) % length + 1
    };
    CalendarDay {
        day,
        in_month,
        today: in_month && month.today == Some(day),
    }
}

fn calendar(month: Month, cx: &mut App) -> AnyView {
    panel_story(
        panel_size,
        false,
        move |scroll| Calendar {
            scroll: scroll.clone(),
            title: month.title.into(),
            week_days: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                .map(Into::into)
                .into(),
            days: (0..(WEEK * WEEKS) as u32)
                .map(|cell| day(month, cell))
                .collect(),
            on_previous: noop(),
            on_next: noop(),
        },
        cx,
    )
}

pub fn current_month(_: &mut Window, cx: &mut App) -> AnyView {
    let december = Month {
        title: "December 2026",
        before: 1,
        previous_length: 30,
        length: 31,
        today: Some(23),
    };
    calendar(december, cx)
}

pub fn another_month(_: &mut Window, cx: &mut App) -> AnyView {
    let february = Month {
        title: "February 2027",
        before: 0,
        previous_length: 31,
        length: 28,
        today: None,
    };
    calendar(february, cx)
}
