use std::rc::Rc;

use gpui::{
    AnimationExt as _, AnyElement, App, Div, ElementId, ImageSource, IntoElement, Pixels,
    RenderOnce, SharedString, Size, SpringAnimation, Stateful, Styled, Window, div, img,
    prelude::*, px, relative, size,
};

use serde::{Deserialize, Serialize};

use super::bar::BarEdge;
use super::{Handler, PanelSurface, panel_fill, surface_gap, surface_padding, surface_radius};
use crate::motion::{BOUNCY, SMOOTH, mix};
use crate::{
    ActiveTheme, Avatar, AvatarSize, Color, Divider, Icon, IconName, IconSize, IconSource, Label,
    LabelCommon, MenuCheck, MenuRow, Radius, Spacing, TextRole, h_flex, nested_radius, v_flex,
};

pub const INDICATOR_THICKNESS: f32 = 3.;
const INDICATOR_PILL: f32 = 6.;
const INDICATOR_BAR: f32 = 20.;
pub const INDICATOR_GAP: f32 = 2.;
pub const LIFT: f32 = 8.;
const MAX_SEGMENTS: usize = 5;
const MAGNIFY: f32 = 0.3;
const ICON_FILL: f32 = 0.75;
const GLYPH_FILL: f32 = 0.6;
pub const HIDDEN_STRIP: f32 = 6.;
pub const MENU_WIDTH: f32 = 220.;
const MENU_BORDER: f32 = 1.;
const MENU_HEADER_HEIGHT: f32 = 40.;
const MENU_HEADER_INSET: f32 = 10.;
const MENU_DIVIDER: f32 = 1.;
const MENU_ROW_HEIGHT: f32 = 32.;
const HANDLE_LENGTH: f32 = 48.;
const HANDLE_THICKNESS: f32 = 4.;
/// Where a lift settles, so the bouncy overshoot peaks at [`LIFT`].
const LIFT_REST: f32 = 0.85;
/// How much longer a focused app's indicator draws.
const INDICATOR_FOCUS_GROWTH: f32 = 4.;

/// Hover effect applied to a dock item under the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum DockHoverEffect {
    /// No hover effect.
    None,
    /// Icon rises under the cursor.
    #[default]
    Lift,
    /// Icon grows under the cursor.
    Magnify,
    /// Icon gets a themed accent-color ring under the cursor.
    Glow,
    /// Icon both grows and rises under the cursor.
    MagnifyLift,
}

impl DockHoverEffect {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Lift,
        Self::Magnify,
        Self::Glow,
        Self::MagnifyLift,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Lift => "Lift",
            Self::Magnify => "Magnify",
            Self::Glow => "Glow",
            Self::MagnifyLift => "Magnify + lift",
        }
    }

    fn lifts(self) -> bool {
        matches!(self, Self::Lift | Self::MagnifyLift)
    }

    fn magnifies(self) -> bool {
        matches!(self, Self::Magnify | Self::MagnifyLift)
    }
}

pub fn dock_padding() -> Pixels {
    Spacing::Medium.pixels()
}

/// The chrome across its edge: the cell, the indicator row and the padding.
pub fn chrome_thickness(icon_size: f32) -> f32 {
    icon_size + INDICATOR_GAP + INDICATOR_THICKNESS + 2. * f32::from(dock_padding())
}

/// The chrome along its edge for `cells` cells, the launcher cell included.
pub fn chrome_length(icon_size: f32, cells: usize) -> f32 {
    let cells = cells.max(1) as f32;
    cells * icon_size + (cells - 1.) * f32::from(surface_gap()) + 2. * f32::from(dock_padding())
}

pub fn magnify_growth(icon_size: f32) -> f32 {
    icon_size * MAGNIFY
}

fn hover_reach(hover: DockHoverEffect, icon_size: f32) -> f32 {
    let lift = if hover.lifts() { LIFT } else { 0. };
    let grow = if hover.magnifies() {
        magnify_growth(icon_size)
    } else {
        0.
    };
    lift + grow
}

/// How far a hovered cell reaches past the chrome, away from the edge.
pub fn hover_reserve(hover: DockHoverEffect, icon_size: f32) -> f32 {
    (hover_reach(hover, icon_size) - f32::from(dock_padding())).max(0.)
}

pub fn indicator_size(edge: BarEdge, windows: usize) -> Size<Pixels> {
    let length = match windows {
        0 => 0.,
        1 => INDICATOR_PILL,
        _ => INDICATOR_BAR,
    };
    if edge.is_vertical() {
        size(px(INDICATOR_THICKNESS), px(length))
    } else {
        size(px(length), px(INDICATOR_THICKNESS))
    }
}

/// Past the last segment, it also stands for the windows it hides.
fn segments(windows: &[bool]) -> Vec<bool> {
    let mut shown: Vec<bool> = windows.iter().copied().take(MAX_SEGMENTS).collect();
    let hidden = &windows[shown.len()..];
    if let Some(last) = shown.last_mut() {
        *last |= hidden.contains(&true);
    }
    shown
}

pub enum CellContent {
    Image(ImageSource),
    Letter(SharedString),
    Glyph(IconSource),
}

impl CellContent {
    pub fn letter(name: &str) -> Self {
        Self::Letter(name.chars().take(1).collect::<String>().into())
    }
}

pub struct DockCell {
    pub edge: BarEdge,
    pub icon_size: f32,
    pub hover: DockHoverEffect,
    /// Draws the hover effect without a pointer.
    pub hovered: bool,
    pub content: CellContent,
    /// One entry per window: whether it has focus.
    pub windows: Vec<bool>,
    /// Hops the icon off the edge while true, as an app launches.
    pub bounce: bool,
}

fn edge_offset<S: Styled>(style: S, edge: BarEdge, distance: Pixels) -> S {
    match edge {
        BarEdge::Bottom => style.bottom(distance),
        BarEdge::Top => style.top(distance),
        BarEdge::Left => style.left(distance),
        BarEdge::Right => style.right(distance),
    }
}

/// The hover effect at `t`, 0 at rest to 1 hovered; a lift follows `t` past 1.
fn hover_style<S: Styled>(
    style: S,
    hover: DockHoverEffect,
    edge: BarEdge,
    icon_size: f32,
    t: f32,
) -> S {
    let style = if hover.lifts() {
        edge_offset(style, edge, px(LIFT * LIFT_REST * t.max(0.)))
    } else {
        style
    };
    if !hover.magnifies() {
        return style;
    }
    let growth = magnify_growth(icon_size) * t.clamp(0., 1.);
    let centre = px(-growth / 2.);
    let style = style.size(px(icon_size + growth));
    if edge.is_vertical() {
        style.top(centre)
    } else {
        style.left(centre)
    }
}

/// Grows the hover group over a moved cell; the margin keeps the layout size.
fn reach_away<S: Styled>(style: S, edge: BarEdge, reach: Pixels) -> S {
    match edge {
        BarEdge::Bottom => style.pt(reach).mt(-reach),
        BarEdge::Top => style.pb(reach).mb(-reach),
        BarEdge::Left => style.pr(reach).mr(-reach),
        BarEdge::Right => style.pl(reach).ml(-reach),
    }
}

impl DockCell {
    pub fn render(
        self,
        id: impl Into<ElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let id = id.into();
        let colors = *cx.theme().colors();
        let (edge, hover, icon_size) = (self.edge, self.hover, self.icon_size);
        let pointer = window.use_keyed_state((id.clone(), "hovered"), cx, |_, _| false);
        let hovered = self.hovered || *pointer.read(cx);
        let radius = nested_radius(surface_radius(), dock_padding());

        let lead: AnyElement = match self.content {
            CellContent::Image(source) => img(source).size(relative(ICON_FILL)).into_any_element(),
            CellContent::Letter(letter) => h_flex()
                .size(relative(ICON_FILL))
                .justify_center()
                .rounded(Radius::Large.pixels())
                .bg(colors.elevated_surface_background)
                .child(Label::new(letter).role(TextRole::Title))
                .into_any_element(),
            CellContent::Glyph(icon) => div()
                .size(relative(GLYPH_FILL))
                .child(Icon::new(icon).size(IconSize::Fill).color(Color::Accent))
                .into_any_element(),
        };

        let glow = hover == DockHoverEffect::Glow;
        let cell = edge_offset(div().absolute(), edge, px(0.))
            .map(|cell| {
                if edge.is_vertical() {
                    cell.top_0()
                } else {
                    cell.left_0()
                }
            })
            .size(px(icon_size))
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius)
            .child(lead)
            .with_spring(
                (id.clone(), "lift"),
                SpringAnimation::new(if hovered { BOUNCY } else { SMOOTH })
                    .to(hovered)
                    .with_epsilon(0.005),
                move |cell, phase| {
                    let t = phase.0;
                    let ring = glow.then(|| {
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(radius)
                            .border_2()
                            .border_color(mix(
                                colors.border_transparent,
                                colors.accent,
                                t.clamp(0., 1.),
                            ))
                    });
                    hover_style(cell, hover, edge, icon_size, t).children(ring)
                },
            );
        let bounce = self.bounce;
        let cell_area = div()
            .relative()
            .flex_none()
            .size(px(icon_size))
            .child(cell)
            .with_spring(
                (id.clone(), "bounce"),
                SpringAnimation::new(if bounce { BOUNCY } else { SMOOTH })
                    .to(bounce)
                    .with_epsilon(0.005),
                move |area, phase| edge_offset(area, edge, px(LIFT * phase.0)),
            );

        let vertical = edge.is_vertical();
        let (focused, idle) = (colors.accent, colors.text_muted);
        let has_focus = self.windows.contains(&true);
        let segments = segments(&self.windows);
        let indicator_size = indicator_size(edge, segments.len());
        let length = if vertical {
            indicator_size.height
        } else {
            indicator_size.width
        };
        let length = f32::from(length)
            + if has_focus && length > px(0.) {
                INDICATOR_FOCUS_GROWTH
            } else {
                0.
            };
        let segments = segments.into_iter().map(|has_focus| {
            div()
                .flex_1()
                .map(|s| if vertical { s.w_full() } else { s.h_full() })
                .rounded_full()
                .bg(if has_focus { focused } else { idle })
        });
        let indicator = div()
            .flex()
            .when(vertical, |row| row.flex_col())
            .gap(px(INDICATOR_GAP))
            .children(segments)
            .with_spring(
                (id.clone(), "indicator"),
                SpringAnimation::new(if has_focus { BOUNCY } else { SMOOTH })
                    .to(length)
                    .with_epsilon(0.05),
                move |indicator, length| {
                    let length = px(length.max(0.));
                    if vertical {
                        indicator.w(px(INDICATOR_THICKNESS)).h(length)
                    } else {
                        indicator.w(length).h(px(INDICATOR_THICKNESS))
                    }
                },
            );
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .map(|row| {
                if vertical {
                    row.w(px(INDICATOR_THICKNESS)).h(px(icon_size))
                } else {
                    row.h(px(INDICATOR_THICKNESS)).w(px(icon_size))
                }
            })
            .child(indicator);

        let item = reach_away(div(), edge, px(hover_reach(hover, icon_size)))
            .flex()
            .flex_none()
            .gap(px(INDICATOR_GAP))
            .when(!vertical, |item| item.flex_col());
        match edge {
            BarEdge::Bottom | BarEdge::Right => item.child(cell_area).child(row),
            BarEdge::Top | BarEdge::Left => item.child(row).child(cell_area),
        }
        .id(id)
        .on_hover(move |hovered, _, cx| {
            pointer.update(cx, |state, cx| {
                if *state != *hovered {
                    *state = *hovered;
                    cx.notify();
                }
            })
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ChromeStyle {
    pub edge: BarEdge,
    pub attached: bool,
    pub stretch: bool,
}

impl ChromeStyle {
    fn corners<S: Styled>(self, style: S) -> S {
        let radius = surface_radius();
        match (self.attached, self.stretch) {
            (false, false) => style.rounded(radius),
            (false, true) | (true, true) => style,
            (true, false) => match self.edge {
                BarEdge::Top => style.rounded_b(radius),
                BarEdge::Bottom => style.rounded_t(radius),
                BarEdge::Left => style.rounded_r(radius),
                BarEdge::Right => style.rounded_l(radius),
            },
        }
    }

    fn hairline<S: Styled>(self, style: S) -> S {
        if !self.attached && !self.stretch {
            return style.border_1();
        }
        let style = match self.edge {
            BarEdge::Top => style.border_b_1(),
            BarEdge::Bottom => style.border_t_1(),
            BarEdge::Left => style.border_r_1(),
            BarEdge::Right => style.border_l_1(),
        };
        if self.stretch {
            return style;
        }
        if self.edge.is_vertical() {
            style.border_t_1().border_b_1()
        } else {
            style.border_l_1().border_r_1()
        }
    }
}

/// The launcher cell goes first; a stretched dock fills its edge.
pub fn dock_row(
    style: ChromeStyle,
    opacity: Option<f32>,
    launcher: Option<impl IntoElement>,
    cells: impl IntoIterator<Item = impl IntoElement>,
    cx: &App,
) -> Div {
    dock_chrome(style, opacity, cx)
        .when(style.stretch, |chrome| {
            if style.edge.is_vertical() {
                chrome.h_full()
            } else {
                chrome.w_full()
            }
        })
        .children(launcher)
        .children(cells)
}

fn dock_chrome(style: ChromeStyle, opacity: Option<f32>, cx: &App) -> Div {
    // The hairline is an overlay, so it does not push the cells inward.
    let hairline = style.hairline(
        style
            .corners(div().absolute().inset_0())
            .border_color(cx.theme().colors().border),
    );
    style
        .corners(div())
        .relative()
        .flex()
        .flex_none()
        .when(style.edge.is_vertical(), |chrome| chrome.flex_col())
        .items_center()
        .gap(surface_gap())
        .p(dock_padding())
        .bg(panel_fill(opacity, cx))
        .child(hairline)
}

/// What is left of a hidden dock: a strip with a handle to reveal it.
pub fn hidden_strip(edge: BarEdge, cx: &App) -> Div {
    let handle = if edge.is_vertical() {
        size(px(HANDLE_THICKNESS), px(HANDLE_LENGTH))
    } else {
        size(px(HANDLE_LENGTH), px(HANDLE_THICKNESS))
    };
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(handle.width)
                .h(handle.height)
                .rounded_full()
                .bg(cx.theme().colors().text_disabled),
        )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockMenuRow {
    Launch,
    Window(usize),
    Pin,
    Close,
}

/// The menu lists each window only when there is a choice.
pub fn menu_rows(windows: usize, launchable: bool, pinnable: bool) -> Vec<DockMenuRow> {
    let mut rows = Vec::new();
    if launchable {
        rows.push(DockMenuRow::Launch);
    }
    if windows > 1 {
        rows.extend((0..windows).map(DockMenuRow::Window));
    }
    if pinnable {
        rows.push(DockMenuRow::Pin);
    }
    if windows > 0 {
        rows.push(DockMenuRow::Close);
    }
    rows
}

pub fn menu_size(rows: usize) -> Size<Pixels> {
    let padding = f32::from(surface_padding());
    let gap = f32::from(surface_gap());
    let height = 2. * (MENU_BORDER + padding)
        + MENU_HEADER_HEIGHT
        + gap
        + MENU_DIVIDER
        + gap
        + rows as f32 * MENU_ROW_HEIGHT;
    size(px(MENU_WIDTH), px(height))
}

pub type IndexHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub struct DockMenuWindow {
    pub title: SharedString,
    pub focused: bool,
}

#[derive(IntoElement)]
pub struct DockMenu {
    pub name: SharedString,
    pub icon: Option<ImageSource>,
    pub windows: Vec<DockMenuWindow>,
    pub launchable: bool,
    /// `None` when the app cannot be pinned.
    pub pinned: Option<bool>,
    pub opacity: Option<f32>,
    pub on_launch: Handler,
    pub on_focus: IndexHandler,
    pub on_pin: Handler,
    pub on_close: Handler,
}

fn row(id: impl Into<ElementId>, icon: IconName, label: &'static str, handler: Handler) -> MenuRow {
    MenuRow::new(id, label)
        .icon(icon)
        .on_click(move |_, window, cx| handler(window, cx))
}

impl RenderOnce for DockMenu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.windows.len();
        let subtitle = match count {
            0 => Some("Not running"),
            1 => Some("1 window"),
            _ => None,
        };
        let avatar = Avatar::new(self.name.clone()).size(AvatarSize::Small);
        let header = h_flex()
            .h(px(MENU_HEADER_HEIGHT))
            .px(px(MENU_HEADER_INSET))
            .py(Spacing::XSmall.pixels())
            .gap(px(MENU_HEADER_INSET))
            .child(match self.icon {
                Some(icon) => avatar.image(icon),
                None => avatar,
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(self.name).role(TextRole::Action).truncate())
                    .children(subtitle.map(|subtitle| {
                        Label::new(subtitle).role(TextRole::Tag).color(Color::Muted)
                    })),
            );

        let rows = menu_rows(count, self.launchable, self.pinned.is_some())
            .into_iter()
            .map(|kind| match kind {
                DockMenuRow::Launch => {
                    let label = if count == 0 { "Open" } else { "New window" };
                    row(
                        "dock-menu-launch",
                        IconName::Plus,
                        label,
                        self.on_launch.clone(),
                    )
                }
                DockMenuRow::Window(index) => {
                    let on_focus = self.on_focus.clone();
                    let window = &self.windows[index];
                    MenuRow::new(("dock-menu-window", index), window.title.clone())
                        .check(if window.focused {
                            MenuCheck::Check
                        } else {
                            MenuCheck::Off
                        })
                        .on_click(move |_, window, cx| on_focus(index, window, cx))
                }
                DockMenuRow::Pin => {
                    let (icon, label) = if self.pinned == Some(true) {
                        (IconName::PinOff, "Unpin from dock")
                    } else {
                        (IconName::Pin, "Pin to dock")
                    };
                    row("dock-menu-pin", icon, label, self.on_pin.clone())
                }
                DockMenuRow::Close => {
                    let label = if count > 1 {
                        "Close all windows"
                    } else {
                        "Close"
                    };
                    row(
                        "dock-menu-close",
                        IconName::Close,
                        label,
                        self.on_close.clone(),
                    )
                }
            })
            .collect::<Vec<_>>();

        v_flex()
            .w(px(MENU_WIDTH))
            .panel_surface_with(self.opacity, cx)
            .p(surface_padding())
            .gap(surface_gap())
            .child(header)
            .child(Divider::horizontal())
            .child(v_flex().children(rows))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chrome_fits_its_cells() {
        assert_eq!(chrome_thickness(40.), 61.);
        assert_eq!(chrome_length(40., 6), 296.);
        assert_eq!(chrome_length(40., 7), 344.);
    }

    #[test]
    fn the_indicator_lies_along_the_edge() {
        assert_eq!(indicator_size(BarEdge::Bottom, 1), size(px(6.), px(3.)));
        assert_eq!(indicator_size(BarEdge::Top, 3), size(px(20.), px(3.)));
        assert_eq!(indicator_size(BarEdge::Left, 1), size(px(3.), px(6.)));
        assert_eq!(indicator_size(BarEdge::Right, 2), size(px(3.), px(20.)));
        assert_eq!(indicator_size(BarEdge::Bottom, 0), size(px(0.), px(3.)));
    }

    #[test]
    fn the_indicator_draws_at_most_five_segments() {
        assert_eq!(segments(&[false, true]), vec![false, true]);
        assert_eq!(segments(&[false; 8]), vec![false; 5]);
        let mut windows = [false; 8];
        windows[6] = true;
        assert_eq!(segments(&windows), vec![false, false, false, false, true]);
    }

    #[test]
    fn only_a_hover_past_the_padding_needs_room() {
        assert_eq!(hover_reserve(DockHoverEffect::Lift, 40.), 0.);
        assert_eq!(hover_reserve(DockHoverEffect::Glow, 40.), 0.);
        assert_eq!(hover_reserve(DockHoverEffect::Magnify, 40.), 4.);
        assert_eq!(hover_reserve(DockHoverEffect::MagnifyLift, 40.), 12.);
    }

    #[test]
    fn the_menu_heights_match_the_design() {
        let height = |windows| menu_size(menu_rows(windows, true, true).len()).height;
        assert_eq!(height(0), px(147.));
        assert_eq!(height(1), px(179.));
        assert_eq!(height(3), px(275.));
    }
}
