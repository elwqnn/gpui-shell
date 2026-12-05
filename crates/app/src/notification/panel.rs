use std::rc::Rc;

use gpui::{Context, IntoElement, Render, ScrollHandle, Window};
use services::{NotificationCommand, NotificationData, NotificationSubscriber};
use ui::patterns::notification::NotificationCenterPanel;

use crate::config::{ActiveConfig, Config};
use crate::state::watch;
use crate::windows::ShellWindows;

use super::card::notification_item;

pub(super) struct NotificationCenter {
    subscriber: NotificationSubscriber,
    data: NotificationData,
    scroll_handle: ScrollHandle,
}

impl NotificationCenter {
    pub(super) fn new(subscriber: NotificationSubscriber, cx: &mut Context<Self>) -> Self {
        let data = subscriber.get();
        watch(cx, subscriber.subscribe(), |this, data, cx| {
            this.data = data;
            cx.notify();
        });

        Self {
            subscriber,
            data,
            scroll_handle: ScrollHandle::new(),
        }
    }
}

impl Render for NotificationCenter {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity_id();
        let dnd = self.data.dnd;
        let send = |command: NotificationCommand| -> ui::patterns::Handler {
            let subscriber = self.subscriber.clone();
            Rc::new(move |_, _| subscriber.dispatch(command.clone()))
        };
        let items = self
            .data
            .notifications
            .iter()
            .map(|notification| {
                let mut item = notification_item(notification, false, &self.subscriber, owner, cx);
                item.on_click = item.on_click.map(|activate| -> ui::patterns::Handler {
                    Rc::new(move |window, cx| {
                        activate(window, cx);
                        // Out of the way of the window it focused.
                        ShellWindows::close_panel(cx);
                    })
                });
                item
            })
            .collect();

        NotificationCenterPanel {
            scroll: self.scroll_handle.clone(),
            opacity: Config::global(cx).panels.opacity,
            dnd,
            dnd_icon: cx.config().notification.icons.dnd(),
            on_dnd: Some(send(NotificationCommand::SetDnd(!dnd))),
            on_clear: Some(send(NotificationCommand::DismissAll)),
            items,
        }
    }
}
