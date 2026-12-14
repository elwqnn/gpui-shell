//! A thumbnail screen showing the popup stack in its corner, sized and
//! inset from the live config, with the notification center faint on the
//! right. Clicking a corner moves the popups there.

use gpui::{AnyElement, App, Div, div, prelude::*};
use ui::patterns::SurfaceChrome;
use ui::patterns::preview::{SCALE, captioned, legible, screen, stand_in_dot, stand_in_line, unit};
use ui::patterns::surface::surface_gap;
use ui::{Opacity, StyledExt, Surface, dimension};

use super::preview::{Zone, hit_zones, set_field};
use super::schema::ConfigPath;
use crate::notification::{NotificationConfig, NotificationPopupPosition};

/// More cards than this read as noise at thumbnail size.
const MAX_CARDS: usize = 3;

pub fn notification_preview(path: &ConfigPath<NotificationConfig>, cx: &App) -> AnyElement {
    let config = path.read(cx).clone();
    let position = config.popup_position;

    let mut screen = screen(cx).child(center_panel(cx));
    let popup_width = dimension(|s| s.toast_width).as_f32();
    let popup_height = dimension(|s| s.notification_popup_height).as_f32();

    let card_width = legible(popup_width, 24., 100.);
    let card_height = legible(
        dimension(|s| s.notification_popup_rest_height).as_f32(),
        6.,
        20.,
    );
    let stack_height = legible(popup_height, 10., 110.);
    // As many cards as the stack height holds, within the stack limit.
    let card_gap = surface_gap() * SCALE;
    let fits = ((stack_height + card_gap) / (card_height + card_gap)).floor() as usize;
    let cards = fits
        .clamp(1, MAX_CARDS)
        .min(config.popup_stack_limit.max(1));
    let card = || {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(unit() * 2.)
            .px(unit() * 3.)
            .w(card_width)
            .h(card_height)
            .map(|card| {
                SurfaceChrome::shell(Surface::Notification, cx)
                    .scale(SCALE)
                    .paint(card)
                    .ui_font()
            })
            .child(stand_in_dot(unit() * 3., cx))
            .child(stand_in_line(card_width * 0.5, cx))
    };
    // Only the margins on the anchored sides apply, as in the real window.
    let margin = |value: f32| legible(value, 0., 40.);
    let top = margin(config.popup_margin_top);
    let right = margin(config.popup_margin_right);
    let bottom = margin(config.popup_margin_bottom);
    let left = margin(config.popup_margin_left);
    let stack = div()
        .absolute()
        .flex()
        .flex_col()
        .gap(card_gap)
        .map(|stack| match position {
            NotificationPopupPosition::TopLeft => stack.top(top).left(left),
            NotificationPopupPosition::TopRight => stack.top(top).right(right),
            NotificationPopupPosition::BottomLeft => stack.bottom(bottom).left(left),
            NotificationPopupPosition::BottomRight => stack.bottom(bottom).right(right),
        })
        .children((0..cards).map(|_| card()));
    screen = screen.child(stack);

    let setter = path.clone();
    screen = hit_zones(
        screen,
        "notification-preview",
        position,
        corner_zone,
        move |position, cx| {
            set_field(
                &setter,
                "popup_position",
                position,
                |config, p| config.popup_position = p,
                cx,
            );
        },
        cx,
    );

    captioned(
        screen,
        format!("{} · {:.0} × {:.0} px", position, popup_width, popup_height),
    )
}

fn corner_zone(position: NotificationPopupPosition) -> Zone {
    match position {
        NotificationPopupPosition::TopLeft => Zone::TopLeft,
        NotificationPopupPosition::TopRight => Zone::TopRight,
        NotificationPopupPosition::BottomLeft => Zone::BottomLeft,
        NotificationPopupPosition::BottomRight => Zone::BottomRight,
    }
}

/// The notification center, faint so the popups stay the subject.
fn center_panel(cx: &App) -> Div {
    SurfaceChrome::shell(Surface::Panel, cx)
        .scale(SCALE)
        .paint(div())
        .ui_font()
        .opacity(Opacity::Soft.value())
        .absolute()
        .top(unit() * 2.)
        .right(unit() * 2.)
        .w(legible(
            dimension(|s| s.notification_center_width).as_f32(),
            30.,
            110.,
        ))
        .h(legible(
            dimension(|s| s.notification_center_height).as_f32(),
            40.,
            116.,
        ))
}
