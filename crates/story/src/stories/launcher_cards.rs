//! The builtin cards of the launcher home, wide and compact.

use gpui::{AnyElement, Pixels, div};
use ui::patterns::calendar::{CalendarDay, WEEK, WEEKS};
use ui::patterns::cards::{
    BatteryCard, CalendarCard, CardFace, Charge, ClockCard, Gauge, NetworkCard, Rates, SystemCard,
};
use ui::patterns::{WidgetCard, widget_row};

use crate::prelude::*;

type Look = fn(CardFace, &App) -> AnyElement;

/// One function for each card, in the order of the registry of the shell.
const CARDS: &[(&str, Look)] = &[
    ("Clock", clock),
    ("Calendar", calendar),
    ("System", |face, _| system(face, [12, 48, 61, 88], "61°")),
    ("System, high load", |face, _| {
        system(face, [97, 48, 91, 88], "91°")
    }),
    ("System, no sensor", |face, _| {
        system(face, [12, 48, 0, 88], "--")
    }),
    ("Network", |face, _| network(face, Some("Wi-Fi"))),
    ("Network, offline", |face, _| network(face, None)),
    ("Battery", |face, _| {
        battery(face, Some((82, Level::Neutral)), "3h 10m remaining")
    }),
    ("Battery, charge limit", |face, _| {
        let detail = match face.compact {
            true => "10h 10m remaining",
            false => "10h 10m remaining · limit 80%",
        };
        battery(face, Some((82, Level::Neutral)), detail)
    }),
    ("Battery, low", |face, _| {
        battery(face, Some((9, Level::Warning)), "0h 18m remaining")
    }),
    ("No battery", |face, _| battery(face, None, "")),
];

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

fn system(face: CardFace, values: [u32; 4], temperature: &'static str) -> AnyElement {
    let gauge = |(name, value): (&'static str, u32)| Gauge {
        name: name.into(),
        value: Some(value),
        reading: match name {
            "TEMP" => temperature.into(),
            _ => format!("{value}%").into(),
        },
    };
    let gauges = ["CPU", "MEM", "TEMP", "DISK"].into_iter().zip(values);
    let card = SystemCard {
        face,
        gauges: gauges.map(gauge).collect(),
    };
    card.into_any_element()
}

fn network(face: CardFace, link: Option<&'static str>) -> AnyElement {
    const DOWN: [u32; 21] = [
        8, 12, 20, 32, 26, 18, 12, 22, 38, 50, 44, 30, 20, 14, 10, 18, 34, 54, 46, 28, 20,
    ];
    const UP: [u32; 21] = [
        5, 7, 9, 14, 11, 7, 5, 8, 12, 16, 13, 9, 7, 5, 8, 14, 22, 30, 20, 12, 8,
    ];
    let samples = DOWN.into_iter().zip(UP);
    let card = NetworkCard {
        face,
        link: link.map(Into::into),
        now: Rates {
            down: 4200,
            up: 310,
        },
        samples: samples.map(|(down, up)| Rates { down, up }).collect(),
    };
    card.into_any_element()
}

fn battery(face: CardFace, now: Option<(u8, Level)>, detail: &'static str) -> AnyElement {
    let charge = |(percent, level)| Charge { percent, level };
    let devices = [
        (IconName::Headphones, charge((64, Level::Neutral))),
        (IconName::Mouse, charge((18, Level::Warning))),
    ];
    let card = BatteryCard {
        face,
        charge: now.map(charge),
        detail: detail.into(),
        devices: devices.into(),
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
