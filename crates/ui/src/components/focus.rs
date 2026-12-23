//! Keyboard focus of a control: a tab stop, a ring, a role and a name.

use std::cell::Cell;
use std::rc::Rc;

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
    let (focus, shown) = window
        .use_keyed_state((id, "focus"), cx, |_, cx| {
            (cx.focus_handle().tab_stop(true), Rc::new(Cell::new(false)))
        })
        .read(cx)
        .clone();
    let focused = focus.is_focused(window);
    if !focused {
        shown.set(false);
    }
    let ring = (focused && window.last_input_was_keyboard()).then(|| {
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
            .child(
                canvas(
                    // Once for each focus, so the wheel can scroll it away.
                    move |bounds, window, cx| {
                        if !shown.replace(true) {
                            reveal(bounds, window, cx);
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset(-width),
            );
        ring.style().corner_radii = el.style().corner_radii.clone();
        ring
    });
    named(el, role, label)
        .track_focus(&focus)
        .on_any_mouse_down(|_, window, _| window.prevent_default())
        .children(ring)
}

/// The role and the name of a control, with no focus.
pub(crate) fn named(el: Stateful<Div>, role: Role, label: Option<SharedString>) -> Stateful<Div> {
    el.role(role)
        .when_some(label, |el, label| el.aria_label(label))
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
    let (view, clip) = (scroll.bounds(), window.content_mask().bounds);
    // The header above a list is not in its scroll area. A clipped control
    // below the view has an empty mask.
    if !clip.is_empty() && (clip.top() < view.top() || clip.bottom() > view.bottom()) {
        return;
    }
    let mut offset = scroll.offset();
    let y = offset_to_show(offset.y, scroll.max_offset().y, control, view);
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

    use gpui::{
        Bounds, Context, Entity, Focusable, KeyUpEvent, Keystroke, Modifiers, MouseMoveEvent,
        Render, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, WeakFocusHandle,
        point, px, size,
    };

    use super::*;
    use crate::patterns::control_center::{NetworkRow, NetworkState, WifiCard, wifi_card};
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
            ("enter", Some("button")),
            // Disabled: a stop with no click.
            ("enter", None),
            ("space", Some("toggle")),
            ("enter", Some("expand")),
            ("right", Some("55")),
            ("enter", Some("row")),
            ("space", Some("menu")),
        ] {
            next(cx);
            press(key, cx);
            assert_eq!(take(&log), Vec::from_iter(name));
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
        for top in [px(40.), px(120.)] {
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
            // The connected row, which has no click, then its button.
            (None, "forget"),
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

    /// Each control that can get busy; the tile gets busy on its click.
    struct Busy {
        busy: bool,
        log: Log,
    }

    impl Render for Busy {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let click = cx.listener(|this, _, _, cx| {
                this.busy = true;
                this.log.borrow_mut().push("tile".into());
                cx.notify();
            });
            v_flex()
                .child(
                    ToggleTile::new("tile", IconName::Wifi, "WiFi")
                        .when(!self.busy, |tile| tile.on_click(click)),
                )
                .child(
                    Button::new("connect", "Connect")
                        .disabled(self.busy)
                        .on_click(|_, _, _| {}),
                )
                .child(wifi_card(
                    WifiCard {
                        enabled: true,
                        scanning: self.busy,
                        on_scan: Some(Rc::new(|_, _| {})),
                        networks: vec![NetworkRow {
                            id: "home".into(),
                            ssid: "home".into(),
                            signal: IconName::Wifi,
                            state: if self.busy {
                                NetworkState::Connecting
                            } else {
                                NetworkState::Open
                            },
                            hovered: false,
                            on_click: (!self.busy).then(|| Rc::new(|_: &mut _, _: &mut _| {}) as _),
                            on_disconnect: None,
                            on_forget: None,
                        }],
                    },
                    cx,
                ))
        }
    }

    /// Weak: a handle that the test holds would keep a lost focus alive.
    fn focused(cx: &mut VisualTestContext) -> Option<WeakFocusHandle> {
        cx.run_until_parked();
        cx.update(|window, cx| window.focused(cx).map(|focus| focus.downgrade()))
    }

    #[gpui::test]
    fn a_control_that_gets_busy_keeps_the_focus(cx: &mut TestAppContext) {
        cx.update(|cx| crate::Theme::set(crate::Theme::default(), cx));
        let log = Log::default();
        let (view, cx) = cx.add_window_view(|_, _| Busy {
            busy: false,
            log: log.clone(),
        });
        let mut seen = Vec::new();
        for control in ["tile", "connect", "scan", "row"] {
            cx.update(|window, cx| window.focus_next(cx));
            let before = focused(cx);
            assert!(before.is_some() && !seen.contains(&before), "{control}");
            for busy in [true, false] {
                view.update(cx, |view, cx| {
                    view.busy = busy;
                    cx.notify();
                });
                assert_eq!(focused(cx), before, "{control}, busy: {busy}");
            }
            seen.push(before);
        }

        // Around to the tile: its second Space comes while its command runs.
        cx.update(|window, cx| window.focus_next(cx));
        assert_eq!(focused(cx), seen[0]);
        press("space", cx);
        press("space", cx);
        assert_eq!(take(&log), ["tile"]);
        assert_eq!(focused(cx), seen[0]);
        view.update(cx, |view, cx| {
            view.busy = false;
            cx.notify();
        });
        cx.run_until_parked();
        press("space", cx);
        assert_eq!(take(&log), ["tile"]);
    }

    /// A button above a list of eight, 40 px each, that shows two. A tile ends it.
    struct List(ScrollHandle);

    impl Render for List {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            cx.set_global(FocusScroll(self.0.clone()));
            let row = |ix: usize| {
                let button = Button::new(("row", ix), "Row").on_click(|_, _, _| {});
                div().h(px(40.)).flex_none().child(button)
            };
            v_flex().w(px(200.)).child(row(0)).child(
                v_flex()
                    .id("list")
                    .h(px(80.))
                    .overflow_y_scroll()
                    .track_scroll(&self.0)
                    .children((1..9).map(row))
                    .child(ToggleTile::new("tile", IconName::Wifi, "WiFi").on_click(|_, _, _| {})),
            )
        }
    }

    #[gpui::test]
    fn the_wheel_scrolls_past_the_focused_control(cx: &mut TestAppContext) {
        cx.update(|cx| crate::Theme::set(crate::Theme::default(), cx));
        let scroll = ScrollHandle::new();
        let (_, cx) = cx.add_window_view(|_, _| List(scroll.clone()));
        press("f1", cx);
        let next = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.focus_next(cx));
            cx.run_until_parked();
            assert!(cx.debug_bounds("focus-ring").is_some());
        };
        let wheel = |cx: &mut VisualTestContext, y: f32| {
            cx.simulate_event(ScrollEvent {
                position: point(px(20.), px(80.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(y))),
                ..Default::default()
            });
            cx.run_until_parked();
        };

        wheel(cx, -100.);
        assert_eq!(scroll.offset().y, px(-100.));
        next(cx);
        assert_eq!(scroll.offset().y, px(-100.), "the header moves no list");
        next(cx);
        assert_eq!(scroll.offset().y, px(0.), "the first row shows");
        wheel(cx, -100.);
        assert_eq!(scroll.offset().y, px(-100.), "the wheel moves past it");
        next(cx);
        assert!(scroll.offset().y > px(-100.), "the next row shows");

        // Back past the header, around to the tile, which clips its content.
        for _ in 0..3 {
            cx.update(|window, cx| window.focus_prev(cx));
        }
        cx.run_until_parked();
        assert_eq!(scroll.offset().y, -scroll.max_offset().y, "the tile shows");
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
