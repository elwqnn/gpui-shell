use crate::theme::{IconFill, border_width, dimension};

use gpui::{
    AnimationExt as _, AnyElement, App, Corners, Div, Edges, ElementId, ImageSource, IntoElement,
    Pixels, RenderOnce, SharedString, Size, Stateful, Styled, Window, div, img, prelude::*, px,
    size,
};

use serde::{Deserialize, Serialize};

use super::bar::BarEdge;
use super::surface::SurfaceChrome;
use super::{PanelSurface, surface_gap, surface_padding, surface_radius};
use crate::motion::{self, Transition, bouncy, mix, smooth};
use crate::traits::{Handler, UsizeHandler};
use crate::{
    ActiveTheme, Avatar, AvatarSize, Color, Divider, Icon, IconName, IconSize, IconSource, Label,
    LabelCommon, MenuCheck, MenuRow, Radius, Spacing, Surface, TextRole, h_flex, nested_radius,
    thumbnail, v_flex,
};

const CELL_GROUP: &str = "dock-cell";
const MAX_SEGMENTS: usize = 5;
/// Share of the icon a magnified cell grows by.
const MAGNIFY: f32 = 0.3;

/// Hover effect applied to a dock item under the cursor.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    Default,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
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
    #[strum(to_string = "Magnify + lift")]
    MagnifyLift,
}

impl DockHoverEffect {
    fn lifts(self) -> bool {
        matches!(self, Self::Lift | Self::MagnifyLift)
    }

    fn magnifies(self) -> bool {
        matches!(self, Self::Magnify | Self::MagnifyLift)
    }
}

/// Where the icons sit along the dock's edge.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    Default,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
pub enum DockAlign {
    /// Left, or top on a vertical dock.
    Start,
    #[default]
    Center,
    /// Right, or bottom on a vertical dock.
    End,
}

impl DockAlign {
    /// Packs a row's children where this puts them along the edge.
    pub fn justify<S: Styled>(self, row: S) -> S {
        match self {
            Self::Start => row.justify_start(),
            Self::Center => row.justify_center(),
            Self::End => row.justify_end(),
        }
    }
}

/// How the dock meets the screen edge, like `bar.style`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    Default,
    strum::Display,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
pub enum DockStyle {
    /// Inset from the edge with rounded corners all around.
    #[default]
    Floating,
    /// Flush against the edge; only the corners facing the screen are rounded.
    Attached,
}

/// The size in px of a dock icon, from the `dock_icon` token.
pub fn icon_size() -> f32 {
    f32::from(dimension(|s| s.dock_icon))
}

/// Distance from the screen edge to the dock: the floating inset, or nothing
/// when attached. Also the gap a stretched dock keeps at its ends.
pub fn edge_gap(style: DockStyle) -> f32 {
    match style {
        DockStyle::Attached => 0.0,
        DockStyle::Floating => Spacing::Large.value(),
    }
}

pub fn dock_padding() -> Pixels {
    Spacing::Medium.pixels()
}

/// The chrome across its edge: the cell, the indicator row and the padding.
pub fn chrome_thickness(icon_size: f32) -> f32 {
    icon_size
        + Spacing::XXSmall.value()
        + dimension(|s| s.dock_line).as_f32()
        + 2. * f32::from(dock_padding())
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
    let lift = if hover.lifts() {
        dimension(|s| s.dock_lift).as_f32()
    } else {
        0.
    };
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
        0 => px(0.),
        1 => dimension(|s| s.dock_indicator_pill),
        _ => dimension(|s| s.dock_indicator_bar),
    };
    let thickness = dimension(|s| s.dock_line);
    if edge.is_vertical() {
        size(thickness, length)
    } else {
        size(length, thickness)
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
    /// Draws the press without a pointer.
    pub pressed: bool,
    pub content: CellContent,
    /// One entry per window: whether it has focus.
    pub windows: Vec<bool>,
    /// Hops the icon off the edge while true, as an app launches.
    pub bounce: bool,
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
        edge.offset(style, dimension(|s| s.dock_lift) * t.max(0.))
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
        let (pointer, track) = motion::hover_state(&id, window, cx);
        let hovered = self.hovered || pointer;
        let radius = nested_radius(surface_radius(), dock_padding());

        let lead: AnyElement = match self.content {
            CellContent::Image(source) => {
                // The size it has when the cell is magnified.
                let cell = px(icon_size + magnify_growth(icon_size));
                let side = IconFill::Image
                    .relative()
                    .to_pixels(cell.into(), window.rem_size());
                img(thumbnail::scaled(source, size(side, side)))
                    .size(IconFill::Image.relative())
                    .into_any_element()
            }
            CellContent::Letter(letter) => h_flex()
                .size(IconFill::Image.relative())
                .justify_center()
                .rounded(Radius::Large.pixels())
                .bg(colors.elevated_surface_background)
                .child(Label::new(letter).size(TextRole::Title))
                .into_any_element(),
            CellContent::Glyph(icon) => div()
                .size(IconFill::Glyph.relative())
                .child(Icon::new(icon).size(IconSize::Fill).color(Color::Accent))
                .into_any_element(),
        };

        let glow = hover == DockHoverEffect::Glow;
        let cell = edge
            .offset(div().absolute(), px(0.))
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
            .when(self.pressed, |cell| cell.bg(colors.ghost_element_active))
            .child(lead)
            .id((id.clone(), "cell"))
            .group_active(CELL_GROUP, move |s| s.bg(colors.ghost_element_active))
            // Unclamped, so a lift overshoots with the bouncy spring.
            .with_spring(
                (id.clone(), "lift"),
                motion::hover_spring(hovered, bouncy()),
                move |cell, phase| {
                    let t = phase.0;
                    let ring = glow.then(|| {
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(radius)
                            .border(border_width() * 2.)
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
                motion::spring_to(
                    Transition::Bounce,
                    if bounce { bouncy() } else { smooth() },
                    bounce,
                ),
                move |area, phase| edge.offset(area, dimension(|s| s.dock_lift) * phase.0),
            );

        let vertical = edge.is_vertical();
        let (focused, idle) = (colors.accent, colors.text_muted);
        let segments = segments(&self.windows);
        let indicator_size = indicator_size(edge, segments.len());
        let segments = segments.into_iter().enumerate().map(|(ix, has_focus)| {
            div()
                .flex_1()
                .map(|s| if vertical { s.w_full() } else { s.h_full() })
                .rounded_full()
                .with_spring(
                    (id.clone(), format!("focus-{ix}")),
                    motion::spring_to(Transition::Fade, smooth(), has_focus),
                    move |segment, phase| segment.bg(mix(idle, focused, phase.0.clamp(0., 1.))),
                )
        });
        let indicator = div()
            .flex()
            .when(vertical, |row| row.flex_col())
            .gap(Spacing::XXSmall.pixels())
            .w(indicator_size.width)
            .h(indicator_size.height)
            .children(segments);
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .map(|row| {
                if vertical {
                    row.w(dimension(|s| s.dock_line)).h(px(icon_size))
                } else {
                    row.h(dimension(|s| s.dock_line)).w(px(icon_size))
                }
            })
            .child(indicator);

        let item = reach_away(div(), edge, px(hover_reach(hover, icon_size)))
            .flex()
            .flex_none()
            .gap(Spacing::XXSmall.pixels())
            .when(!vertical, |item| item.flex_col());
        match edge {
            BarEdge::Bottom | BarEdge::Right => item.child(cell_area).child(row),
            BarEdge::Top | BarEdge::Left => item.child(row).child(cell_area),
        }
        .id(id)
        .group(CELL_GROUP)
        // On the whole item, not the moving cell, so the hover area holds still.
        .on_hover(track)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ChromeStyle {
    pub edge: BarEdge,
    pub style: DockStyle,
    pub stretch: bool,
    pub align: DockAlign,
}

impl ChromeStyle {
    /// Attached, only the corners away from the screen round; stretched, none do.
    fn surface(self, scale: f32, cx: &App) -> SurfaceChrome {
        let chrome = SurfaceChrome::shell(Surface::Dock, cx).scale(scale);
        let r = chrome.corners.top_left;
        let inner = self.edge.inner_side();
        let round = |a: bool, b: bool| if a || b { r } else { px(0.) };
        let chrome = match (self.style == DockStyle::Attached, self.stretch) {
            (false, false) => chrome,
            (_, true) => chrome.corner(px(0.)),
            (true, false) => chrome.corners(Corners {
                top_left: round(inner.top, inner.left),
                top_right: round(inner.top, inner.right),
                bottom_right: round(inner.bottom, inner.right),
                bottom_left: round(inner.bottom, inner.left),
            }),
        };
        if self.style == DockStyle::Floating && !self.stretch {
            return chrome;
        }
        // The inner hairline, and the two across the edge unless it runs screen-wide.
        let across = !self.stretch;
        let (v, h) = (self.edge.is_vertical(), !self.edge.is_vertical());
        chrome.sides(Edges {
            top: inner.top || (across && v),
            bottom: inner.bottom || (across && v),
            left: inner.left || (across && h),
            right: inner.right || (across && h),
        })
    }
}

/// The launcher cell goes first; a stretched dock fills its edge.
pub fn dock_row(
    style: ChromeStyle,
    launcher: Option<impl IntoElement>,
    cells: impl IntoIterator<Item = impl IntoElement>,
    cx: &App,
) -> Div {
    dock_row_at(style, 1., launcher, cells, cx)
}

/// [`dock_row`] with its corner, gap and padding at `scale`, for a miniature.
pub fn dock_row_at(
    style: ChromeStyle,
    scale: f32,
    launcher: Option<impl IntoElement>,
    cells: impl IntoIterator<Item = impl IntoElement>,
    cx: &App,
) -> Div {
    style
        .align
        .justify(dock_chrome(style, scale, cx))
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

fn dock_chrome(style: ChromeStyle, scale: f32, cx: &App) -> Div {
    let chrome = style.surface(scale, cx);
    // The hairline is an overlay, so it does not push the cells inward.
    let hairline = chrome.fill(None).paint(div().absolute().inset_0());
    chrome
        .no_border()
        .paint(div())
        .relative()
        .flex()
        .flex_none()
        .when(style.edge.is_vertical(), |chrome| chrome.flex_col())
        .items_center()
        .gap(surface_gap() * scale)
        .p(dock_padding() * scale)
        .child(hairline)
}

/// What is left of a hidden dock: a strip with a handle to reveal it.
pub fn hidden_strip(edge: BarEdge, cx: &App) -> Div {
    let length = dimension(|s| s.dock_handle_length);
    let thickness = dimension(|s| s.dock_line);
    let handle = if edge.is_vertical() {
        size(thickness, length)
    } else {
        size(length, thickness)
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
    let hairline = border_width().as_f32();
    let height = 2. * (hairline + padding)
        + dimension(|s| s.dock_menu_header_height).as_f32()
        + gap
        + hairline
        + gap
        + rows as f32 * dimension(|s| s.control_large).as_f32();
    size(dimension(|s| s.dock_menu_width), px(height))
}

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
    pub on_launch: Handler,
    pub on_focus: UsizeHandler,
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
            .h(dimension(|s| s.dock_menu_header_height))
            .px(dimension(|s| s.dock_menu_header_inset))
            .py(Spacing::XSmall.pixels())
            .gap(Spacing::Medium.pixels())
            .child(match self.icon {
                Some(icon) => avatar.image(icon),
                None => avatar,
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(self.name).size(TextRole::Action).truncate())
                    .children(subtitle.map(|subtitle| {
                        Label::new(subtitle).size(TextRole::Tag).color(Color::Muted)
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
                        .check(MenuCheck::Check(window.focused.into()))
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
            .w(dimension(|s| s.dock_menu_width))
            .panel_surface_for(Surface::Panel, cx)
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
    fn the_dock_extents_keep_the_shell_defaults() {
        assert_eq!(icon_size(), 40.);
        assert_eq!(edge_gap(DockStyle::Floating), 12.);
        assert_eq!(edge_gap(DockStyle::Attached), 0.);
    }

    #[test]
    fn the_chrome_fits_its_cells() {
        assert_eq!(chrome_thickness(40.), 62.);
        assert_eq!(chrome_length(40., 6), 296.);
        assert_eq!(chrome_length(40., 7), 344.);
    }

    #[test]
    fn the_indicator_lies_along_the_edge() {
        assert_eq!(indicator_size(BarEdge::Bottom, 1), size(px(8.), px(4.)));
        assert_eq!(indicator_size(BarEdge::Top, 3), size(px(20.), px(4.)));
        assert_eq!(indicator_size(BarEdge::Left, 1), size(px(4.), px(8.)));
        assert_eq!(indicator_size(BarEdge::Right, 2), size(px(4.), px(20.)));
        assert_eq!(indicator_size(BarEdge::Bottom, 0), size(px(0.), px(4.)));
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
