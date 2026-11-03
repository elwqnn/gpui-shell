//! Tooltip - a small chip shown when hovering an interactive element.

use std::cell::Cell;
use std::rc::Rc;

use crate::theme::{ActiveTheme, Color, Radius, Spacing, TextRole};
use gpui::{
    AnyElement, AnyView, App, Bounds, BoxShadow, Context, Div, ElementId, FontStyle, IntoElement,
    ParentElement, Pixels, Point, Render, SharedString, Size, Stateful, Styled, TextRun, Window,
    canvas, div, font, point, prelude::*, px, size,
};

use crate::components::label::{Label, LabelCommon};
use crate::components::stack::{h_flex, v_flex};
use crate::traits::StyledExt;

const ANCHOR_GAP: Pixels = px(6.);
const WINDOW_EDGE: Pixels = px(4.);

/// The only part of the shell with a shadow.
pub struct Tooltip {
    title: SharedString,
    meta: Option<SharedString>,
    /// The control in window coordinates, and the pointer when the tooltip opened.
    anchor: Option<(Bounds<Pixels>, Point<Pixels>)>,
    area: Option<Bounds<Pixels>>,
}

impl Tooltip {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            meta: None,
            anchor: None,
            area: None,
        }
    }

    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    /// Opens at [`tooltip_origin`] for `control`, not at the pointer.
    pub fn above(mut self, control: Bounds<Pixels>, pointer: Point<Pixels>) -> Self {
        self.anchor = Some((control, pointer));
        self
    }

    /// Keeps an anchored tooltip inside `area` rather than the window.
    pub fn inside(mut self, area: Bounds<Pixels>) -> Self {
        self.area = Some(area);
        self
    }

    /// Build a tooltip-builder closure for a plain text title.
    pub fn text(
        title: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let title = title.into();
        move |_window, cx| cx.new(|_| Self::new(title.clone())).into()
    }

    /// Build a tooltip-builder closure for a title plus a secondary metadata
    /// line (useful for shortcut hints, descriptions, etc.).
    pub fn with_meta(
        title: impl Into<SharedString>,
        meta: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let title = title.into();
        let meta = meta.into();
        move |_window, cx| {
            cx.new(|_| Self::new(title.clone()).meta(meta.clone()))
                .into()
        }
    }

    fn chip(&self, cx: &App) -> Div {
        let colors = cx.theme().colors();
        v_flex()
            .ui_font()
            .px(Spacing::Medium.pixels())
            .py(Spacing::XSmall.pixels())
            .rounded(Radius::Medium.pixels())
            .bg(colors.elevated_surface_background)
            .shadow(vec![BoxShadow {
                color: colors.background,
                offset: point(px(0.), px(2.)),
                blur_radius: px(8.),
                spread_radius: px(0.),
                inset: false,
            }])
            .child(
                Label::new(self.title.clone())
                    .role(TextRole::Tag)
                    .single_line(),
            )
            .when_some(self.meta.clone(), |this, meta| {
                this.child(
                    Label::new(meta)
                        .role(TextRole::Tag)
                        .color(Color::Muted)
                        .single_line(),
                )
            })
    }

    /// What [`Self::chip`] measures, without a layout pass.
    fn chip_size(&self, window: &Window) -> Size<Pixels> {
        let role = TextRole::Tag;
        let rem = window.rem_size();
        let mut tag = font(role.family().name());
        tag.features = role.family().features();
        tag.weight = role.weight();
        tag.style = FontStyle::Normal;
        let width = |text: &SharedString| {
            let run = TextRun {
                len: text.len(),
                font: tag.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(text.clone(), role.size().to_pixels(rem), &[run], None)
                .width
        };
        let lines = if self.meta.is_some() { 2. } else { 1. };
        let text_width = self
            .meta
            .iter()
            .map(width)
            .fold(width(&self.title), Pixels::max);
        size(
            text_width + Spacing::Medium.pixels() * 2.,
            role.line_height().to_pixels(rem) * lines + Spacing::XSmall.pixels() * 2.,
        )
    }
}

/// A tooltip of `size` for `control`: 6 px above it, or below when `area`
/// has no room above, centred on it and 4 px inside `area`.
pub fn tooltip_origin(
    control: Bounds<Pixels>,
    size: Size<Pixels>,
    area: Bounds<Pixels>,
) -> Point<Pixels> {
    let above = control.top() - ANCHOR_GAP - size.height;
    let y = if above >= area.top() {
        above
    } else {
        control.bottom() + ANCHOR_GAP
    };
    let x = (control.center().x - size.width / 2.)
        .min(area.right() - WINDOW_EDGE - size.width)
        .max(area.left() + WINDOW_EDGE);
    point(x, y)
}

/// `child` with a tooltip at [`tooltip_origin`].
pub fn tooltip_above(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    child: impl IntoElement,
) -> Stateful<Div> {
    let control = Rc::new(Cell::new(None));
    let record = control.clone();
    let title = title.into();
    h_flex()
        .id(id)
        .flex_none()
        .child(child)
        .child(
            canvas(
                move |bounds, _, _| record.set(Some(bounds)),
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .tooltip(move |window, cx| {
            let tooltip = Tooltip::new(title.clone());
            let tooltip = match control.get() {
                Some(bounds) => tooltip.above(bounds, window.mouse_position()),
                None => tooltip,
            };
            cx.new(|_| tooltip).into()
        })
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chip = self.chip(cx);
        let Some((control, pointer)) = self.anchor else {
            // Outer offset keeps the card from appearing directly under the cursor.
            return div()
                .pl(Spacing::XSmall.pixels())
                .pt(Spacing::Small.pixels())
                .child(chip)
                .into_any_element();
        };
        // gpui lays a tooltip out at the pointer + 1; a zero-size root keeps
        // it from flipping, and the chip moves to its own origin.
        let area = self
            .area
            .unwrap_or_else(|| Bounds::new(Point::default(), window.viewport_size()));
        let at = tooltip_origin(control, self.chip_size(window), area)
            - (pointer + point(px(1.), px(1.)));
        let placed: AnyElement = div()
            .absolute()
            .left(at.x)
            .top(at.y)
            .child(chip)
            .into_any_element();
        div().size_0().child(placed).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn opens_above_centred_and_inside_the_window() {
        let viewport = bounds(0., 0., 340., 482.);
        let chip = size(px(102.), px(24.));
        let middle = tooltip_origin(bounds(100., 356., 22., 22.), chip, viewport);
        assert_eq!(middle, point(px(60.), px(326.)));
        let right = tooltip_origin(bounds(283., 356., 22., 22.), chip, viewport);
        assert_eq!(right, point(px(234.), px(326.)));
        let top = tooltip_origin(bounds(4., 13., 28., 28.), chip, viewport);
        assert_eq!(top, point(px(4.), px(47.)));
    }
}
