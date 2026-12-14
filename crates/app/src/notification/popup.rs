//! Notification popups: one window per output. At rest a pile (newest card,
//! up to two peeking edges); hovered, it fans out, shows full cards and holds
//! expiry. The window fits its content and only the cards take input.

use std::sync::Arc;

use chrono::Utc;
use futures_signals::signal::SignalExt;
use futures_util::StreamExt;
use gpui::{
    AnyElement, App, Bounds, Context, DisplayId, Pixels, Render, Size, Window, div,
    layer_shell::Anchor, point, prelude::*, px, size,
};
use services::{Notification, NotificationCommand, NotificationSubscriber};
use ui::patterns::notification::{
    NotificationPopup, PEEK_COUNT, popup_leave, popup_rest_height, popup_stack, popup_window_width,
};
use ui::patterns::{BarEdge, surface_padding};
use ui::{ActiveTheme, dimension};

use crate::config::ActiveConfig;
use crate::dock::config::DockAlign;
use crate::state::AppState;
use crate::windows::{
    InputRegion, PanelId, Placement, ShellWindows, SurfaceKind, WindowFit, edge_anchor, panel_gaps,
    track_pointer,
};

use super::card::notification_item;
use super::config::{NotificationConfig, NotificationPopupPosition};

struct NotificationPopupStack {
    subscriber: NotificationSubscriber,
    notifications: Vec<Arc<Notification>>,
    /// Popups that just went away, with their old index, until they faded out.
    leaving: Vec<(usize, Arc<Notification>)>,
    hovered: bool,
    /// Where the countdowns stand still while the popups are held.
    held_since_ms: Option<i64>,
    fit: WindowFit,
    input_region: InputRegion,
}

impl NotificationPopupStack {
    fn new(subscriber: NotificationSubscriber, notifications: Vec<Arc<Notification>>) -> Self {
        Self {
            subscriber,
            notifications,
            leaving: Vec::new(),
            hovered: false,
            held_since_ms: None,
            fit: WindowFit::default(),
            input_region: InputRegion::default(),
        }
    }

    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.hovered == hovered {
            return;
        }
        self.hovered = hovered;
        self.subscriber
            .dispatch(NotificationCommand::HoldPopups(hovered));
        cx.notify();
    }

    fn set_notifications(&mut self, next: Vec<Arc<Notification>>, cx: &mut Context<Self>) {
        let kept = |n: &Arc<Notification>| next.iter().any(|m| m.id == n.id);
        self.leaving.retain(|(_, n)| !kept(n));
        let gone: Vec<_> = self
            .notifications
            .iter()
            .enumerate()
            .filter(|(_, n)| !kept(n))
            .map(|(ix, n)| (ix, n.clone()))
            .collect();
        self.notifications = next;
        if !gone.is_empty() && ui::motion::Transition::Fade.runs(cx) {
            let ids: Vec<u32> = gone.iter().map(|(_, n)| n.id).collect();
            self.leaving.extend(gone);
            crate::task::after(cx, popup_leave(), move |this, cx| {
                this.leaving.retain(|(_, n)| !ids.contains(&n.id));
                cx.notify();
            });
        }
        cx.notify();
    }

    /// At rest the newest popup, compact, over up to two peeks; hovered,
    /// every popup in full.
    fn build_stack(&self, cx: &mut Context<Self>) -> AnyElement {
        let fanned = self.hovered;
        let shown = if fanned {
            self.notifications.len()
        } else {
            self.notifications.len().min(1)
        };
        let peeks = if fanned {
            0
        } else {
            self.notifications.len().saturating_sub(1).min(PEEK_COUNT)
        };
        let owner = cx.entity_id();
        let mut cards: Vec<_> = self.notifications[..shown]
            .iter()
            .map(|notification| (notification, false))
            .collect();
        // Fanned, a leaving card keeps its place; at rest only the top one shows, over its successor.
        for (ix, notification) in &self.leaving {
            if fanned {
                cards.insert((*ix).min(cards.len()), (notification, true));
            } else if *ix == 0 {
                cards.push((notification, true));
            }
        }
        let popups: Vec<_> = cards
            .into_iter()
            .map(|(notification, leaving)| NotificationPopup {
                item: notification_item(notification, false, &self.subscriber, owner, cx),
                compact: !fanned,
                expiry: (!leaving)
                    .then(|| expiry_fraction(notification, self.held_since_ms))
                    .flatten(),
                leaving,
            })
            .collect();

        track_pointer(popup_stack(popups, peeks, cx), cx, Self::set_hovered).into_any_element()
    }
}

impl Render for NotificationPopupStack {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        window.set_rem_size(cx.theme().font_size());
        let config = cx.config().notification.clone();
        self.held_since_ms = self.subscriber.popups_held_since_ms();

        // The expiry tracks move every frame while something counts down.
        let counting = self.held_since_ms.is_none()
            && self
                .notifications
                .iter()
                .any(|notification| notification.expires_at_ms.is_some());
        if counting {
            window.request_animation_frame();
        }

        let measure = self.build_stack(cx);
        // Fanned out, every popup shows in full, bounded only by the screen.
        let max_height = if self.hovered {
            px(f32::INFINITY)
        } else {
            popup_rest_height()
        };
        let margin = fit_margin(&config, cx);
        let paint = self.fit.fit_height(
            window,
            cx,
            measure,
            popup_window_width(),
            max_height,
            margin,
        );

        // Clicks outside the popups pass through to the desktop.
        if let Some(window_size) = self.fit.requested() {
            let pad = surface_padding();
            let region = Bounds {
                origin: point(pad, pad),
                size: size(
                    (window_size.width - pad * 2.).max(px(0.)),
                    (window_size.height - pad * 2.).max(px(0.)),
                ),
            };
            self.input_region.set(window, vec![region]);
        }

        div()
            .id("notification-popup-window")
            .size_full()
            .when(paint, |el| el.child(self.build_stack(cx)))
    }
}

/// How much of the popup's time is left, frozen while the popups are held.
/// A card under the top one has not started yet.
fn expiry_fraction(notification: &Notification, held_since_ms: Option<i64>) -> Option<f32> {
    if notification.timeout_ms <= 0 {
        return None;
    }
    let Some(expires_at) = notification.expires_at_ms else {
        return Some(1.0);
    };
    let now = held_since_ms.unwrap_or_else(|| Utc::now().timestamp_millis());
    let remaining = (expires_at - now).max(0) as f32;
    Some((remaining / notification.timeout_ms as f32).clamp(0.0, 1.0))
}

/// The edge the popups sit on, and their end of it.
fn popup_corner(position: NotificationPopupPosition) -> (BarEdge, DockAlign) {
    match position {
        NotificationPopupPosition::TopLeft => (BarEdge::Top, DockAlign::Start),
        NotificationPopupPosition::TopRight => (BarEdge::Top, DockAlign::End),
        NotificationPopupPosition::BottomLeft => (BarEdge::Bottom, DockAlign::Start),
        NotificationPopupPosition::BottomRight => (BarEdge::Bottom, DockAlign::End),
    }
}

/// In the configured corner, keeping the panel gap from the bar and the
/// screen edges, plus the configured margin.
fn popup_placement(
    config: &NotificationConfig,
    display_id: Option<DisplayId>,
    cx: &App,
) -> Placement {
    let (edge, along) = popup_corner(config.popup_position);
    let anchor = edge_anchor(edge, Some(along));
    let reserved = ShellWindows::reserved_edges(display_id, cx, true);
    let gap = panel_gaps(cx);
    let pad = surface_padding();
    let side = |held: Anchor, reserved: Pixels, gap: Pixels, margin: f32| {
        if anchor.contains(held) {
            (reserved + gap - pad).max(px(0.)) + px(margin)
        } else {
            px(0.)
        }
    };
    Placement {
        size: Size::new(
            popup_window_width(),
            dimension(|s| s.notification_popup_height),
        ),
        anchor,
        margin: Some((
            side(Anchor::TOP, reserved.top, gap.top, config.popup_margin_top),
            side(
                Anchor::RIGHT,
                reserved.right,
                gap.right,
                config.popup_margin_right,
            ),
            side(
                Anchor::BOTTOM,
                reserved.bottom,
                gap.bottom,
                config.popup_margin_bottom,
            ),
            side(
                Anchor::LEFT,
                reserved.left,
                gap.left,
                config.popup_margin_left,
            ),
        )),
        // Placed from the screen edges, past the shell's own zones, so the
        // transparent edge can reach into the bar's inset.
        exclusive_zone: Some(px(-1.)),
    }
}

/// The visible area already leaves out the bar and the dock.
fn fit_margin(config: &NotificationConfig, cx: &App) -> Pixels {
    let gap = panel_gaps(cx);
    let (gap, margin) = match popup_corner(config.popup_position).0 {
        BarEdge::Bottom => (gap.bottom, config.popup_margin_bottom),
        _ => (gap.top, config.popup_margin_top),
    };
    gap - surface_padding() + px(margin)
}

/// No popups while the notification center shows the same list.
fn shown_popups(
    center_open: bool,
    popups: impl FnOnce() -> Vec<Arc<Notification>>,
) -> Vec<Arc<Notification>> {
    if center_open { Vec::new() } else { popups() }
}

fn sync_popup(subscriber: &NotificationSubscriber, cx: &mut App) {
    let config = cx.config().notification.clone();
    let center_open = ShellWindows::active_panel(cx) == Some(PanelId::NotificationCenter);
    let notifications = shown_popups(center_open, || {
        subscriber.popup_notifications(config.popup_stack_limit)
    });
    let kind = SurfaceKind::POPUP;
    if notifications.is_empty() {
        ShellWindows::close_singles(cx, kind, &[]);
        // A window closed under the pointer never saw it leave.
        subscriber.dispatch(NotificationCommand::HoldPopups(false));
        return;
    }

    let targets = ShellWindows::targets(cx, kind.displays);
    ShellWindows::close_singles(cx, kind, &targets);
    for display_id in targets {
        let sub = subscriber.clone();
        let shown = notifications.clone();
        ShellWindows::update_or_open(
            cx,
            kind,
            display_id,
            |cx| popup_placement(&config, display_id, cx),
            |popup: &mut NotificationPopupStack, cx| {
                popup.set_notifications(notifications.clone(), cx);
            },
            move |_, cx| {
                let view = cx.new(|_| NotificationPopupStack::new(sub.clone(), shown));
                // Catch up with what changed while it opened, once it exists.
                cx.defer(move |cx| sync_popup(&sub, cx));
                view
            },
        );
    }
}

pub fn init(cx: &mut App) {
    let subscriber = AppState::notification(cx).clone();
    cx.spawn({
        let mut signal = subscriber.subscribe().to_stream();
        let service = subscriber.clone();
        async move |cx| {
            while signal.next().await.is_some() {
                cx.update(|cx| sync_popup(&service, cx));
            }
        }
    })
    .detach();
    let mut panel_open = ShellWindows::panel_open_signal(cx).to_stream();
    cx.spawn(async move |cx| {
        while panel_open.next().await.is_some() {
            cx.update(|cx| sync_popup(&subscriber, cx));
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popups_hide_while_the_center_is_open() {
        let popups = || vec![Arc::new(Notification::default())];
        assert!(shown_popups(true, popups).is_empty());
        assert_eq!(shown_popups(false, popups).len(), 1);
    }
}
