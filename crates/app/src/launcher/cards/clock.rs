use std::time::Duration;

use chrono::{Datelike, Local, NaiveDateTime, Timelike};
use gpui::{AnyElement, App, Context, prelude::*};
use ui::IconName;
use ui::patterns::cards::{self, CardButton, CardFace};

use super::{Card, CardDescriptor};
use crate::task::{every, until_next};

pub struct ClockCard;

impl Card for ClockCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "clock",
        name: "Clock",
        icon: IconName::Clock,
        description: "The time as a dot matrix, and the date",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        let minute = || until_next(Duration::from_mins(1));
        every(cx, minute, |_, cx| cx.notify());
        Self
    }

    fn draw(&self, face: CardFace, _: Vec<CardButton>, _: &App) -> AnyElement {
        look(face, Local::now().naive_local()).into_any_element()
    }
}

fn look(face: CardFace, now: NaiveDateTime) -> cards::ClockCard {
    let upper = |format| now.format(format).to_string().to_uppercase().into();
    cards::ClockCard {
        face,
        hour: now.hour(),
        minute: now.minute(),
        weekday: upper("%a"),
        day: now.day(),
        month: upper("%b"),
    }
}
