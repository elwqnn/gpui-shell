use std::time::{Duration, Instant};

use gpui::{
    AnimationExt as _, AnyElement, App, Corners, Div, Edges, ImageSource, IntoElement,
    ParentElement, Pixels, RenderOnce, Role, ScrollHandle, SharedString, Stateful, Window, div,
    prelude::*, px, size,
};

use super::launcher::{Lead, render_picture};
use super::surface::{SurfaceChrome, artwork, card, on_click, panel_part, panel_since};
use super::{PanelSurface, panel_scrollbar, surface_gap, surface_padding};
use crate::components::focus::{self, FocusScroll};
use crate::traits::Handler;
use crate::{
    ActiveTheme, Avatar, AvatarSize, Button, ButtonCommon, ButtonSize, ButtonStyle, Clickable,
    Color, EmptyState, IconButton, IconSource, Label, LabelCommon, Level, PanelHeader, Radius,
    Spacing, StyledExt, Surface, TextRole, Toggleable, dimension, h_flex, motion, tooltip_above,
    v_flex,
};

const PEEK_RADIUS: Radius = Radius::Large;
pub const PEEK_COUNT: usize = 2;

pub struct NotificationItem {
    pub id: u32,
    pub app_name: SharedString,
    pub app_icon: Option<ImageSource>,
    pub initials: SharedString,
    pub time: SharedString,
    pub summary: SharedString,
    pub body: SharedString,
    pub image: Option<Lead>,
    pub actions: Vec<(SharedString, Handler)>,
    pub level: Level,
    pub close_icon: IconSource,
    pub on_dismiss: Option<Handler>,
    pub on_click: Option<Handler>,
}

fn body(item: NotificationItem, compact: bool, window: &mut Window, cx: &mut App) -> Div {
    let avatar = match item.app_icon {
        Some(icon) => Avatar::new(item.initials).image(icon),
        None => Avatar::new(item.initials),
    }
    .size(AvatarSize::XSmall);
    let header = h_flex()
        .w_full()
        .gap(surface_gap())
        .child(avatar)
        .child(
            div().flex_1().min_w_0().child(
                Label::new(item.app_name)
                    .size(TextRole::Tag)
                    .color(match item.level {
                        Level::Neutral => Color::Muted,
                        level => Color::Level(level),
                    })
                    .truncate(),
            ),
        )
        .child(
            Label::new(item.time)
                .size(TextRole::DataSm)
                .color(Color::Muted),
        )
        .child(
            IconButton::new(("notification-dismiss", item.id), item.close_icon)
                .aria_label("Dismiss")
                .size(ButtonSize::Compact)
                .when_some(on_click(item.on_dismiss), Clickable::on_click),
        );

    let colors = cx.theme().colors();
    let text = v_flex()
        .flex_1()
        .min_w_0()
        .gap(Spacing::XXSmall.pixels())
        .child(
            div()
                .text_role(TextRole::Action)
                .text_color(colors.text)
                .text_ellipsis()
                .line_clamp(if compact { 1 } else { 2 })
                .child(item.summary),
        )
        .when(!item.body.is_empty(), |text| {
            text.child(
                div()
                    .text_role(TextRole::Body)
                    .text_color(colors.text_muted)
                    .text_ellipsis()
                    .line_clamp(if compact { 1 } else { 8 })
                    .child(if compact {
                        // Each line break would take a row.
                        item.body
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .into()
                    } else {
                        item.body
                    }),
            )
        });
    let image = item.image.map(|lead| {
        let radius = Radius::Large.pixels();
        let side = dimension(|s| s.artwork);
        artwork(side).child(render_picture(&lead, size(side, side), radius, window, cx))
    });

    v_flex()
        .w_full()
        .gap(surface_gap())
        .child(header)
        .child(
            h_flex()
                .w_full()
                .items_start()
                .gap(surface_padding())
                .child(text)
                .children(image),
        )
        .when(!compact && !item.actions.is_empty(), |body| {
            body.child(
                h_flex().flex_wrap().gap(Spacing::Medium.pixels()).children(
                    item.actions
                        .into_iter()
                        .enumerate()
                        .map(|(index, (label, handler))| {
                            Button::new(("notification-action", index), label)
                                .style(ButtonStyle::Outlined)
                                .size(ButtonSize::Default)
                                .when_some(on_click(Some(handler)), Clickable::on_click)
                        }),
                ),
            )
        })
}

fn clickable(element: Stateful<Div>, handler: Option<Handler>) -> Stateful<Div> {
    match handler {
        Some(handler) => element
            .cursor_pointer()
            .on_click(move |_, window, cx| handler(window, cx)),
        None => element,
    }
}

/// The item and its place in the center, which sets its cascade delay.
#[derive(IntoElement)]
pub struct NotificationCard(pub NotificationItem, pub usize);

impl RenderOnce for NotificationCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let item = self.0;
        // Per card, so one that arrives with the center open still enters.
        let since = *window
            .use_keyed_state(("notification-card-since", item.id), cx, |_, _| {
                Instant::now()
            })
            .read(cx);
        let card = card(cx)
            .id(("notification-card", item.id))
            .when(item.level == Level::Error, |card| card.error_tone(cx));
        let on_click = item.on_click.clone();
        let id = item.id;
        let name = format!("{}: {}", item.app_name, item.summary).into();
        let on_dismiss = item.on_dismiss.clone();
        let card = clickable(card, on_click).child(body(item, false, window, cx));
        let card = focus::control(card, Role::ListItem, Some(name), window, cx);
        let card = focus::on_delete(card, on_dismiss);
        panel_part(card, ("notification-card-enter", id), since, self.1, cx)
    }
}

/// How long a dismissed popup takes to leave before the stack drops it.
pub fn popup_leave() -> Duration {
    motion::fast()
}

/// A `leaving` popup fades out, `over` the card that replaces it or in its own room.
#[derive(IntoElement)]
pub struct NotificationPopup {
    pub item: NotificationItem,
    pub compact: bool,
    pub leaving: bool,
    pub over: bool,
}

impl RenderOnce for NotificationPopup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let item = self.item;
        let popup = v_flex()
            .id(("notification-popup", item.id))
            .w_full()
            .p(surface_padding())
            .gap(surface_gap())
            .panel_surface_for(Surface::Notification, cx)
            .when(item.level == Level::Error, |popup| popup.error_tone(cx));
        let on_click = item.on_click.clone();
        let id = item.id;
        let popup = clickable(popup, on_click).child(body(item, self.compact, window, cx));
        if !self.leaving {
            return motion::enter(popup, ("notification-popup-enter", id), motion::Enter::Fade);
        }
        // A leave, not an enter: it rises out a full gap, faster.
        let over = self.over;
        let leave = motion::animation(motion::Transition::Fade, popup_leave(), motion::ease_out());
        popup.with_animation(("notification-popup-leave", id), leave, move |popup, t| {
            let popup = if over {
                popup.absolute().left_0().w_full()
            } else {
                popup.relative()
            };
            popup.opacity(1. - t).top(-(Spacing::Medium.pixels() * t))
        })
    }
}

pub fn peek(depth: usize, cx: &App) -> Div {
    div()
        .h(dimension(|s| s.notification_peek_height))
        .mx(dimension(|s| s.notification_peek_inset) * (depth + 1) as f32)
        .map(|peek| {
            let r = PEEK_RADIUS.pixels();
            SurfaceChrome::shell(Surface::Notification, cx)
                .corners(Corners {
                    bottom_right: r,
                    bottom_left: r,
                    ..Corners::default()
                })
                .sides(Edges {
                    top: false,
                    ..Edges::all(true)
                })
                .paint(peek)
        })
}

/// The notification center window.
pub fn center_size() -> gpui::Size<Pixels> {
    size(
        dimension(|s| s.notification_center_width),
        dimension(|s| s.notification_center_height),
    )
}

/// The popup window: the popups and a transparent edge of
/// [`surface_padding`] on each side.
pub fn popup_window_width() -> Pixels {
    dimension(|s| s.toast_width) + surface_padding() * 2.
}

/// The popup window's height at rest, before the popups fan out.
pub fn popup_rest_height() -> Pixels {
    dimension(|s| s.notification_popup_height) + surface_padding() * 2.
}

/// Fills a [`popup_window_width`] window, its edge included.
pub fn popup_stack(
    popups: impl IntoIterator<Item = NotificationPopup>,
    peeks: usize,
    cx: &App,
) -> Stateful<Div> {
    v_flex()
        .id("notification-popup-stack")
        .w_full()
        .max_h_full()
        .px(surface_padding())
        .pb(surface_padding())
        .child(
            v_flex()
                .id("notification-popup-cards")
                .min_h(px(0.))
                .overflow_y_scroll()
                // Inside the scroll area, which clips, so a leaving card can rise into it.
                .pt(surface_padding())
                .gap(surface_gap())
                .children(popups),
        )
        .children((0..peeks).map(|depth| peek(depth, cx)))
}

#[derive(IntoElement)]
pub struct NotificationCenterPanel {
    pub scroll: ScrollHandle,
    pub dnd: bool,
    pub dnd_icon: IconSource,
    pub on_dnd: Option<Handler>,
    pub on_clear: Option<Handler>,
    pub items: Vec<NotificationItem>,
}

impl RenderOnce for NotificationCenterPanel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        cx.set_global(FocusScroll(self.scroll.clone()));
        let since = panel_since(window, cx);
        let empty = self.items.is_empty();
        let dnd = IconButton::new("notification-dnd", self.dnd_icon)
            .aria_label("Do not disturb")
            .size(ButtonSize::Default)
            .toggle_state(self.dnd)
            .when_some(on_click(self.on_dnd), Clickable::on_click);
        let header = PanelHeader::new("Notifications").child(
            h_flex()
                .gap(Spacing::XSmall.pixels())
                .child(tooltip_above("notification-dnd-tip", "Do not disturb", dnd))
                .when(!empty, |trailing| {
                    trailing.child(
                        Button::new("notification-clear", "Clear")
                            .style(ButtonStyle::Outlined)
                            .size(ButtonSize::Default)
                            .when_some(on_click(self.on_clear), Clickable::on_click),
                    )
                }),
        );
        let list: AnyElement = if empty {
            panel_part(
                EmptyState::new("No notifications"),
                "notification-empty",
                since,
                1,
                cx,
            )
            .into_any_element()
        } else {
            v_flex()
                .id("notification-list")
                .min_h(px(0.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .gap(surface_gap())
                .children(
                    self.items
                        .into_iter()
                        .enumerate()
                        .map(|(ix, item)| NotificationCard(item, ix + 1)),
                )
                .into_any_element()
        };

        v_flex()
            .relative()
            .w_full()
            .max_h_full()
            .p(surface_padding())
            .gap(surface_gap())
            .panel_surface_for(Surface::Panel, cx)
            .text_color(cx.theme().colors().text)
            .child(panel_part(header, "notification-header", since, 0, cx))
            .child(list)
            .when(!empty, |panel| panel.child(panel_scrollbar(self.scroll)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_popup_window_keeps_the_shell_defaults() {
        assert_eq!(popup_window_width(), px(384.));
        assert_eq!(popup_rest_height(), px(344.));
    }
}
