use std::rc::Rc;

use gpui::{ScrollHandle, div};
use ui::patterns::tray::{PANEL_WIDTH, TrayMenu, TrayMenuItem, TrayRow};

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
            ..item(2, "Mute", MenuCheck::Check)
        }),
        row(3, "Deafen", MenuCheck::Off),
        TrayRow::Separator,
        row(4, "Online", MenuCheck::Radio),
        row(5, "Idle", MenuCheck::RadioOff),
        row(6, "Invisible", MenuCheck::RadioOff),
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
        child(3, "Online", MenuCheck::Radio),
        child(4, "Idle", MenuCheck::RadioOff),
        child(5, "Invisible", MenuCheck::RadioOff),
        parent(6, "Audio", false),
        TrayRow::Separator,
        row(7, "Quit", MenuCheck::None),
    ]
}

struct TrayState {
    scroll: ScrollHandle,
    rows: fn() -> Vec<TrayRow>,
}

impl Render for TrayState {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(PANEL_WIDTH)).child(TrayMenu {
            scroll: self.scroll.clone(),
            opacity: None,
            rows: (self.rows)(),
        })
    }
}

fn tray(rows: fn() -> Vec<TrayRow>, cx: &mut App) -> AnyView {
    cx.new(|_| TrayState {
        scroll: ScrollHandle::new(),
        rows,
    })
    .into()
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
