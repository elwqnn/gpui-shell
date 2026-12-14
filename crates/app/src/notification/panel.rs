use gpui::{Context, IntoElement, Render, ScrollHandle, Window};
use services::{NotificationCommand, NotificationData, NotificationSubscriber};
use ui::patterns::notification::NotificationCenterPanel;

use crate::config::ActiveConfig;
use crate::state::{AppState, Command, Watched};

use super::card::notification_item;

pub(super) struct NotificationCenter {
    subscriber: NotificationSubscriber,
    data: Watched<NotificationData>,
    scroll_handle: ScrollHandle,
}

impl NotificationCenter {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            subscriber: AppState::notification(cx).clone(),
            data: Watched::new(cx, AppState::notification, |this| &mut this.data),
            scroll_handle: ScrollHandle::new(),
        }
    }
}

impl Render for NotificationCenter {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity_id();
        let dnd = self.data.dnd;
        let items = self
            .data
            .notifications
            .iter()
            .map(|notification| notification_item(notification, true, &self.subscriber, owner, cx))
            .collect();

        NotificationCenterPanel {
            scroll: self.scroll_handle.clone(),
            dnd,
            dnd_icon: cx.config().notification.icons.dnd(),
            on_dnd: Some(self.subscriber.command(NotificationCommand::SetDnd(!dnd))),
            on_clear: Some(self.subscriber.command(NotificationCommand::DismissAll)),
            items,
        }
    }
}
