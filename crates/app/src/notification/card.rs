//! Maps a notification to the shared card data.

use std::rc::Rc;

use gpui::{App, EntityId};
use services::{CompositorCommand, Notification, NotificationCommand, NotificationSubscriber};
use ui::patterns::notification::NotificationItem;
use ui::patterns::{Handler, Lead};
use ui::thumbnail;

use crate::config::ActiveConfig;
use crate::state::AppState;
use crate::windows::ShellWindows;

/// A click on a card with a default action. Wayland apps can't raise their
/// own window without an activation token, so the compositor focuses it.
fn activate_notification(notification: &Notification, cx: &mut App) {
    let compositor = AppState::compositor(cx);
    if let Some(window) = compositor
        .get()
        .app_window(notification.sender_pid, &notification.app_ids())
    {
        compositor.dispatch(CompositorCommand::FocusWindow(window.id.clone()));
    }
    AppState::notification(cx).dispatch(NotificationCommand::Activate(notification.id));
}

pub(super) fn send(subscriber: &NotificationSubscriber, command: NotificationCommand) -> Handler {
    let subscriber = subscriber.clone();
    Rc::new(move |_, _| subscriber.dispatch(command.clone()))
}

/// `in_panel` closes the center after a click, out of the way of the window it focused.
pub(super) fn notification_item(
    notification: &Notification,
    in_panel: bool,
    subscriber: &NotificationSubscriber,
    owner: EntityId,
    cx: &App,
) -> NotificationItem {
    let id = notification.id;
    let image = notification.image_path.clone().map(|path| {
        if thumbnail::is_thumbnailable(&path) {
            Lead::Thumbnail {
                path,
                mtime: None,
                owner,
            }
        } else {
            Lead::Image(path.into())
        }
    });
    let clicked = notification.clone();

    NotificationItem {
        id,
        app_name: notification.app_name.clone().into(),
        app_icon: notification.app_icon_path.clone().map(Into::into),
        initials: icon_fallback(&notification.app_name, &notification.app_icon).into(),
        time: format_notification_time(notification.timestamp_ms).into(),
        summary: notification.summary.clone().into(),
        body: notification.body.clone().into(),
        image,
        actions: notification
            .actions
            .iter()
            .map(|(key, label)| {
                (
                    label.clone().into(),
                    send(
                        subscriber,
                        NotificationCommand::InvokeAction(id, key.clone()),
                    ),
                )
            })
            .collect(),
        level: crate::status::urgency(notification.urgency),
        close_icon: cx.config().notification.icons.close(),
        on_dismiss: Some(send(subscriber, NotificationCommand::Dismiss(id))),
        on_click: notification.has_default_action().then(|| -> Handler {
            Rc::new(move |_, cx| {
                activate_notification(&clicked, cx);
                if in_panel {
                    ShellWindows::close_panel(cx);
                }
            })
        }),
    }
}

fn icon_fallback(app_name: &str, app_icon_name: &str) -> String {
    if !app_icon_name.is_empty() {
        return app_icon_name.chars().take(2).collect();
    }
    app_name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

fn format_notification_time(timestamp_ms: i64) -> String {
    use chrono::{Local, TimeZone, Timelike};

    Local
        .timestamp_millis_opt(timestamp_ms)
        .single()
        .map(|dt| ui::format::clock(dt.hour(), dt.minute()))
        .unwrap_or_default()
}
