//! The builtin cards of the launcher home, wide and compact.

use gpui::{AnyElement, Pixels, div};
use ui::patterns::calendar::{CalendarDay, WEEK, WEEKS};
use ui::patterns::cards::{
    BatteryCard, CalendarCard, CardButton, CardFace, Charge, ClipKind, ClipLine, ClipboardCard,
    ClockCard, CommitDay, CommitsCard, FocusCard, FocusRun, Gauge, NetworkCard, NotificationLine,
    NotificationsBody, NotificationsCard, NowPlayingCard, NowPlayingTrack, Rates, Sky, SystemCard,
    WeatherCard, WeatherHour, WorkspaceCell, WorkspaceState, WorkspacesCard, commit_weeks,
    weather_hours,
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
    ("Now playing", now_playing),
    ("Now playing, paused", now_playing_paused),
    ("Now playing, empty", now_playing_empty),
    ("Notifications", notifications),
    ("Notifications, none", notifications_none),
    ("Notifications, do not disturb", notifications_quiet),
    ("Clipboard", clipboard),
    ("Clipboard, empty", clipboard_empty),
    ("Workspaces", workspaces),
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

fn button(label: impl Into<SharedString>) -> CardButton {
    let label = label.into();
    CardButton::new(label.clone(), label, None, |_, _| {})
}

fn track(face: CardFace, playing: bool) -> AnyElement {
    let card = NowPlayingCard {
        face,
        title: "Contact".into(),
        detail: "Daft Punk".into(),
        track: Some(NowPlayingTrack {
            cover: None,
            playing,
            played: 161. / 381.,
            time: "2:41 / 6:21".into(),
        }),
        buttons: ["Previous", "Toggle", "Next"].map(button).into(),
    };
    card.into_any_element()
}

fn now_playing(face: CardFace, _: &App) -> AnyElement {
    track(face, true)
}

fn now_playing_paused(face: CardFace, _: &App) -> AnyElement {
    track(face, false)
}

fn now_playing_empty(face: CardFace, _: &App) -> AnyElement {
    let card = NowPlayingCard {
        face,
        title: "Nothing playing".into(),
        detail: "Last played: Contact".into(),
        track: None,
        buttons: vec![button("Start")],
    };
    card.into_any_element()
}

fn notifications(face: CardFace, _: &App) -> AnyElement {
    let rows = [
        ("Ghostty", "Build done in 48 s, 0 warnings", "2 m"),
        ("Mail", "Invoice for December", "14 m"),
        ("Calendar", "Standup in 10 minutes", "1 h"),
    ];
    let rows = rows.map(|(app, text, age)| NotificationLine {
        app: app.into(),
        text: text.into(),
        age: age.into(),
    });
    let card = NotificationsCard {
        face,
        title: "3 new".into(),
        body: NotificationsBody::Rows(rows.into()),
        button: Some(("Clear all".into(), button("Clear all"))),
    };
    card.into_any_element()
}

fn notifications_none(face: CardFace, _: &App) -> AnyElement {
    let card = NotificationsCard {
        face,
        title: "Nothing new".into(),
        body: NotificationsBody::Rows(Vec::new()),
        button: None,
    };
    card.into_any_element()
}

fn notifications_quiet(face: CardFace, _: &App) -> AnyElement {
    let card = NotificationsCard {
        face,
        title: "Do not disturb".into(),
        body: NotificationsBody::Quiet("5 waiting".into()),
        button: Some(("Turn off".into(), button("Turn off"))),
    };
    card.into_any_element()
}

fn clipboard(face: CardFace, cx: &App) -> AnyElement {
    let color = cx.theme().palette.base0c;
    let clips = [
        (
            ClipKind::Text,
            "cargo clippy --workspace --all-targets",
            "now",
        ),
        (ClipKind::Color(color), "#A9BAB3", "4 m"),
        (ClipKind::Image, "Image, 1920 × 1080", "12 m"),
    ];
    let clips = clips.map(|(kind, text, age)| ClipLine {
        kind,
        text: text.into(),
        age: age.into(),
        button: button(text),
    });
    let card = ClipboardCard {
        face,
        clips: clips.into(),
    };
    card.into_any_element()
}

fn clipboard_empty(face: CardFace, _: &App) -> AnyElement {
    let card = ClipboardCard {
        face,
        clips: Vec::new(),
    };
    card.into_any_element()
}

fn workspaces(_: CardFace, _: &App) -> AnyElement {
    let cells = (1..=10).map(|number| WorkspaceCell {
        number,
        state: match number {
            2 => WorkspaceState::Active,
            1 | 3 | 5 => WorkspaceState::Windows,
            6 => WorkspaceState::Urgent,
            _ => WorkspaceState::Empty,
        },
        button: Some(button(format!("Workspace {number}"))),
    });
    let card = WorkspacesCard {
        cells: cells.collect(),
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

fn weather_no_city(face: CardFace, _: &App) -> AnyElement {
    let card = WeatherCard {
        face,
        sky: Sky::Unknown,
        temperature: None,
        title: "No city".into(),
        detail: "Set it in the settings".into(),
        hours: hours(face, [Sky::Unknown; 5]),
        set_up: Some(button("Set up the card")),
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
        buttons: vec![("".into(), button("Pause")), ("".into(), button("Stop"))],
    };
    card.into_any_element()
}

fn focus_idle(face: CardFace, _: &App) -> AnyElement {
    let texts = match face.compact {
        true => ["15", "25", "50"],
        false => ["15 min", "25 min", "50 min"],
    };
    let card = FocusCard {
        face,
        run: None,
        buttons: texts.map(|text| (text.into(), button(text))).into(),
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
        set_up: Some(button("Set up the card")),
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
