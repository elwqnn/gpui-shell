//! The builtin cards of the launcher home, wide and compact.

use gpui::{AnyElement, Pixels, div};
use ui::patterns::calendar::{CalendarDay, WEEK, WEEKS};
use ui::patterns::cards::{CalendarCard, CardFace, ClockCard};
use ui::patterns::{WidgetCard, widget_row};

use crate::prelude::*;

type Look = fn(CardFace, &App) -> AnyElement;

/// One function for each card, in the order of the registry of the shell.
const CARDS: &[(&str, Look)] = &[("Clock", clock), ("Calendar", calendar)];

const HEIGHT: Pixels = px(111.);
const WIDE: Pixels = px(352.);
const COMPACT: Pixels = px(262.);

fn clock(face: CardFace, _: &App) -> AnyElement {
    let card = ClockCard {
        face,
        hour: 10,
        minute: 42,
        weekday: "WED".into(),
        day: 23,
        month: "DEC".into(),
    };
    card.into_any_element()
}

fn calendar(face: CardFace, _: &App) -> AnyElement {
    let month = if face.compact { "Dec" } else { "December" };
    let days = (0..(WEEK * WEEKS) as u32).map(|cell| CalendarDay {
        day: if cell == 0 { 30 } else { (cell - 1) % 31 + 1 },
        in_month: (1..32).contains(&cell),
        today: cell == 23,
    });
    let card = CalendarCard {
        face,
        day: 23,
        weekday: "Wednesday".into(),
        detail: format!("{month}, week 52").into(),
        days: days.collect(),
    };
    card.into_any_element()
}

struct LauncherCardsStory;

impl Render for LauncherCardsStory {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let forms = |look: Look| {
            [(WIDE, false), (COMPACT, true)].map(|(width, compact)| {
                let card = WidgetCard::ready(look(CardFace { compact }, cx));
                div().w(width).h(HEIGHT).child(widget_row([card]))
            })
        };
        v_flex()
            .gap(Spacing::XLarge.pixels())
            .children(CARDS.iter().map(|(name, look)| {
                let row = h_flex().gap(Spacing::Large.pixels()).children(forms(*look));
                example(*name, row.into_any_element())
            }))
    }
}

pub fn build(_window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| LauncherCardsStory).into()
}
