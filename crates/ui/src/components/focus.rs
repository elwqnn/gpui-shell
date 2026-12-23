//! Keyboard focus of a control: a tab stop, a ring, a role and a name.

use gpui::{
    App, Bounds, Div, Element, Global, Hsla, Pixels, Role, ScrollHandle, SharedString, Stateful,
    Window, canvas, div, prelude::*,
};

use crate::theme::{ActiveTheme, border_width};
use crate::traits::Handler;

/// The scroll area of the open panel, so the focused control scrolls into view.
pub(crate) struct FocusScroll(pub ScrollHandle);

impl Global for FocusScroll {}

/// Makes `el` a tab stop with a ring while the keyboard moves the focus. Call
/// it after the children: the ring is one more. The mouse never moves the
/// focus, so a click on a row leaves it in the text field.
pub(crate) fn control(
    el: Stateful<Div>,
    role: Role,
    label: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    control_on(gpui::transparent_black(), el, role, label, window, cx)
}

/// [`control`] over `fill`: an accent fill would hide an accent ring.
pub(crate) fn control_on(
    fill: Hsla,
    mut el: Stateful<Div>,
    role: Role,
    label: Option<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let Some(id) = Element::id(&el) else {
        return el;
    };
    let focus = window
        .use_keyed_state((id, "focus"), cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone();
    let ring = (focus.is_focused(window) && window.last_input_was_keyboard()).then(|| {
        let colors = cx.theme().colors();
        let color = if fill == colors.accent {
            colors.background
        } else {
            colors.border_focused
        };
        let width = border_width() * 2.;
        let mut ring = div()
            .absolute()
            .inset_0()
            .border(width)
            .border_color(color)
            .debug_selector(|| "focus-ring".into())
            .child(canvas(reveal, |_, _, _, _| {}).absolute().inset(-width));
        ring.style().corner_radii = el.style().corner_radii.clone();
        ring
    });
    el.track_focus(&focus)
        .on_any_mouse_down(|_, window, _| window.prevent_default())
        .role(role)
        .when_some(label, |el, label| el.aria_label(label))
        .children(ring)
}

/// Runs `handler` on the Delete key while the focus is in `el`.
pub(crate) fn on_delete<E: InteractiveElement>(el: E, handler: Option<Handler>) -> E {
    let Some(handler) = handler else {
        return el;
    };
    el.on_key_down(move |event, window, cx| {
        let key = &event.keystroke;
        if key.key == "delete" && !key.modifiers.modified() {
            cx.stop_propagation();
            handler(window, cx);
        }
    })
}

fn reveal(control: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let Some(FocusScroll(scroll)) = cx.try_global() else {
        return;
    };
    let mut offset = scroll.offset();
    let y = offset_to_show(offset.y, scroll.max_offset().y, control, scroll.bounds());
    if y != offset.y {
        offset.y = y;
        scroll.set_offset(offset);
        window.request_animation_frame();
    }
}

/// The scroll offset, 0 to `-max`, that brings `control` into `view`; a taller
/// control shows its top.
fn offset_to_show(
    offset: Pixels,
    max: Pixels,
    control: Bounds<Pixels>,
    view: Bounds<Pixels>,
) -> Pixels {
    let by = if control.top() < view.top() || control.size.height > view.size.height {
        view.top() - control.top()
    } else {
        (view.bottom() - control.bottom()).min(Pixels::ZERO)
    };
    (offset + by).clamp(-max, Pixels::ZERO)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{
        Bounds, Context, Entity, Focusable, KeyUpEvent, Keystroke, Modifiers, MouseMoveEvent,
        Render, TestAppContext, VisualTestContext, point, px, size,
    };

    use super::*;
    use crate::patterns::control_center::{NetworkRow, NetworkState};
    use crate::patterns::notification::{NotificationCard, NotificationItem};
    use crate::{
        Button, Clickable, Disableable, IconButton, IconName, ListItem, MenuRow, Slider, TextField,
        ToggleTile, v_flex,
    };

    type Log = Rc<RefCell<Vec<String>>>;

    /// One of each control, a row of 40 px each.
    struct Controls {
        field: Entity<TextField>,
        log: Log,
    }

    impl Render for Controls {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = |name: &'static str| {
                let log = self.log.clone();
                move || log.borrow_mut().push(name.into())
            };
            let [button, toggle, expand, row, menu] =
                ["button", "toggle", "expand", "row", "menu"].map(log);
            let moved = self.log.clone();
            let deleted = log("delete");
            let slot = || div().h(px(40.)).w(px(200.));
            v_flex()
                .child(slot().child(self.field.clone()))
                .child(slot().child(Button::new("button", "B").on_click(move |_, _, _| button())))
                .child(slot().child(IconButton::new("no-click", IconName::Close)))
                .child(
                    slot().child(
                        Button::new("disabled", "D")
                            .disabled(true)
                            .on_click(|_, _, _| unreachable!()),
                    ),
                )
                .child(
                    slot().child(
                        ToggleTile::new("tile", IconName::Wifi, "WiFi")
                            .expanded(false)
                            .on_click(move |_, _, _| toggle())
                            .on_expand(move |_, _, _| expand()),
                    ),
                )
                .child(
                    slot().child(
                        Slider::new("slider", 50.)
                            .step(1.)
                            .on_change(move |value, _, _| {
                                moved.borrow_mut().push(value.to_string())
                            }),
                    ),
                )
                .child(on_delete(
                    slot().child(
                        ListItem::new("row")
                            .label("Row")
                            .on_click(move |_, _, _| row()),
                    ),
                    Some(Rc::new(move |_, _| deleted())),
                ))
                .child(slot().child(MenuRow::new("menu", "M").on_click(move |_, _, _| menu())))
        }
    }

    fn open(cx: &mut TestAppContext) -> (Entity<Controls>, Log, &mut VisualTestContext) {
        cx.update(|cx| {
            let mut theme = crate::Theme::default();
            theme.animations = false;
            crate::Theme::set(theme, cx);
        });
        let log = Log::default();
        let (view, cx) = cx.add_window_view(|_, cx| Controls {
            field: cx.new(TextField::new),
            log: log.clone(),
        });
        (view, log, cx)
    }

    /// Press and release `key`: gpui clicks on the release.
    fn press(key: &'static str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(key);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
    }

    fn take(log: &Log) -> Vec<String> {
        std::mem::take(&mut log.borrow_mut())
    }

    #[gpui::test]
    fn tab_walks_each_control_and_a_key_works_it(cx: &mut TestAppContext) {
        let (view, log, cx) = open(cx);
        let next = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.focus_next(cx));
            cx.run_until_parked();
        };
        next(cx);
        let field = view.read_with(cx, |view, _| view.field.clone());
        assert!(cx.update(|window, cx| field.focus_handle(cx).is_focused(window)));

        for (key, name) in [
            ("enter", "button"),
            ("space", "toggle"),
            ("enter", "expand"),
            ("right", "55"),
            ("enter", "row"),
            ("space", "menu"),
        ] {
            next(cx);
            press(key, cx);
            assert_eq!(take(&log), [name]);
        }

        for name in ["row", "45"] {
            cx.update(|window, cx| window.focus_prev(cx));
            cx.run_until_parked();
            press("delete", cx);
            press(if name == "row" { "enter" } else { "left" }, cx);
            let expected: &[&str] = if name == "row" {
                &["delete", "row"]
            } else {
                &["45"]
            };
            assert_eq!(take(&log), expected);
        }
    }

    #[gpui::test]
    fn the_ring_follows_the_keyboard_only(cx: &mut TestAppContext) {
        let (_, _, cx) = open(cx);
        assert_eq!(cx.debug_bounds("focus-ring"), None);
        for top in [px(40.), px(160.)] {
            // A key press, so gpui reads the input as the keyboard.
            press("f1", cx);
            cx.update(|window, cx| {
                window.focus_next(cx);
                if top == px(40.) {
                    window.focus_next(cx);
                }
            });
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("focus-ring").unwrap().top(), top);
        }
        cx.simulate_event(MouseMoveEvent {
            position: point(px(5.), px(5.)),
            ..Default::default()
        });
        assert_eq!(cx.debug_bounds("focus-ring"), None);
    }

    #[gpui::test]
    fn a_click_leaves_the_focus_in_the_field(cx: &mut TestAppContext) {
        let (view, log, cx) = open(cx);
        let field = view.read_with(cx, |view, _| view.field.clone());
        cx.update(|window, cx| field.focus_handle(cx).focus(window, cx));
        for (y, name) in [
            (50., "button"),
            (165., "toggle"),
            (245., "row"),
            (290., "menu"),
        ] {
            cx.simulate_click(point(px(12.), px(y)), Modifiers::none());
            assert_eq!(take(&log), [name]);
            assert!(cx.update(|window, cx| field.focus_handle(cx).is_focused(window)));
        }
    }

    /// A saved network, a connected one and a notification.
    struct Rows(Log);

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = |name: &'static str| -> Option<Handler> {
                let log = self.0.clone();
                Some(Rc::new(move |_, _| log.borrow_mut().push(name.into())))
            };
            let network = |id: &'static str, state| NetworkRow {
                id: id.into(),
                ssid: id.into(),
                signal: IconName::Wifi,
                state,
                hovered: false,
                on_click: (state == NetworkState::Saved)
                    .then(|| log("connect"))
                    .flatten(),
                on_disconnect: log("disconnect"),
                on_forget: log("forget"),
            };
            v_flex()
                .child(network("saved", NetworkState::Saved))
                .child(network("connected", NetworkState::Connected))
                .child(NotificationCard(
                    NotificationItem {
                        id: 1,
                        app_name: "App".into(),
                        app_icon: None,
                        initials: "A".into(),
                        time: "now".into(),
                        summary: "Hello".into(),
                        body: "".into(),
                        image: None,
                        actions: Vec::new(),
                        level: crate::Level::Neutral,
                        close_icon: IconName::Close.into(),
                        on_dismiss: log("dismiss"),
                        on_click: None,
                    },
                    0,
                ))
        }
    }

    #[gpui::test]
    fn delete_forgets_a_network_and_dismisses_a_notification(cx: &mut TestAppContext) {
        cx.update(|cx| crate::Theme::set(crate::Theme::default(), cx));
        let log = Log::default();
        let (_, cx) = cx.add_window_view(|_, _| Rows(log.clone()));
        for (enter, delete) in [
            (Some("connect"), "forget"),
            (Some("disconnect"), "forget"),
            // The card, which has no click, then its button.
            (None, "dismiss"),
            (Some("dismiss"), "dismiss"),
        ] {
            cx.update(|window, cx| window.focus_next(cx));
            cx.run_until_parked();
            press("enter", cx);
            assert_eq!(take(&log), Vec::from_iter(enter));
            press("delete", cx);
            assert_eq!(take(&log), [delete]);
        }
    }

    #[test]
    fn the_scroll_brings_a_hidden_control_into_view() {
        let at =
            |top: f32, height: f32| Bounds::new(point(px(0.), px(top)), size(px(100.), px(height)));
        let view = at(10., 100.);
        let show = |offset: f32, control| offset_to_show(px(offset), px(300.), control, view);
        assert_eq!(show(-50., at(20., 30.)), px(-50.), "in view");
        assert_eq!(show(-50., at(100., 30.)), px(-70.), "below");
        assert_eq!(show(-50., at(-10., 30.)), px(-30.), "above");
        assert_eq!(show(-50., at(10., 200.)), px(-50.), "taller, at its top");
        assert_eq!(
            show(-10., at(-40., 30.)),
            px(0.),
            "no further than the start"
        );
        assert_eq!(
            show(-290., at(100., 30.)),
            px(-300.),
            "no further than the end"
        );
    }
}
