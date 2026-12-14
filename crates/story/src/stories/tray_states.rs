use std::rc::Rc;

use ui::patterns::tray::{TrayMenu, TrayMenuItem, TrayRow};

use crate::prelude::*;

fn item(id: i32, label: &'static str, check: MenuCheck) -> TrayMenuItem {
    TrayMenuItem {
        id,
        label: label.into(),
        check,
        disabled: false,
        submenu: None,
        depth: 0,
        selected: false,
        on_click: Rc::new(|_, _| {}),
    }
}

fn row(id: i32, label: &'static str, check: MenuCheck) -> TrayRow {
    TrayRow::Item(item(id, label, check))
}

fn menu() -> Vec<TrayRow> {
    vec![
        row(1, "Open Vesktop", MenuCheck::None),
        TrayRow::Separator,
        TrayRow::Item(TrayMenuItem {
            selected: true,
            ..item(2, "Mute", MenuCheck::Check(ToggleState::Selected))
        }),
        row(3, "Deafen", MenuCheck::Check(ToggleState::Unselected)),
        TrayRow::Separator,
        row(4, "Online", MenuCheck::Radio(ToggleState::Selected)),
        row(5, "Idle", MenuCheck::Radio(ToggleState::Unselected)),
        row(6, "Invisible", MenuCheck::Radio(ToggleState::Unselected)),
        TrayRow::Separator,
        TrayRow::Item(TrayMenuItem {
            disabled: true,
            ..item(7, "Check for updates", MenuCheck::None)
        }),
        row(8, "Quit", MenuCheck::None),
    ]
}

fn submenu() -> Vec<TrayRow> {
    let child = |id, label, check| {
        TrayRow::Item(TrayMenuItem {
            depth: 1,
            ..item(id, label, check)
        })
    };
    let parent = |id, label, open| {
        TrayRow::Item(TrayMenuItem {
            submenu: Some(open),
            ..item(id, label, MenuCheck::None)
        })
    };
    vec![
        row(1, "Open Vesktop", MenuCheck::None),
        TrayRow::Separator,
        parent(2, "Status", true),
        child(3, "Online", MenuCheck::Radio(ToggleState::Selected)),
        child(4, "Idle", MenuCheck::Radio(ToggleState::Unselected)),
        child(5, "Invisible", MenuCheck::Radio(ToggleState::Unselected)),
        parent(6, "Audio", false),
        TrayRow::Separator,
        row(7, "Quit", MenuCheck::None),
    ]
}

fn tray(rows: fn() -> Vec<TrayRow>, cx: &mut App) -> AnyView {
    panel_story(
        ui::patterns::tray::menu_size,
        false,
        move |scroll| TrayMenu {
            scroll: scroll.clone(),
            rows: rows(),
        },
        cx,
    )
}

pub fn menu_story(_: &mut Window, cx: &mut App) -> AnyView {
    tray(menu, cx)
}

pub fn submenu_story(_: &mut Window, cx: &mut App) -> AnyView {
    tray(submenu, cx)
}

pub fn empty(_: &mut Window, cx: &mut App) -> AnyView {
    tray(Vec::new, cx)
}
