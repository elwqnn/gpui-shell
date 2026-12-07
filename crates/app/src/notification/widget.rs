//! The bell in the bar: unread count, do-not-disturb state, and the
//! notification center behind a click.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Pixels, Point, Window, canvas, prelude::*,
};
use services::{NotificationCommand, NotificationData, NotificationSubscriber};
use ui::patterns::IslandEnds;
use ui::patterns::bar::parts;
use ui::{ButtonCommon, ButtonLike, ButtonStyle, Clickable, IconName};

use crate::bar::modules::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed};
use crate::config::{ActiveConfig, Config};
use crate::state::{AppState, watch};
use crate::windows::{PanelConfig, PanelSize, ShellWindows, panel_placement_under};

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
    data: NotificationData,
    /// Times the unread count went up; each one pops the count.
    pops: usize,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl NotificationWidget {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let subscriber = AppState::notification(cx).clone();
        let data = subscriber.get();

        watch(cx, subscriber.subscribe(), |this, data, cx| {
            if data.unread_count > this.data.unread_count {
                this.pops += 1;
            }
            this.data = data;
            cx.notify();
        });

        Self {
            subscriber,
            data,
            pops: 0,
            bounds: Rc::default(),
        }
    }

    fn toggle_center(&self, at: Point<Pixels>, window: &Window, cx: &mut App) {
        let config = Config::global(cx);
        let size = PanelSize::fit_height(|| {
            gpui::size(
                ui::dimension(|s| s.notification_center_width),
                ui::dimension(|s| s.notification_center_height),
            )
        });
        // The chip ends of the island lie past the widget.
        let island = self
            .bounds
            .get()
            .map(|bounds| bounds.dilate(IslandEnds::CHIP.get(false).1));
        let (anchor, margin) =
            panel_placement_under(config.bar.position, at, island, window, cx, size.initial());
        let subscriber = self.subscriber.clone();
        subscriber.dispatch(NotificationCommand::MarkAllRead);

        let panel_config = PanelConfig {
            size,
            anchor,
            margin,
            namespace: "notification-center".to_string(),
        };

        ShellWindows::toggle_panel(cx, window, super::popup::CENTER, panel_config, move |cx| {
            NotificationCenter::new(subscriber, cx)
        });
    }

    fn render(&self, ctx: &BarCtx, cx: &mut Context<Self>) -> AnyElement {
        let config = &cx.config().notification;
        let icon = if self.data.dnd {
            config.icons.bell_off()
        } else {
            config.icons.bell()
        };
        ButtonLike::new("notification-widget")
            .style(ButtonStyle::Transparent)
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                this.toggle_center(event.position(), window, cx)
            }))
            .child(parts::bell(ctx, icon, self.data.unread_count, self.pops))
            .child({
                let bounds = self.bounds.clone();
                canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .size_full()
            })
            .into_any_element()
    }
}

impl BarWidget for NotificationWidget {
    fn is_interactive(&self) -> bool {
        true
    }

    fn ends(&self) -> IslandEnds {
        IslandEnds::CHIP
    }

    fn is_chip(&self) -> bool {
        true
    }

    fn render_vertical(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, cx)
    }

    fn render_horizontal(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, cx)
    }
}
