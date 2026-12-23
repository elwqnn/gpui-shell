//! Notification popups: one window per output. At rest a pile (newest card,
//! up to two peeking edges); hovered, it fans out, shows full cards and holds
//! expiry. The window fits its content and only the cards take input.

use std::sync::Arc;

use futures_signals::signal::SignalExt;
use futures_util::StreamExt;
use gpui::{
    AnyElement, App, Bounds, Context, DisplayId, Global, Pixels, Render, Size, Window, div,
    layer_shell::Anchor, point, prelude::*, px, size,
};
use services::{Latest, Notification, NotificationCommand, NotificationSubscriber};
use ui::motion::Transition;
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
    /// Where the window opened.
    placement: Placement,
    hovered: bool,
    fit: WindowFit,
    input_region: InputRegion,
}

impl NotificationPopupStack {
    fn new(
        subscriber: NotificationSubscriber,
        notifications: Vec<Arc<Notification>>,
        placement: Placement,
        cx: &mut Context<Self>,
    ) -> Self {
        // A window closed under the pointer, by us or with its output, never sees it leave.
        cx.on_release(|this, _| {
            if this.hovered {
                this.subscriber
                    .dispatch(NotificationCommand::HoldPopups(false));
            }
        })
        .detach();

        Self {
            subscriber,
            notifications,
            leaving: Vec::new(),
            placement,
            hovered: false,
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
        if !gone.is_empty() && Transition::Fade.runs(cx) {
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
        // Fanned, or the last one, a leaving card keeps its place; at rest only the top one
        // shows, over its successor.
        let over = !fanned && !self.notifications.is_empty();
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
                leaving,
                over,
            })
            .collect();

        track_pointer(popup_stack(popups, peeks, cx), cx, Self::set_hovered).into_any_element()
    }
}

impl Render for NotificationPopupStack {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        window.set_rem_size(cx.theme().font_size());
        let config = cx.config().notification.clone();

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

/// The newest sync owns the close of the faded popups. Not a static, which
/// parallel tests would share.
#[derive(Default)]
struct Leave(Latest);

impl Global for Leave {}

/// Fade the last popup out, then close its windows.
fn leave(cx: &mut App) {
    let kind = SurfaceKind::POPUP;
    for display_id in ShellWindows::targets(cx, kind.displays) {
        if let Some(popup) = ShellWindows::single::<NotificationPopupStack>(cx, kind, display_id) {
            let _ = popup.update(cx, |popup, _, cx| popup.set_notifications(Vec::new(), cx));
        }
    }
    let latest = cx.default_global::<Leave>().0.clone();
    let faded = cx.background_executor().timer(popup_leave());
    crate::task::spawn_latest(cx, &latest, faded, move |(), cx| {
        ShellWindows::close_singles(cx, kind, &[]);
    });
}

fn sync_popup(subscriber: &NotificationSubscriber, cx: &mut App) {
    let config = cx.config().notification.clone();
    let center_open = ShellWindows::active_panel(cx) == Some(PanelId::NotificationCenter);
    let notifications = shown_popups(center_open, || {
        subscriber.popup_notifications(config.popup_stack_limit)
    });
    let kind = SurfaceKind::POPUP;
    if notifications.is_empty() {
        if center_open || !Transition::Fade.runs(cx) {
            ShellWindows::close_singles(cx, kind, &[]);
        } else {
            leave(cx);
        }
        return;
    }
    cx.default_global::<Leave>().0.begin();

    let targets: Vec<_> = ShellWindows::targets(cx, kind.displays)
        .into_iter()
        .map(|display_id| (display_id, popup_placement(&config, display_id, cx)))
        .collect();
    // gpui cannot move an open layer surface, so a popup placed elsewhere now opens again.
    let keep: Vec<_> = targets
        .iter()
        .filter(|(display_id, placement)| {
            ShellWindows::single::<NotificationPopupStack>(cx, kind, *display_id)
                .and_then(|popup| popup.read(cx).ok())
                .is_some_and(|popup| popup.placement == *placement)
        })
        .map(|(display_id, _)| *display_id)
        .collect();
    ShellWindows::close_singles(cx, kind, &keep);
    for (display_id, placement) in targets {
        let sub = subscriber.clone();
        let shown = notifications.clone();
        ShellWindows::update_or_open(
            cx,
            kind,
            display_id,
            |_| placement,
            |popup: &mut NotificationPopupStack, cx| {
                popup.set_notifications(notifications.clone(), cx);
            },
            move |_, cx| {
                let view =
                    cx.new(|cx| NotificationPopupStack::new(sub.clone(), shown, placement, cx));
                // Catch up with what changed while it opened, once it exists.
                cx.defer(move |cx| sync_popup(&sub, cx));
                view
            },
        );
    }
}

/// Show the popups on the outputs and at the margins of now.
pub fn reopen(cx: &mut App) {
    let subscriber = AppState::notification(cx).clone();
    sync_popup(&subscriber, cx);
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
    use crate::config::Config;
    use crate::windows::tests::init;
    use gpui::{TestAppContext, WindowHandle};
    use services::LocalSlot;

    #[test]
    fn popups_hide_while_the_center_is_open() {
        let popups = || vec![Arc::new(Notification::default())];
        assert!(shown_popups(true, popups).is_empty());
        assert_eq!(shown_popups(false, popups).len(), 1);
    }

    fn sync(subscriber: &NotificationSubscriber, cx: &mut TestAppContext) {
        cx.update(|cx| sync_popup(subscriber, cx));
        cx.run_until_parked();
    }

    fn open(cx: &mut TestAppContext) -> Option<WindowHandle<NotificationPopupStack>> {
        cx.update(|cx| {
            let targets = ShellWindows::targets(cx, SurfaceKind::POPUP.displays);
            ShellWindows::single(cx, SurfaceKind::POPUP, targets[0])
        })
    }

    fn widen_margins(cx: &mut App) {
        let mut config = Config::global(cx).clone();
        config.notification.popup_margin_top += 1.;
        config.notification.popup_margin_bottom += 1.;
        cx.set_global(config);
    }

    #[gpui::test]
    fn the_last_popup_fades_out_and_a_new_one_keeps_the_window(cx: &mut TestAppContext) {
        init(cx);
        let subscriber = NotificationSubscriber::new();
        let post = || subscriber.post_local(LocalSlot::ConfigError, "Broken".into(), String::new());
        let clear = || subscriber.clear_local(LocalSlot::ConfigError);
        let wait = |cx: &mut TestAppContext| {
            cx.executor().advance_clock(popup_leave());
            cx.run_until_parked();
        };

        post();
        sync(&subscriber, cx);
        let window = open(cx);
        assert!(window.is_some());

        clear();
        sync(&subscriber, cx);
        assert_eq!(open(cx), window, "it stays for the fade");
        post();
        sync(&subscriber, cx);
        wait(cx);
        assert_eq!(open(cx), window, "a new popup keeps it");

        clear();
        sync(&subscriber, cx);
        wait(cx);
        assert_eq!(open(cx), None);
    }

    #[gpui::test]
    fn an_open_popup_follows_its_margin(cx: &mut TestAppContext) {
        init(cx);
        let subscriber = NotificationSubscriber::new();
        subscriber.post_local(LocalSlot::ConfigError, "Broken".into(), String::new());
        sync(&subscriber, cx);
        let window = open(cx);
        assert!(window.is_some());

        sync(&subscriber, cx);
        assert_eq!(open(cx), window, "nothing moved");

        cx.update(widen_margins);
        sync(&subscriber, cx);
        let moved = open(cx);
        assert!(moved.is_some() && moved != window);
    }

    #[gpui::test]
    fn a_margin_that_changes_while_the_popup_opens_does_not_lose_it(cx: &mut TestAppContext) {
        init(cx);
        let subscriber = NotificationSubscriber::new();
        subscriber.post_local(LocalSlot::ConfigError, "Broken".into(), String::new());
        cx.update(|cx| sync_popup(&subscriber, cx));
        cx.update(widen_margins);
        cx.run_until_parked();

        let popup = open(cx).expect("a popup is open");
        assert_eq!(cx.windows(), [popup.into()]);
        cx.update(|cx| {
            let display_id = ShellWindows::targets(cx, SurfaceKind::POPUP.displays)[0];
            let config = cx.config().notification.clone();
            let placement = popup_placement(&config, display_id, cx);
            assert!(popup.read(cx).unwrap().placement == placement);
        });
    }
}
