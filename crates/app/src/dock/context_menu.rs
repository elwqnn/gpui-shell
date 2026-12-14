//! Right-click menu for a dock item: the app, a new window, its open
//! windows to jump to, pin or unpin, and close.

use std::rc::Rc;

use gpui::{Context, FocusHandle, Focusable, Render, Window, div, prelude::*};
use ui::patterns::Handler;
use ui::patterns::dock::{DockMenu, DockMenuWindow, menu_rows};

use crate::keybinds::Cancel;
use crate::state::AppState;
use crate::windows::ShellWindows;

use super::item::DockItem;
use super::{dock_item_can_be_pinned, toggle_pin};

pub(super) fn row_count(item: &DockItem) -> usize {
    menu_rows(
        item.windows.len(),
        item.exec.is_some(),
        dock_item_can_be_pinned(item),
    )
    .len()
}

pub(super) struct DockContextMenu {
    item: DockItem,
    focus_handle: FocusHandle,
}

impl DockContextMenu {
    pub(super) fn new(item: DockItem, cx: &mut Context<Self>) -> Self {
        Self {
            item,
            focus_handle: cx.focus_handle(),
        }
    }
}

fn handler(item: &DockItem, action: impl Fn(&DockItem, &mut gpui::App) + 'static) -> Handler {
    let item = item.clone();
    Rc::new(move |_, cx| {
        action(&item, cx);
        ShellWindows::close_panel(cx);
    })
}

impl Focusable for DockContextMenu {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for DockContextMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus_handle.is_focused(window) {
            self.focus_handle.focus(window, cx);
        }
        let item = &self.item;
        let menu = DockMenu {
            name: item.name.clone().into(),
            icon: item.icon_path.clone().map(Into::into),
            windows: item
                .windows
                .iter()
                .map(|window| DockMenuWindow {
                    title: window.title.clone().into(),
                    focused: window.is_focused,
                })
                .collect(),
            launchable: item.exec.is_some(),
            pinned: dock_item_can_be_pinned(item).then_some(item.is_pinned),
            on_launch: handler(item, |item, cx| {
                crate::state::launch(services::Target::App(item.key.clone()), cx)
            }),
            on_focus: {
                let item = item.clone();
                Rc::new(move |index, _, cx| {
                    crate::state::focus_or_launch(item.windows.get(index), None, cx);
                    ShellWindows::close_panel(cx);
                })
            },
            on_pin: handler(item, |item, cx| toggle_pin(&item.key, cx)),
            on_close: handler(item, |item, cx| {
                for window in &item.windows {
                    AppState::compositor(cx)
                        .dispatch(services::CompositorCommand::CloseWindow(window.id.clone()));
                }
            }),
        };

        div()
            .id("dock-context-menu")
            .track_focus(&self.focus_handle)
            .key_context("DockContextMenu")
            .on_action(cx.listener(|_this, _: &Cancel, _window, cx| {
                ShellWindows::close_panel(cx);
            }))
            .child(menu)
    }
}
