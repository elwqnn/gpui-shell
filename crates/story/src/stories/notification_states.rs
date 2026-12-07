use std::path::PathBuf;
use std::rc::Rc;

use gpui::div;
use ui::patterns::notification::{
    NotificationCenterPanel, NotificationItem, NotificationPopup, PEEK_COUNT, popup_rest_height,
    popup_stack, popup_window_width,
};
use ui::patterns::{Handler, Lead};

use crate::prelude::*;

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

fn center(dnd: bool, items: fn() -> Vec<NotificationItem>, cx: &mut App) -> AnyView {
    panel_story(
        |s| s.notification_center_width,
        Some(|s| s.notification_center_height),
        move |scroll| NotificationCenterPanel {
            scroll: scroll.clone(),
            dnd,
            dnd_icon: IconName::BellOff.into(),
            on_dnd: Some(noop()),
            on_clear: Some(noop()),
            items: items(),
        },
        cx,
    )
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
        // The popup window: at rest it holds one popup, fanned out it grows.
        div()
            .w(popup_window_width())
            .h_full()
            .when(compact, |window| window.max_h(popup_rest_height()))
            .child(popup_stack(
                popups.into_iter().map(|(item, expiry)| NotificationPopup {
                    item,
                    compact,
                    expiry,
                    leaving: false,
                }),
                peeks,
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

struct Toasts;

impl Render for Toasts {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap(Spacing::Large.pixels())
            .children(
                [
                    (
                        Severity::Info,
                        "Update ready",
                        "Version 0.9 installs on restart.",
                    ),
                    (Severity::Success, "Saved", "Your changes were saved."),
                    (Severity::Warning, "Battery at 15%", "Plug in soon."),
                    (
                        Severity::Error,
                        "Sync failed",
                        "Check the network and retry.",
                    ),
                ]
                .map(|(severity, title, body)| {
                    Notification::new(severity, title)
                        .description(body)
                        .on_dismiss(|_, _, _| {})
                }),
            )
            .child(div().w(popup_window_width()).child(popup_stack(
                [NotificationPopup {
                    item: signal("14:31"),
                    compact: true,
                    expiry: Some(0.7),
                    leaving: false,
                }],
                0,
                cx,
            )))
    }
}

/// A toast card per severity, then a shell popup at rest.
pub fn toast(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Toasts).into()
}
