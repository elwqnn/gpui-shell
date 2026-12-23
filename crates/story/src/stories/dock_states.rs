use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Div, div};
use ui::Handler;
use ui::patterns::dock::{
    CellContent, ChromeStyle, DockAlign, DockCell, DockHoverEffect, DockMenu, DockMenuWindow,
    DockStyle, chrome_length, chrome_thickness, dock_padding, dock_row, edge_gap, hidden_strip,
    icon_size,
};
use ui::patterns::{BarEdge, surface_gap};

use crate::prelude::*;

const HOVERED: usize = 2;
const PRESSED: usize = 3;
const SCREEN: f32 = 2560.;
const SLICES: usize = 3;
const PAD: Spacing = Spacing::XLarge;

fn noop() -> Handler {
    Rc::new(|_, _| {})
}

fn demo(file: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/demo")).join(file)
}

fn apps(godot: bool) -> Vec<(&'static str, Option<&'static str>, Vec<bool>)> {
    let mut apps = vec![
        ("Firefox", Some("app_firefox.svg"), vec![false; 3]),
        ("Ghostty", Some("app_ghostty.svg"), vec![true]),
        ("Zed", Some("app_zed.svg"), Vec::new()),
        ("Nautilus", Some("app_nautilus.svg"), Vec::new()),
        ("Spotify", Some("app_spotify.svg"), vec![false]),
        ("Obsidian", Some("app_obsidian.svg"), Vec::new()),
    ];
    if godot {
        apps.push(("Godot", None, vec![false]));
    }
    apps
}

#[derive(Clone, Copy)]
struct DockState {
    edge: BarEdge,
    style: DockStyle,
    stretch: bool,
    hover: DockHoverEffect,
    pressed: bool,
    launcher: bool,
    godot: bool,
}

impl Default for DockState {
    fn default() -> Self {
        Self {
            edge: BarEdge::Bottom,
            style: DockStyle::Floating,
            stretch: false,
            hover: DockHoverEffect::None,
            pressed: false,
            launcher: false,
            godot: false,
        }
    }
}

fn dock(state: DockState, window: &mut Window, cx: &mut App) -> Div {
    let edge = state.edge;
    let cell = |content, windows, hovered| DockCell {
        edge,
        icon_size: icon_size(),
        hover: state.hover,
        hovered,
        pressed: false,
        content,
        windows,
        bounce: false,
    };
    let launcher = state.launcher.then(|| {
        cell(
            CellContent::Glyph(IconName::Layers.into()),
            Vec::new(),
            false,
        )
        .render("dock-launcher", window, cx)
    });
    let items = apps(state.godot)
        .into_iter()
        .enumerate()
        .map(|(index, (name, icon, windows))| {
            let content = match icon {
                Some(file) => CellContent::Image(demo(file).into()),
                None => CellContent::letter(name),
            };
            let hovered = state.hover != DockHoverEffect::None && index == HOVERED;
            DockCell {
                pressed: state.pressed && index == PRESSED,
                ..cell(content, windows, hovered)
            }
            .render(("dock-item", index), window, cx)
        })
        .collect::<Vec<_>>();
    let style = ChromeStyle {
        edge,
        style: state.style,
        stretch: state.stretch,
        align: DockAlign::default(),
    };
    dock_row(style, launcher, items, cx)
}

impl Render for DockState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.stretch {
            return stretched(*self, window, cx).into_any_element();
        }
        div()
            .size_full()
            .p(PAD.pixels())
            .flex()
            .items_start()
            .child(dock(*self, window, cx))
            .into_any_element()
    }
}

/// A screen-wide dock does not fit the window, so it shows in slices.
fn stretched(state: DockState, window: &mut Window, cx: &mut App) -> Div {
    let step = (SCREEN / SLICES as f32).ceil();
    let height = px(chrome_thickness(icon_size()));
    v_flex()
        .p(px(edge_gap(state.style)))
        .gap(PAD.pixels())
        .children((0..SLICES).map(|ix| {
            div()
                .relative()
                .flex_none()
                .overflow_hidden()
                .w(px(step))
                .h(height)
                .child(
                    div()
                        .absolute()
                        .w(px(SCREEN))
                        .left(px(-(step * ix as f32)))
                        .child(dock(state, window, cx)),
                )
        }))
}

/// The attached, stretched dock: a side of the screen frame.
pub fn taskbar(window: &mut Window, cx: &mut App) -> Div {
    dock(
        DockState {
            style: DockStyle::Attached,
            stretch: true,
            ..Default::default()
        },
        window,
        cx,
    )
}

pub fn taskbar_depth() -> f32 {
    chrome_thickness(icon_size())
}

fn view(state: DockState, cx: &mut App) -> AnyView {
    cx.new(|_| state).into()
}

pub fn floating_bottom(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        DockState {
            pressed: true,
            ..Default::default()
        },
        cx,
    )
}

pub fn hover_lift(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        DockState {
            hover: DockHoverEffect::Lift,
            ..Default::default()
        },
        cx,
    )
}

pub fn hover_magnify(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        DockState {
            hover: DockHoverEffect::Magnify,
            ..Default::default()
        },
        cx,
    )
}

pub fn attached(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        DockState {
            style: DockStyle::Attached,
            ..Default::default()
        },
        cx,
    )
}

pub fn attached_stretched(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        DockState {
            style: DockStyle::Attached,
            stretch: true,
            ..Default::default()
        },
        cx,
    )
}

pub fn left(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        DockState {
            edge: BarEdge::Left,
            ..Default::default()
        },
        cx,
    )
}

pub fn launcher_cell(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        DockState {
            launcher: true,
            ..Default::default()
        },
        cx,
    )
}

pub fn app_without_icon(_: &mut Window, cx: &mut App) -> AnyView {
    view(
        DockState {
            godot: true,
            ..Default::default()
        },
        cx,
    )
}

struct HiddenState;

impl Render for HiddenState {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().p(PAD.pixels()).child(
            div()
                .w(px(chrome_length(icon_size(), apps(false).len())))
                .h(ui::dimension(|s| s.dock_hidden_strip))
                .child(hidden_strip(BarEdge::Bottom, cx)),
        )
    }
}

pub fn hidden(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| HiddenState).into()
}

struct MenuState {
    name: &'static str,
    icon: &'static str,
    windows: fn() -> Vec<DockMenuWindow>,
    /// The item the menu opens from, to show the dock under it.
    over: Option<usize>,
}

impl Render for MenuState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = DockMenu {
            name: self.name.into(),
            icon: Some(demo(self.icon).into()),
            windows: (self.windows)(),
            launchable: true,
            pinned: Some(true),
            on_launch: noop(),
            on_focus: Rc::new(|_, _, _| {}),
            on_pin: noop(),
            on_close: noop(),
        };
        let gap = surface_gap();
        let icon = icon_size();
        let indent = self.over.map(|index| {
            dock_padding() + (px(icon) + gap) * index as f32 + px(icon / 2.)
                - ui::dimension(|s| s.dock_menu_width) / 2.
        });
        v_flex()
            .p(PAD.pixels())
            .gap(gap)
            .child(
                div()
                    .when_some(indent, |row, indent| row.pl(indent))
                    .child(menu),
            )
            .children(
                self.over
                    .map(|_| div().flex().child(dock(DockState::default(), window, cx))),
            )
    }
}

fn menu(
    name: &'static str,
    icon: &'static str,
    windows: fn() -> Vec<DockMenuWindow>,
    over: Option<usize>,
    cx: &mut App,
) -> AnyView {
    cx.new(|_| MenuState {
        name,
        icon,
        windows,
        over,
    })
    .into()
}

pub fn menu_not_running(_: &mut Window, cx: &mut App) -> AnyView {
    menu("Zed", "app_zed.svg", Vec::new, Some(HOVERED), cx)
}

pub fn menu_one_window(_: &mut Window, cx: &mut App) -> AnyView {
    menu(
        "Spotify",
        "app_spotify.svg",
        || {
            vec![DockMenuWindow {
                title: "Spotify Premium".into(),
                focused: false,
            }]
        },
        None,
        cx,
    )
}

pub fn menu_three_windows(_: &mut Window, cx: &mut App) -> AnyView {
    menu(
        "Firefox",
        "app_firefox.svg",
        || {
            [
                ("GPUI docs — Mozilla Firefox", true),
                ("Hyprland Wiki — Mozilla Firefox", false),
                ("Lucide icons — Mozilla Firefox", false),
            ]
            .into_iter()
            .map(|(title, focused)| DockMenuWindow {
                title: title.into(),
                focused,
            })
            .collect()
        },
        None,
        cx,
    )
}
