//! The tray menu: the rows of one tray item's DBus menu.

use gpui::{App, IntoElement, RenderOnce, ScrollHandle, SharedString, Window, div, prelude::*, px};

use super::launcher::Handler;
use super::surface::PanelFrame;
use crate::{Divider, EmptyState, MenuCheck, MenuRow, Spacing, v_flex};

pub const PANEL_WIDTH: f32 = 260.;
pub const PANEL_MAX_HEIGHT: f32 = 520.;
const SUBMENU_INDENT: f32 = 12.;
const ROW_INSET: f32 = 10.;

/// The mark of a DBusMenu `toggle-type` and `toggle-state`.
pub fn menu_check(toggle_type: Option<&str>, toggle_state: Option<i32>) -> MenuCheck {
    let checked = toggle_state == Some(1);
    match (toggle_type, checked) {
        (Some("checkmark"), true) => MenuCheck::Check,
        (Some("checkmark"), false) => MenuCheck::Off,
        (Some("radio"), true) => MenuCheck::Radio,
        (Some("radio"), false) => MenuCheck::RadioOff,
        _ => MenuCheck::None,
    }
}

pub enum TrayRow {
    Separator,
    Item(TrayMenuItem),
}

pub struct TrayMenuItem {
    pub id: i32,
    pub label: SharedString,
    pub check: MenuCheck,
    pub disabled: bool,
    /// `Some(open)` for a submenu.
    pub submenu: Option<bool>,
    pub depth: usize,
    pub selected: bool,
    pub on_click: Handler,
}

#[derive(IntoElement)]
pub struct TrayMenu {
    pub scroll: ScrollHandle,
    pub opacity: Option<f32>,
    pub rows: Vec<TrayRow>,
}

/// Opening a submenu is the panel's own action, so a disabled submenu still opens.
fn clickable(disabled: bool, submenu: Option<bool>) -> bool {
    !disabled || submenu.is_some()
}

fn row(item: TrayMenuItem) -> impl IntoElement {
    let on_click = item.on_click;
    let row = MenuRow::new(("tray-menu-row", item.id as u64), item.label)
        .check(item.check)
        .disabled(!clickable(item.disabled, item.submenu))
        .dimmed(item.disabled)
        .selected(item.selected)
        .on_click(move |_, window, cx| on_click(window, cx));
    div()
        .pl(px(SUBMENU_INDENT) * item.depth as f32)
        .child(match item.submenu {
            Some(open) => row.submenu(open),
            None => row,
        })
}

impl RenderOnce for TrayMenu {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let panel = PanelFrame::new(&self.scroll).opacity(self.opacity);
        if self.rows.is_empty() {
            return panel.child(EmptyState::new("This item has no menu"));
        }
        panel.child(v_flex().children(self.rows.into_iter().map(|kind| {
            match kind {
                TrayRow::Separator => div()
                    .px(px(ROW_INSET))
                    .py(Spacing::XSmall.pixels())
                    .child(Divider::horizontal())
                    .into_any_element(),
                TrayRow::Item(item) => row(item).into_any_element(),
            }
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchecked_radio_is_a_circle_and_unchecked_check_a_square() {
        assert_eq!(menu_check(Some("checkmark"), Some(1)), MenuCheck::Check);
        assert_eq!(menu_check(Some("checkmark"), Some(0)), MenuCheck::Off);
        assert_eq!(menu_check(Some("radio"), Some(1)), MenuCheck::Radio);
        assert_eq!(menu_check(Some("radio"), None), MenuCheck::RadioOff);
        assert_eq!(menu_check(None, Some(1)), MenuCheck::None);
    }

    #[test]
    fn a_disabled_submenu_still_opens() {
        assert!(clickable(true, Some(false)));
        assert!(!clickable(true, None));
        assert!(clickable(false, None));
    }
}
