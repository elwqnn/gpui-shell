//! The one scrollbar: thumb geometry ([`ThumbMetrics`]) for every scroll
//! indicator, and the track with its click and drag for the two lazy lists
//! ([`VirtualList`], [`VariableList`]), which differ only in [`ScrollTarget`].

use std::cell::Cell;

use gpui::{
    App, Bounds, Div, InteractiveElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Styled, Window, div, px,
};

use crate::theme::{ActiveTheme, Radius, dimension};

/// What a list scrollbar drives: a list's scroll state.
pub(crate) trait ScrollTarget: Clone + 'static {
    /// Where the rows are drawn, this frame.
    fn viewport(&self) -> Bounds<Pixels>;
    fn content_height(&self) -> Pixels;
    fn set_scroll(&self, scroll: Pixels);
    /// `Some(offset_from_thumb_top)` while a drag is in progress.
    fn drag(&self) -> &Cell<Option<Pixels>>;
    fn drag_started(&self) {}
    fn drag_ended(&self) {}

    fn metrics(&self) -> Option<ThumbMetrics> {
        ThumbMetrics::compute(self.viewport().size.height, self.content_height())
    }
}

/// The wrapper's mouse move: the thumb follows the cursor while dragged.
pub(crate) fn on_drag_move<T: ScrollTarget>(
    target: T,
) -> impl Fn(&MouseMoveEvent, &mut Window, &mut App) {
    move |event, window, cx| {
        let Some(grab) = target.drag().get() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            end_drag(&target);
            return;
        }
        let Some(m) = target.metrics() else {
            return;
        };
        cx.stop_propagation();
        let desired_top = event.position.y - target.viewport().top() - grab;
        target.set_scroll(m.scroll_for_thumb_top(desired_top));
        window.refresh();
    }
}

/// The wrapper's mouse up.
pub(crate) fn on_drag_end<T: ScrollTarget>(
    target: T,
) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) {
    move |_, _, _| end_drag(&target)
}

fn end_drag(target: &impl ScrollTarget) {
    if target.drag().take().is_some() {
        target.drag_ended();
    }
}

/// The track and its thumb at the right edge, for content scrolled by `scroll`;
/// the caller places its top and height. `None` when the content fits.
pub(crate) fn track<T: ScrollTarget>(target: T, scroll: Pixels, cx: &App) -> Option<Div> {
    let m = target.metrics()?;
    let colors = cx.theme().colors();
    let thumb_top = px(m.thumb_top_for_scroll(scroll.as_f32()));
    let thumb_h = px(m.thumb_h);
    Some(
        div()
            .absolute()
            .right_0()
            .w(scrollbar_thickness())
            .bg(colors.element_background)
            .rounded(Radius::Full.pixels())
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                let click_y = event.position.y - target.viewport().top();
                target.drag_started();
                if click_y >= thumb_top && click_y <= thumb_top + thumb_h {
                    target.drag().set(Some(click_y - thumb_top));
                    return;
                }
                target.set_scroll(m.scroll_for_thumb_top(click_y - thumb_h / 2.0));
                target.drag().set(Some(thumb_h / 2.0));
                window.refresh();
            })
            .child(
                div()
                    .absolute()
                    .top(thumb_top)
                    .left_0()
                    .w_full()
                    .h(thumb_h)
                    .bg(colors.border)
                    .rounded(Radius::Full.pixels()),
            ),
    )
}

pub(crate) fn scrollbar_thickness() -> Pixels {
    dimension(|s| s.scrollbar_thickness)
}

/// Minimum thumb length as a fraction of the track, so the thumb stays grabbable.
const SCROLLBAR_MIN_THUMB_RATIO: f32 = 0.08;

/// Thumb sizing + bidirectional mapping between thumb-top and content scroll offset.
#[derive(Clone, Copy)]
pub(crate) struct ThumbMetrics {
    pub thumb_h: f32,
    pub travel: f32,
    pub max_scroll: f32,
}

impl ThumbMetrics {
    pub(crate) fn compute(viewport: Pixels, content: Pixels) -> Option<Self> {
        let viewport = viewport.as_f32();
        let content = content.as_f32();
        let max_scroll = content - viewport;
        if viewport <= 0.0 || max_scroll <= 0.0 {
            return None;
        }
        let ratio = (viewport / content).clamp(SCROLLBAR_MIN_THUMB_RATIO, 1.0);
        let thumb_h = viewport * ratio;
        let travel = (viewport - thumb_h).max(0.0);
        Some(Self {
            thumb_h,
            travel,
            max_scroll,
        })
    }

    pub(crate) fn thumb_top_for_scroll(&self, scroll: f32) -> f32 {
        let r = (scroll / self.max_scroll).clamp(0.0, 1.0);
        self.travel * r
    }

    pub(crate) fn scroll_for_thumb_top(&self, thumb_top: Pixels) -> Pixels {
        if self.travel <= 0.0 {
            return px(0.0);
        }
        px((thumb_top.as_f32() / self.travel).clamp(0.0, 1.0) * self.max_scroll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_returns_none_when_viewport_is_zero() {
        assert!(ThumbMetrics::compute(px(0.0), px(1000.0)).is_none());
    }

    #[test]
    fn compute_returns_none_when_content_fits_viewport() {
        // No overflow -> no scrollbar needed.
        assert!(ThumbMetrics::compute(px(500.0), px(500.0)).is_none());
        assert!(ThumbMetrics::compute(px(500.0), px(400.0)).is_none());
    }

    #[test]
    fn compute_sizes_thumb_proportionally_for_long_content() {
        // viewport = 200, content = 1000 -> ratio 0.2, thumb_h = 40.
        let m = ThumbMetrics::compute(px(200.0), px(1000.0)).unwrap();
        assert_eq!(m.thumb_h, 40.0);
        assert_eq!(m.travel, 160.0);
        assert_eq!(m.max_scroll, 800.0);
    }

    #[test]
    fn compute_enforces_minimum_thumb_ratio_for_very_long_content() {
        // viewport = 100, content = 100_000 -> natural ratio 0.001, floored
        // to SCROLLBAR_MIN_THUMB_RATIO (0.08) so the thumb stays grabbable.
        let m = ThumbMetrics::compute(px(100.0), px(100_000.0)).unwrap();
        assert_eq!(m.thumb_h, 100.0 * SCROLLBAR_MIN_THUMB_RATIO);
    }

    #[test]
    fn thumb_top_for_scroll_maps_extremes_to_track_ends() {
        let m = ThumbMetrics::compute(px(200.0), px(1000.0)).unwrap();
        assert_eq!(m.thumb_top_for_scroll(0.0), 0.0);
        assert_eq!(m.thumb_top_for_scroll(m.max_scroll), m.travel);
    }

    #[test]
    fn thumb_top_for_scroll_clamps_out_of_range_input() {
        let m = ThumbMetrics::compute(px(200.0), px(1000.0)).unwrap();
        assert_eq!(m.thumb_top_for_scroll(-100.0), 0.0);
        assert_eq!(m.thumb_top_for_scroll(m.max_scroll + 500.0), m.travel);
    }

    #[test]
    fn scroll_for_thumb_top_inverts_thumb_top_for_scroll() {
        let m = ThumbMetrics::compute(px(200.0), px(1000.0)).unwrap();
        for &s in &[0.0_f32, 100.0, 400.0, 800.0] {
            let thumb_top = px(m.thumb_top_for_scroll(s));
            let round_trip = m.scroll_for_thumb_top(thumb_top).as_f32();
            assert!(
                (round_trip - s).abs() < 1e-3,
                "scroll {s} round-tripped to {round_trip}"
            );
        }
    }

    #[test]
    fn scroll_for_thumb_top_clamps_out_of_range_input() {
        let m = ThumbMetrics::compute(px(200.0), px(1000.0)).unwrap();
        assert_eq!(m.scroll_for_thumb_top(px(-50.0)), px(0.0));
        let over = m.scroll_for_thumb_top(px(m.travel + 100.0));
        assert!((over.as_f32() - m.max_scroll).abs() < 1e-3);
    }
}
