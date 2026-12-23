//! The bell in the bar: unread count, do-not-disturb state, and the
//! notification center behind a click.

use gpui::{AnyElement, App, Bounds, ClickEvent, Context, Pixels, Point, Window, prelude::*};
use services::{NotificationCommand, NotificationData, NotificationSubscriber};
use ui::patterns::bar::parts;
use ui::patterns::{Chrome, IslandEnds};
use ui::{ButtonCommon, IconName};

use crate::bar::modules::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed};
use crate::config::ActiveConfig;
use crate::state::{AppState, Watched};
use crate::windows::{PanelAnchor, PanelId, ShellWindows};

use super::panel::NotificationCenter;

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "Notifications",
            aliases: &["Notification"],
            label: "Notifications",
            description: "Unread count and the notification center.",
            icon: IconName::Bell,
        },
        |cx| boxed(cx, NotificationWidget::new),
    )
}

/// Notification widget for the bar.
pub struct NotificationWidget {
    subscriber: NotificationSubscriber,
    data: Watched<NotificationData>,
    /// Times the unread count went up; each one pops the count.
    pops: usize,
    bounds: ui::BoundsSlot,
}

impl NotificationWidget {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            subscriber: AppState::notification(cx).clone(),
            data: Watched::new_with(
                cx,
                AppState::notification,
                |this| &mut this.data,
                |this, previous, _| {
                    if this.data.unread_count > previous.unread_count {
                        this.pops += 1;
                    }
                },
            ),
            pops: 0,
            bounds: Default::default(),
        }
    }

    fn toggle_center(&self, at: Point<Pixels>, window: &Window, cx: &mut App) {
        let anchor = self.bounds.get().map_or(PanelAnchor::Click(at), anchor);
        self.subscriber.dispatch(NotificationCommand::MarkAllRead);
        ShellWindows::toggle_panel(
            cx,
            window,
            PanelId::NotificationCenter,
            anchor,
            ui::patterns::notification::center_size,
            NotificationCenter::new,
        );
    }
}

/// The chip ends of the island lie past the widget.
fn anchor(widget: Bounds<Pixels>) -> PanelAnchor {
    PanelAnchor::Island(widget.dilate(IslandEnds::CHIP.get(false).1))
}

/// Toggle the center from outside the bar (`gpuishell --toggle`).
pub fn toggle_center(cx: &mut App) {
    ShellWindows::toggle_panel_from_bar(
        cx,
        PanelId::NotificationCenter,
        ui::patterns::notification::center_size,
        NotificationCenter::new,
    );
}

impl BarWidget for NotificationWidget {
    fn render(&mut self, ctx: &BarCtx, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        ShellWindows::anchor_panel(
            cx,
            window,
            PanelId::NotificationCenter,
            &self.bounds,
            anchor,
        );
        let config = &cx.config().notification;
        let icon = if self.data.dnd {
            config.icons.bell_off()
        } else {
            config.icons.bell()
        };
        crate::bar::modules::style::button(
            "notification-widget",
            cx.listener(|this, event: &ClickEvent, window, cx| {
                this.toggle_center(event.position(), window, cx)
            }),
        )
        .aria_label("Notifications")
        .child(parts::bell(ctx, icon, self.data.unread_count, self.pops))
        .child(ui::bounds_of(&self.bounds))
        .into_any_element()
    }

    fn chrome(&self) -> Chrome {
        Chrome::BELL
    }
}
