//! The builtin cards of the launcher home, wide and compact.

use gpui::{AnyElement, Pixels, div};
use ui::patterns::calendar::{CalendarDay, WEEK, WEEKS};
use ui::patterns::cards::{
    CalendarCard, CardButton, CardFace, ClockCard, CommitDay, CommitsCard, FocusCard, FocusRun,
    Sky, WeatherCard, WeatherHour, commit_weeks, weather_hours,
};
use ui::patterns::{WidgetCard, widget_row};

use crate::prelude::*;

type Look = fn(CardFace, &App) -> AnyElement;

/// One function for each card, in the order of the registry of the shell.
const CARDS: &[(&str, Look)] = &[
    ("Clock", clock),
    ("Calendar", calendar),
    ("Weather", |face, _| weather(face, Sky::Showers)),
    ("Weather, clear", |face, _| weather(face, Sky::Clear)),
    ("Weather, partly cloudy", |face, _| {
        weather(face, Sky::PartlyCloudy)
    }),
    ("Weather, cloudy", |face, _| weather(face, Sky::Cloudy)),
    ("Weather, rain", |face, _| weather(face, Sky::Rain)),
    ("Weather, storm", |face, _| weather(face, Sky::Storm)),
    ("Weather, snow", |face, _| weather(face, Sky::Snow)),
    ("Weather, fog", |face, _| weather(face, Sky::Fog)),
    ("Weather, night", |face, _| weather(face, Sky::Night)),
    ("Weather, no connection", |face, _| {
        weather(face, Sky::Unknown)
    }),
    ("Weather, no city", weather_no_city),
    ("Focus", |face, _| focus(face, false)),
    ("Focus, paused", |face, _| focus(face, true)),
    ("Focus, idle", focus_idle),
    ("Commits", commits),
    ("Commits, no folder", commits_no_folder),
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

fn hours(face: CardFace, skies: [Sky; 5]) -> Vec<WeatherHour> {
    let hours = skies.into_iter().enumerate();
    let hours = hours.map(|(ix, sky)| WeatherHour {
        sky,
        time: format!("{}:00", 15 + ix).into(),
    });
    hours.take(weather_hours(face)).collect()
}

fn weather(face: CardFace, sky: Sky) -> AnyElement {
    let (temperature, title, detail) = match sky {
        Sky::Unknown => ("--°", "No connection", "Updated 11:40"),
        _ => ("12°", "Light rain", "Feels like 9°"),
    };
    let skies = match sky {
        Sky::Unknown => [sky; 5],
        _ => [Sky::Cloudy, Sky::Cloudy, Sky::Rain, Sky::Clear, Sky::Night],
    };
    let card = WeatherCard {
        face,
        sky,
        temperature: Some(temperature.into()),
        title: title.into(),
        detail: detail.into(),
        hours: hours(face, skies),
        set_up: None,
    };
    card.into_any_element()
}

fn button(id: usize, label: &'static str) -> CardButton {
    CardButton::new(id, label, None, |_, _| {})
}

fn weather_no_city(face: CardFace, _: &App) -> AnyElement {
    let card = WeatherCard {
        face,
        sky: Sky::Unknown,
        temperature: None,
        title: "No city".into(),
        detail: "Set it in the settings".into(),
        hours: hours(face, [Sky::Unknown; 5]),
        set_up: Some(button(0, "Set up the card")),
    };
    card.into_any_element()
}

fn focus(face: CardFace, paused: bool) -> AnyElement {
    let card = FocusCard {
        face,
        run: Some(FocusRun {
            time: "17:42".into(),
            rounds: 1,
            minutes: 25,
            spent: 0.292,
            paused,
        }),
        buttons: vec![
            ("".into(), button(0, "Pause")),
            ("".into(), button(1, "Stop")),
        ],
    };
    card.into_any_element()
}

fn focus_idle(face: CardFace, _: &App) -> AnyElement {
    let texts = match face.compact {
        true => ["15", "25", "50"],
        false => ["15 min", "25 min", "50 min"],
    };
    let buttons = texts.into_iter().enumerate();
    let card = FocusCard {
        face,
        run: None,
        buttons: buttons
            .map(|(ix, text)| (text.into(), button(ix, text)))
            .collect(),
    };
    card.into_any_element()
}

fn commits(face: CardFace, _: &App) -> AnyElement {
    let count = commit_weeks(face, false);
    let weeks = (0..count).map(|week| {
        std::array::from_fn(|day| match day {
            3.. if week + 1 == count => CommitDay::ToCome,
            _ => CommitDay::Commits([0, 5, 2, 8, 4, 0, 3, 1, 12, 0, 6][(week * 7 + day) % 11]),
        })
    });
    let card = CommitsCard {
        face,
        total: Some("47".into()),
        title: "commits".into(),
        detail: "this week".into(),
        weeks: weeks.collect(),
        set_up: None,
    };
    card.into_any_element()
}

fn commits_no_folder(face: CardFace, _: &App) -> AnyElement {
    let card = CommitsCard {
        face,
        total: None,
        title: "No folder".into(),
        detail: "Set it in the settings".into(),
        weeks: vec![[CommitDay::Commits(0); 7]; commit_weeks(face, true)],
        set_up: Some(button(0, "Set up the card")),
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
