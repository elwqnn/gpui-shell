//! Tooltip - a small chip shown when hovering an interactive element.

use crate::patterns::SurfaceChrome;
use crate::theme::{Color, Spacing, TextRole, border_width, dimension};
use gpui::{
    AnyElement, AnyView, App, Bounds, Context, Div, ElementId, FontStyle, Hsla, IntoElement,
    ParentElement, Pixels, Point, Render, SharedString, Size, Stateful, Styled, TextRun, Window,
    div, font, point, prelude::*, px, size,
};

use crate::components::label::{Label, LabelCommon};
use crate::components::stack::{h_flex, v_flex};
use crate::traits::StyledExt;

/// The only part of the shell with a shadow, unless it is [`Self::flush`].
pub struct Tooltip {
    title: SharedString,
    meta: Option<SharedString>,
    /// The control in window coordinates, and the pointer when the tooltip opened.
    anchor: Option<(Bounds<Pixels>, Point<Pixels>)>,
    area: Option<Bounds<Pixels>>,
    flush: bool,
}

impl Tooltip {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            meta: None,
            anchor: None,
            area: None,
            flush: false,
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

    /// Fills a window of [`Self::chip_size`]: a hairline, since the window would clip a shadow.
    pub fn flush(mut self) -> Self {
        self.flush = true;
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
        let card = SurfaceChrome::card(cx);
        let card = if self.flush {
            card
        } else {
            card.no_border().shadow(cx)
        };
        v_flex()
            .ui_font()
            .px(Spacing::Medium.pixels())
            .py(Spacing::XSmall.pixels())
            .map(|chip| card.paint(chip))
            .child(
                Label::new(self.title.clone())
                    .size(TextRole::Tag)
                    .single_line(),
            )
            .when_some(self.meta.clone(), |this, meta| {
                this.child(
                    Label::new(meta)
                        .size(TextRole::Tag)
                        .color(Color::Muted)
                        .single_line(),
                )
            })
    }

    /// What [`Self::chip`] measures, without a layout pass.
    pub fn chip_size(&self, window: &Window) -> Size<Pixels> {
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
                // Measurement only; the colour never paints.
                color: Hsla::default(),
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
        let border = if self.flush { border_width() } else { px(0.) } * 2.;
        size(
            text_width + Spacing::Medium.pixels() * 2. + border,
            role.line_height().to_pixels(rem) * lines + Spacing::XSmall.pixels() * 2. + border,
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
    let gap = dimension(|s| s.tooltip_anchor_gap);
    let edge = dimension(|s| s.tooltip_window_edge);
    let above = control.top() - gap - size.height;
    let y = if above >= area.top() {
        above
    } else {
        control.bottom() + gap
    };
    let x = (control.center().x - size.width / 2.)
        .min(area.right() - edge - size.width)
        .max(area.left() + edge);
    point(x, y)
}

/// `child` with a tooltip at [`tooltip_origin`].
pub fn tooltip_above(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    child: impl IntoElement,
) -> Stateful<Div> {
    let control = crate::BoundsSlot::default();
    let title = title.into();
    h_flex()
        .id(id)
        .flex_none()
        .child(child)
        .child(crate::bounds_of(&control))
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
        if self.flush {
            return chip.size_full().into_any_element();
        }
        let Some((control, pointer)) = self.anchor else {
            // Outer offset keeps the card from appearing directly under the cursor.
            return div()
                .pl(Spacing::XSmall.pixels())
                .pt(Spacing::Medium.pixels())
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
        assert_eq!(middle, point(px(60.), px(324.)));
        let right = tooltip_origin(bounds(283., 356., 22., 22.), chip, viewport);
        assert_eq!(right, point(px(234.), px(324.)));
        let top = tooltip_origin(bounds(4., 13., 28., 28.), chip, viewport);
        assert_eq!(top, point(px(4.), px(49.)));
    }
}
