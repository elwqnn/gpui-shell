//! Notification popups: one window per output. At rest a pile (newest card,
//! up to two peeking edges); hovered, it fans out, shows full cards and holds
//! expiry. The window fits its content and only the cards take input.

use std::sync::Arc;

use chrono::Utc;
use futures_signals::signal::SignalExt;
use futures_util::StreamExt;
use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, DisplayId, Entity, Pixels, Point, Render,
    Size, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div,
    layer_shell::*, point, prelude::*, px, size,
};
use services::{Notification, NotificationCommand, NotificationSubscriber};
use ui::patterns::notification::{
    NotificationPopup, PEEK_COUNT, popup_leave, popup_rest_height, popup_stack, popup_window_width,
};
use ui::patterns::surface_padding;
use ui::{ActiveTheme, dimension};

use crate::config::ActiveConfig;
use crate::state::AppState;
use crate::windows::{ShellWindows, SingleWindow, WindowFit, panel_gaps};

use super::card::notification_item;
use super::config::{NotificationConfig, NotificationPopupPosition};

/// The notification center's panel ID.
pub(super) const CENTER: &str = "notification-center";

pub(crate) struct PopupWindowState {
    handle: AnyWindowHandle,
    view: Entity<NotificationPopupStack>,
}

struct NotificationPopupStack {
    subscriber: NotificationSubscriber,
    notifications: Vec<Arc<Notification>>,
    /// Popups that just went away, with their old index, until they faded out.
    leaving: Vec<(usize, Arc<Notification>)>,
    hovered: bool,
    /// Where the countdowns stand still while the popups are held.
    held_since_ms: Option<i64>,
    fit: WindowFit,
    /// Window size the input region was last set for.
    input_region_for: Option<Size<Pixels>>,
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
            input_region_for: None,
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
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(popup_leave()).await;
                this.update(cx, |this, cx| {
                    this.leaving.retain(|(_, n)| !ids.contains(&n.id));
                    cx.notify();
                })
                .ok();
            })
            .detach();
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

        popup_stack(popups, peeks, cx)
            // gpui reports a hover at the window origin on first paint, before any
            // pointer entered; only a real pointer counts, and a move fills in the enter.
            .on_hover(cx.listener(|this, hovered: &bool, window, cx| {
                this.set_hovered(*hovered && window.is_window_hovered(), cx);
            }))
            .on_mouse_move(cx.listener(|this, _event, _window, cx| {
                this.set_hovered(true, cx);
            }))
            .into_any_element()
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
        if let Some(window_size) = self.fit.requested()
            && self.input_region_for != Some(window_size)
        {
            let pad = surface_padding();
            let region = Bounds {
                origin: point(pad, pad),
                size: size(
                    (window_size.width - pad * 2.).max(px(0.)),
                    (window_size.height - pad * 2.).max(px(0.)),
                ),
            };
            window.set_input_region(Some(&[region]));
            self.input_region_for = Some(window_size);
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

fn popup_window_options(
    config: &NotificationConfig,
    display_id: Option<DisplayId>,
    cx: &App,
) -> WindowOptions {
    let margin = popup_margin(config, display_id, cx);
    WindowOptions {
        display_id,
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: Point::new(px(0.), px(0.)),
            size: Size::new(
                popup_window_width(),
                dimension(|s| s.notification_popup_height),
            ),
        })),
        app_id: Some("gpuishell-notification-popup".to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "notification-popup".to_string(),
            layer: Layer::Overlay,
            anchor: popup_anchor(config.popup_position),
            // Placed from the screen edges, past the shell's own zones, so the
            // transparent edge can reach into the bar's inset.
            exclusive_zone: Some(px(-1.)),
            margin: Some((px(margin.0), px(margin.1), px(margin.2), px(margin.3))),
            keyboard_interactivity: KeyboardInteractivity::None,
            ..Default::default()
        }),
        focus: false,
        ..Default::default()
    }
}

fn popup_anchor(position: NotificationPopupPosition) -> Anchor {
    match position {
        NotificationPopupPosition::TopLeft => Anchor::TOP | Anchor::LEFT,
        NotificationPopupPosition::TopRight => Anchor::TOP | Anchor::RIGHT,
        NotificationPopupPosition::BottomLeft => Anchor::BOTTOM | Anchor::LEFT,
        NotificationPopupPosition::BottomRight => Anchor::BOTTOM | Anchor::RIGHT,
    }
}

/// Window margins from the screen edges: the popups keep the panel gap from
/// the bar and the screen edges, plus the configured margin.
fn popup_margin(
    config: &NotificationConfig,
    display_id: Option<DisplayId>,
    cx: &App,
) -> (f32, f32, f32, f32) {
    let reserved = ShellWindows::reserved_edges(display_id, cx, true);
    let gap = panel_gaps(cx);
    let pad = surface_padding();
    let edge = |reserved: Pixels, gap: Pixels, margin: f32| {
        f32::from(reserved + gap - pad).max(0.) + margin
    };
    let top = edge(reserved.top, gap.top, config.popup_margin_top);
    let right = edge(reserved.right, gap.right, config.popup_margin_right);
    let bottom = edge(reserved.bottom, gap.bottom, config.popup_margin_bottom);
    let left = edge(reserved.left, gap.left, config.popup_margin_left);
    match config.popup_position {
        NotificationPopupPosition::TopLeft => (top, 0.0, 0.0, left),
        NotificationPopupPosition::TopRight => (top, right, 0.0, 0.0),
        NotificationPopupPosition::BottomLeft => (0.0, 0.0, bottom, left),
        NotificationPopupPosition::BottomRight => (0.0, right, bottom, 0.0),
    }
}

/// The visible area already leaves out the bar and the dock.
fn fit_margin(config: &NotificationConfig, cx: &App) -> Pixels {
    let gap = panel_gaps(cx);
    let (gap, margin) = match config.popup_position {
        NotificationPopupPosition::TopLeft | NotificationPopupPosition::TopRight => {
            (gap.top, config.popup_margin_top)
        }
        NotificationPopupPosition::BottomLeft | NotificationPopupPosition::BottomRight => {
            (gap.bottom, config.popup_margin_bottom)
        }
    };
    gap - surface_padding() + px(margin)
}

fn popup_targets(cx: &App) -> Vec<Option<DisplayId>> {
    let displays = cx.displays();
    if displays.is_empty() {
        vec![None]
    } else {
        displays
            .into_iter()
            .map(|display| Some(display.id()))
            .collect()
    }
}

fn close_popups(subscriber: &NotificationSubscriber, cx: &mut App) {
    for (_, state) in ShellWindows::take_popups(cx) {
        let _ = cx.update_window(state.handle, |_, window, _cx| {
            window.remove_window();
        });
    }
    // A window closed under the pointer never saw it leave.
    subscriber.dispatch(NotificationCommand::HoldPopups(false));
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
    let notifications = shown_popups(ShellWindows::is_panel_open(cx, CENTER), || {
        subscriber.popup_notifications(config.popup_stack_limit)
    });
    if notifications.is_empty() {
        close_popups(subscriber, cx);
        return;
    }

    let targets = popup_targets(cx);
    let mut popups = ShellWindows::take_popups(cx);

    popups.retain(|display_id, state| {
        if targets.contains(display_id) {
            true
        } else {
            let _ = cx.update_window(state.handle, |_, window, _cx| {
                window.remove_window();
            });
            false
        }
    });

    for display_id in targets {
        if let Some(existing) = popups.get(&display_id) {
            let view = existing.view.clone();
            let handle = existing.handle;
            let updated = cx
                .update_window(handle, |_, _window, cx| {
                    view.update(cx, |popup, cx| {
                        popup.set_notifications(notifications.clone(), cx);
                    });
                })
                .is_ok();
            if updated {
                continue;
            }
        }

        popups.remove(&display_id);
        let sub = subscriber.clone();
        let notifications = notifications.clone();
        ShellWindows::open_single(
            cx,
            SingleWindow::Popup(display_id),
            popup_window_options(&config, display_id, cx),
            move |window, cx| {
                let view = cx.new(|_| NotificationPopupStack::new(sub.clone(), notifications));
                let state = PopupWindowState {
                    handle: window.window_handle(),
                    view: view.clone(),
                };
                let mut popups = ShellWindows::take_popups(cx);
                popups.insert(display_id, state);
                ShellWindows::set_popups(cx, popups);
                // Catch up with what changed while it opened, once it exists.
                cx.defer(move |cx| sync_popup(&sub, cx));
                view
            },
        );
    }
    ShellWindows::set_popups(cx, popups);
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
