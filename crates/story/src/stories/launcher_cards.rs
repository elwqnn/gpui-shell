//! The builtin cards of the launcher home, wide and compact.

use gpui::{AnyElement, Pixels, div};
use ui::patterns::calendar::{CalendarDay, WEEK, WEEKS};
use ui::patterns::cards::{
    CalendarCard, CardButton, CardFace, ClipKind, ClipLine, ClipboardCard, ClockCard,
    NotificationLine, NotificationsBody, NotificationsCard, NowPlayingCard, NowPlayingTrack,
    WorkspaceCell, WorkspaceState, WorkspacesCard,
};
use ui::patterns::{WidgetCard, widget_row};

use crate::prelude::*;

type Look = fn(CardFace, &App) -> AnyElement;

/// One function for each card, in the order of the registry of the shell.
const CARDS: &[(&str, Look)] = &[
    ("Clock", clock),
    ("Calendar", calendar),
    ("Now playing", now_playing),
    ("Now playing, paused", now_playing_paused),
    ("Now playing, empty", now_playing_empty),
    ("Notifications", notifications),
    ("Notifications, none", notifications_none),
    ("Notifications, do not disturb", notifications_quiet),
    ("Clipboard", clipboard),
    ("Clipboard, empty", clipboard_empty),
    ("Workspaces", workspaces),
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
