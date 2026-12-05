use std::path::PathBuf;
use std::rc::Rc;

use gpui::{ScrollHandle, div};
use ui::patterns::notification::{
    NotificationCenterPanel, NotificationItem, NotificationPopup, PEEK_COUNT, popup_stack,
};
use ui::patterns::{Handler, Lead};

use crate::prelude::*;

const CENTER_WIDTH: f32 = 420.;
const POPUP_WIDTH: f32 = 360.;

fn noop() -> Handler {
    Rc::new(|_, _| {})
}

fn demo(file: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/demo")).join(file)
}

fn item(
    id: u32,
    app: &str,
    icon: Option<&str>,
    time: &str,
    summary: &str,
    body: &str,
) -> NotificationItem {
    NotificationItem {
        id,
        app_name: app.to_string().into(),
        app_icon: icon.map(|file| demo(file).into()),
        initials: app.chars().take(1).collect::<String>().into(),
        time: time.to_string().into(),
        summary: summary.to_string().into(),
        body: body.to_string().into(),
        image: None,
        actions: Vec::new(),
        critical: false,
        close_icon: IconName::Close.into(),
        on_dismiss: Some(noop()),
        on_click: Some(noop()),
    }
}

fn signal(time: &str) -> NotificationItem {
    NotificationItem {
        actions: vec![("Reply".into(), noop()), ("Mark as read".into(), noop())],
        ..item(
            1,
            "Signal",
            Some("app_signal.svg"),
            time,
            "Weekly sync",
            "Moved to Thursday 10:00. Can you share the bar mockups before the call?",
        )
    }
}

fn spotify(time: &str) -> NotificationItem {
    NotificationItem {
        image: Some(Lead::Image(demo("album_art.svg").into())),
        ..item(
            2,
            "Spotify",
            Some("app_spotify.svg"),
            time,
            "Contact",
            "Daft Punk · Random Access Memories",
        )
    }
}

fn shell_error() -> NotificationItem {
    NotificationItem {
        critical: true,
        ..item(
            3,
            "GPUi Shell",
            None,
            "14:12",
            "config.toml does not parse",
            "Line 14, column 9: expected a value. The shell keeps the last good settings until the file parses again.",
        )
    }
}

fn thunderbird(time: &str) -> NotificationItem {
    item(
        4,
        "Thunderbird",
        Some("app_thunderbird.svg"),
        time,
        "3 new messages",
        "Release notes for 0.9 · Design review moved to Friday · Your order has shipped",
    )
}

fn steam() -> NotificationItem {
    item(
        5,
        "Steam",
        Some("app_steam.svg"),
        "13:40",
        "Download complete",
        "Hollow Knight is ready to play.",
    )
}

struct CenterState {
    scroll: ScrollHandle,
    dnd: bool,
    items: fn() -> Vec<NotificationItem>,
}

impl Render for CenterState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(CENTER_WIDTH))
            .h_full()
            .child(NotificationCenterPanel {
                scroll: self.scroll.clone(),
                opacity: None,
                dnd: self.dnd,
                dnd_icon: IconName::BellOff.into(),
                on_dnd: Some(noop()),
                on_clear: Some(noop()),
                items: (self.items)(),
            })
    }
}

fn center(dnd: bool, items: fn() -> Vec<NotificationItem>, cx: &mut App) -> AnyView {
    cx.new(|_| CenterState {
        scroll: ScrollHandle::new(),
        dnd,
        items,
    })
    .into()
}

pub fn list(_: &mut Window, cx: &mut App) -> AnyView {
    center(
        false,
        || {
            vec![
                signal("14:31"),
                spotify("14:28"),
                shell_error(),
                thunderbird("13:58"),
                steam(),
            ]
        },
        cx,
    )
}

pub fn do_not_disturb(_: &mut Window, cx: &mut App) -> AnyView {
    center(true, || vec![spotify("14:28"), thunderbird("13:58")], cx)
}

pub fn empty(_: &mut Window, cx: &mut App) -> AnyView {
    center(false, Vec::new, cx)
}

struct PopupState {
    hovered: bool,
    popups: fn() -> Vec<(NotificationItem, Option<f32>)>,
}

impl Render for PopupState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = !self.hovered;
        let popups = (self.popups)();
        let peeks = if compact { PEEK_COUNT } else { 0 };
        div().w(px(POPUP_WIDTH)).h_full().child(popup_stack(
            popups.into_iter().map(|(item, expiry)| NotificationPopup {
                item,
                compact,
                expiry,
                opacity: None,
            }),
            peeks,
            None,
            cx,
        ))
    }
}

fn popups(
    hovered: bool,
    popups: fn() -> Vec<(NotificationItem, Option<f32>)>,
    cx: &mut App,
) -> AnyView {
    cx.new(|_| PopupState { hovered, popups }).into()
}

pub fn at_rest(_: &mut Window, cx: &mut App) -> AnyView {
    popups(false, || vec![(signal("14:31"), Some(0.7))], cx)
}

pub fn hovered(_: &mut Window, cx: &mut App) -> AnyView {
    popups(
        true,
        || {
            vec![
                (signal("14:31"), Some(0.62)),
                (spotify("14:31"), Some(0.45)),
                (thunderbird("14:30"), Some(0.2)),
            ]
        },
        cx,
    )
}

pub fn critical(_: &mut Window, cx: &mut App) -> AnyView {
    popups(
        false,
        || {
            vec![(
                NotificationItem {
                    critical: true,
                    ..signal("14:31")
                },
                None,
            )]
        },
        cx,
    )
}
