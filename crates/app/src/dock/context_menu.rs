//! Right-click menu for a dock item: the app, a new window, its open
//! windows to jump to, pin or unpin, and close.

use std::rc::Rc;

use gpui::{Context, Render, Window, prelude::*};
use ui::Handler;
use ui::patterns::dock::{DockMenu, DockMenuWindow, menu_rows};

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
    pub(super) item: DockItem,
}

fn handler(item: &DockItem, action: impl Fn(&DockItem, &mut gpui::App) + 'static) -> Handler {
    let item = item.clone();
    Rc::new(move |_, cx| {
        action(&item, cx);
        ShellWindows::close_panel(cx);
    })
}

impl Render for DockContextMenu {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let item = &self.item;
        DockMenu {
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
        }
    }
}
