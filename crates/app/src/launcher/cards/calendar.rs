use std::time::Duration;

use chrono::{Datelike, Local, NaiveDate};
use gpui::{AnyElement, App, Context, prelude::*};
use ui::IconName;
use ui::patterns::cards::{self, CardButton, CardFace};

use super::{Card, CardDescriptor};
use crate::bar::modules::clock::month_days;
use crate::task::{every, until_next};

pub struct CalendarCard {
    today: NaiveDate,
}

impl Card for CalendarCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "calendar",
        name: "Calendar",
        icon: IconName::GlyphQuatrefoil,
        description: "The date, the week and the days of the month",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        // A timer to midnight would be late after a sleep or a clock change.
        let minute = || until_next(Duration::from_mins(1));
        every(cx, minute, |this: &mut Self, cx| {
            let today = Local::now().date_naive();
            if this.today != today {
                this.today = today;
                cx.notify();
            }
        });
        Self {
            today: Local::now().date_naive(),
        }
    }

    fn draw(&self, face: CardFace, _: Vec<CardButton>, _: &App) -> AnyElement {
        look(face, self.today).into_any_element()
    }
}

fn look(face: CardFace, today: NaiveDate) -> cards::CalendarCard {
    let month = today.format(if face.compact { "%b" } else { "%B" });
    cards::CalendarCard {
        face,
        day: today.day(),
        weekday: today.format("%A").to_string().into(),
        detail: format!("{month}, week {}", today.iso_week().week()).into(),
        days: month_days(today, today, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_has_the_month_and_the_iso_week_of_the_date() {
        for (date, compact, weekday, detail, before, length) in [
            ("2026-12-23", false, "Wednesday", "December, week 52", 1, 31),
            ("2026-12-23", true, "Wednesday", "Dec, week 52", 1, 31),
            // The first and the last day of the month.
            ("2027-02-01", false, "Monday", "February, week 5", 0, 28),
            ("2027-02-28", false, "Sunday", "February, week 8", 0, 28),
            ("2026-11-30", false, "Monday", "November, week 49", 6, 30),
            // The week of a date can be of the year before.
            ("2027-01-01", false, "Friday", "January, week 53", 4, 31),
        ] {
            let today: NaiveDate = date.parse().unwrap();
            let card = look(CardFace { compact }, today);
            assert_eq!((&*card.weekday, &*card.detail), (weekday, detail));
            assert_eq!(card.day, today.day());

            let month = card.days.iter().filter(|day| day.in_month);
            assert_eq!(month.count(), length, "{date}");
            let start = card.days.iter().position(|day| day.in_month);
            assert_eq!(start, Some(before), "{date}");
            let marked: Vec<_> = card.days.iter().filter(|day| day.today).collect();
            assert_eq!(marked.len(), 1);
            assert!(marked[0].in_month && marked[0].day == today.day());
        }
    }
}
