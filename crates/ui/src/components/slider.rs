//! Slider - a draggable range input for selecting a numeric value.
//!
//! The parent owns the committed value; the slider keeps the in-drag value
//! element-local so the thumb renders optimistically instead of lagging a
//! slow handler (subprocess, D-Bus round-trip). Dragging goes through gpui's
//! drag system rather than `on_mouse_move`, which stops firing once the
//! pointer leaves the hitbox.

use std::rc::Rc;

use crate::theme::{ActiveTheme, Color, Radius, Spacing, TextRole, dimension, motion};
use gpui::{
    AccessibleAction, AnimationExt as _, App, Bounds, DragMoveEvent, ElementId, EntityId,
    IntoElement, MouseButton, MouseUpEvent, Pixels, Render, RenderOnce, Role, SharedString,
    SpringPlayback, Styled, Window, div, prelude::*, relative,
};

use crate::components::focus;
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;
use crate::theme::TextSize;
use crate::traits::{Disableable, StyledExt};

/// Lets the thumb and the value react to the slider hover.
const SLIDER_GROUP: &str = "ui_slider";
use crate::traits::handlers::F32Handler;

/// Drag payload identifying which slider is being dragged, so a drag started
/// on one slider can't drive another one on the same screen.
#[derive(Clone, Render)]
pub struct SliderDrag(EntityId);

/// The value currently under the cursor, or `None` when not dragging.
///
/// Held per-element via [`Window::use_keyed_state`] so the thumb can render
/// ahead of the owner's committed value.
#[derive(Default)]
struct DragValue(Option<f32>);

/// A horizontal slider for selecting a numeric value within a range.
#[derive(IntoElement)]
#[must_use = "Slider does nothing unless rendered"]
pub struct Slider {
    id: ElementId,
    value: f32,
    min: f32,
    max: f32,
    step: Option<f32>,
    disabled: bool,
    label: Option<SharedString>,
    show_value: bool,
    unit: SharedString,
    muted: bool,
    name: Option<SharedString>,
    on_change: Option<F32Handler>,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value,
            min: 0.0,
            max: 100.0,
            step: None,
            disabled: false,
            label: None,
            show_value: false,
            unit: SharedString::default(),
            muted: false,
            name: None,
            on_change: None,
        }
    }

    pub fn min(mut self, min: f32) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f32) -> Self {
        self.max = max;
        self
    }

    pub fn step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Show the current numeric value next to the slider.
    pub fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    pub fn unit(mut self, unit: impl Into<SharedString>) -> Self {
        self.unit = unit.into();
        self
    }

    /// The name a screen reader says, for a slider with no label.
    pub fn aria_label(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// Register a change handler, invoked with the new value when dragged.
    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Disableable for Slider {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // An in-progress drag wins over the owner's value, so the thumb
        // tracks the cursor even while the handler is still in flight.
        let drag_value = window.use_keyed_state((self.id.clone(), "slider-drag"), cx, |_, _| {
            DragValue::default()
        });
        let drag = drag_value.read(cx).0;
        let displayed = drag.unwrap_or(self.value);
        let colors = *cx.theme().colors();

        let range = self.max - self.min;
        let fraction = if range > 0.0 {
            ((displayed - self.min) / range).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let track_bg = colors.text_disabled;
        let fill_bg = if self.disabled || self.muted {
            colors.text_muted
        } else {
            colors.accent
        };
        let label_color = if self.disabled {
            Color::Disabled
        } else {
            Color::Default
        };
        let value_color = if self.disabled || self.muted {
            colors.text_disabled
        } else {
            colors.text_muted
        };

        let disabled = self.disabled;
        let track_height = dimension(|s| s.track_thickness);
        let thumb_size = dimension(|s| s.slider_thumb);

        // Capture the track bounds during paint so the click handler can
        // compute a value from the pointer's X position.
        let track_bounds = crate::BoundsSlot::default();

        // The interaction area is intentionally taller than the visual track
        // so the user can drag vertically without losing the cursor - same
        // approach as HTML <input type="range">.
        let track = div()
            .id(self.id.clone())
            .w_full()
            .h(dimension(|s| s.slider_height))
            // The corner of the focus ring.
            .rounded(Radius::Small.pixels())
            .flex()
            .items_center()
            .child(
                div()
                    .w_full()
                    .h(track_height)
                    .rounded(track_height / 2.)
                    .bg(track_bg)
                    .relative()
                    .child(crate::bounds_of(&track_bounds))
                    // Filled portion
                    // A value set from outside springs; a drag stays on the pointer.
                    .with_spring(
                        (self.id.clone(), "fill"),
                        motion::spring_to(motion::Transition::Value, motion::snappy(), fraction)
                            .playback(if drag.is_some() {
                                SpringPlayback::Completed
                            } else {
                                motion::Transition::Value.playback()
                            }),
                        move |this, fraction| {
                            this.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .h_full()
                                    .w(relative(fraction))
                                    .rounded_l(track_height / 2.)
                                    .bg(fill_bg)
                                    .debug_selector(|| "slider-fill".into()),
                            )
                            .when(!disabled, |this| {
                                this.child(
                                    div()
                                        .absolute()
                                        .top(-(thumb_size - track_height) / 2.0)
                                        .left(relative(fraction))
                                        .ml(-thumb_size / 2.0)
                                        .size(thumb_size)
                                        .rounded(Radius::Full.pixels())
                                        .bg(colors.text)
                                        .cursor_pointer()
                                        .invisible()
                                        .group_hover(SLIDER_GROUP, |s| s.visible()),
                                )
                            })
                        },
                    ),
            )
            .when_some(
                (!self.disabled).then_some(self.on_change).flatten(),
                |this, handler| {
                    let min = self.min;
                    let max = self.max;
                    let step = self.step;
                    let drag_id = drag_value.entity_id();

                    let value_at = move |pos_x: Pixels, bounds: Bounds<Pixels>| {
                        value_from_position(pos_x, bounds, min, max, step)
                    };

                    let name = self.name.or_else(|| self.label.clone());
                    let nudge = key_step(min, max, step);
                    let step_by = {
                        let handler = handler.clone();
                        move |by: f32, window: &mut Window, cx: &mut App| {
                            handler((displayed + by).clamp(min, max), window, cx)
                        }
                    };
                    let (on_key, on_increment, on_decrement) =
                        (step_by.clone(), step_by.clone(), step_by);

                    let down_bounds = track_bounds.clone();
                    let move_bounds = track_bounds;
                    let down_handler = handler.clone();
                    let down_state = drag_value.clone();
                    let move_state = drag_value.clone();
                    // Drop back to the owner's value once the drag ends.
                    let end = move |_: &MouseUpEvent, _: &mut Window, cx: &mut App| {
                        drag_value.update(cx, |state, cx| {
                            if state.0.take().is_some() {
                                cx.notify();
                            }
                        });
                    };

                    focus::control(this, Role::Slider, name, window, cx)
                        .aria_numeric_value(displayed.into())
                        .aria_min_numeric_value(min.into())
                        .aria_max_numeric_value(max.into())
                        .aria_numeric_value_step(nudge.into())
                        .on_key_down(move |event, window, cx| {
                            let by = match event.keystroke.key.as_str() {
                                _ if event.keystroke.modifiers.modified() => return,
                                "left" => -nudge,
                                "right" => nudge,
                                _ => return,
                            };
                            cx.stop_propagation();
                            on_key(by, window, cx);
                        })
                        .on_a11y_action(AccessibleAction::Increment, move |_, window, cx| {
                            on_increment(nudge, window, cx)
                        })
                        .on_a11y_action(AccessibleAction::Decrement, move |_, window, cx| {
                            on_decrement(-nudge, window, cx)
                        })
                        // Click anywhere on the track to jump there.
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            let val =
                                value_at(event.position.x, down_bounds.get().unwrap_or_default());
                            down_state.update(cx, |state, cx| {
                                state.0 = Some(val);
                                cx.notify();
                            });
                            down_handler(val, window, cx);
                        })
                        // gpui's drag system keeps delivering moves after the
                        // pointer leaves the track, unlike `on_mouse_move`.
                        .on_drag(SliderDrag(drag_id), |drag, _, _, cx| {
                            cx.stop_propagation();
                            cx.new(|_| drag.clone())
                        })
                        .on_drag_move(move |event: &DragMoveEvent<SliderDrag>, window, cx| {
                            if event.drag(cx).0 != drag_id {
                                return;
                            }
                            let val = value_at(
                                event.event.position.x,
                                move_bounds.get().unwrap_or_default(),
                            );
                            // A drag delivers many more moves than distinct
                            // stepped values, and handlers are often
                            // expensive (a subprocess, a D-Bus round-trip), so
                            // only fire when the value actually changes.
                            let changed = move_state.update(cx, |state, cx| {
                                if state.0 == Some(val) {
                                    return false;
                                }
                                state.0 = Some(val);
                                cx.notify();
                                true
                            });
                            if changed {
                                handler(val, window, cx);
                            }
                        })
                        .on_mouse_up(MouseButton::Left, end.clone())
                        .on_mouse_up_out(MouseButton::Left, end)
                },
            );

        let value_label = self.show_value.then(|| {
            let text = if self.step.is_some_and(|s| s == s.round()) {
                if self.unit == "%" {
                    crate::format::percent(displayed)
                } else {
                    // `+ 0.0` turns -0 into 0.
                    format!("{}{}", displayed.round() + 0.0, self.unit)
                }
            } else {
                format!("{:.1}{}", displayed, self.unit)
            };
            let hover_color = colors.text;
            div()
                .flex_none()
                .min_w(dimension(|s| s.control_large))
                .text_right()
                .text_role(TextRole::DataSm)
                .text_color(value_color)
                .when(!self.disabled && !self.muted, |this| {
                    this.group_hover(SLIDER_GROUP, move |s| s.text_color(hover_color))
                })
                .child(text)
        });

        h_flex()
            .group(SLIDER_GROUP)
            .gap(Spacing::Medium.pixels())
            .w_full()
            .when_some(self.label, |this, label| {
                this.child(Label::new(label).size(TextSize::Small).color(label_color))
            })
            .child(track)
            .when_some(value_label, |this, label| this.child(label))
    }
}

/// Map a pointer X position to a slider value, given the track's bounds.
fn value_from_position(
    pos_x: Pixels,
    bounds: Bounds<Pixels>,
    min: f32,
    max: f32,
    step: Option<f32>,
) -> f32 {
    let width = bounds.size.width;
    let frac = if width > Pixels::ZERO {
        ((pos_x - bounds.origin.x) / width).clamp(0.0, 1.0)
    } else {
        0.0
    };
    value_from_fraction(frac, min, max, step)
}

/// What one arrow key moves: 5% of the range, or a whole `step` if it is more.
fn key_step(min: f32, max: f32, step: Option<f32>) -> f32 {
    let by = (max - min) * 0.05;
    match step.filter(|step| *step > 0.) {
        Some(step) => (by / step).round().max(1.) * step,
        None => by,
    }
}

/// Map a 0..=1 track fraction to a clamped, step-snapped slider value.
fn value_from_fraction(frac: f32, min: f32, max: f32, step: Option<f32>) -> f32 {
    let range = max - min;
    let mut val = min + frac * range;
    if let Some(s) = step
        && s > 0.0
    {
        val = (val / s).round() * s;
    }
    val.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, Modifiers, TestAppContext, point, px, size};

    struct Owner(f32);

    impl Render for Owner {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .p(px(100.))
                .w(px(400.))
                .child(Slider::new("level", self.0).on_change(|_, _, _| {}))
        }
    }

    /// The width of the fill after a drag that ends at `y`, once the owner
    /// sets another value.
    fn fill_after_release(y: f32, cx: &mut TestAppContext) -> (Pixels, Pixels) {
        cx.update(|cx| {
            let mut theme = crate::Theme::default();
            theme.animations = false;
            crate::Theme::set(theme, cx);
        });
        let (owner, cx) = cx.add_window_view(|_, _| Owner(40.));
        let at = |x: f32, y: f32| point(px(x), px(y));
        cx.simulate_mouse_down(at(180., 108.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(at(220., 108.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(at(240., y), MouseButton::Left, Modifiers::none());
        let dragged = cx.debug_bounds("slider-fill").unwrap().size.width;
        cx.simulate_mouse_up(at(240., y), MouseButton::Left, Modifiers::none());
        owner.update(cx, |owner, cx| {
            owner.0 = 10.;
            cx.notify();
        });
        cx.run_until_parked();
        (dragged, cx.debug_bounds("slider-fill").unwrap().size.width)
    }

    #[gpui::test]
    fn a_release_ends_the_drag_wherever_the_pointer_is(cx: &mut TestAppContext) {
        assert_eq!(fill_after_release(108., cx), (px(140.), px(20.)));
        assert_eq!(fill_after_release(300., cx), (px(140.), px(20.)));
    }

    #[test]
    fn zero_fraction_returns_min() {
        assert_eq!(value_from_fraction(0.0, 0.0, 100.0, None), 0.0);
    }

    #[test]
    fn full_fraction_returns_max() {
        assert_eq!(value_from_fraction(1.0, 0.0, 100.0, None), 100.0);
    }

    #[test]
    fn mid_fraction_returns_midpoint() {
        assert_eq!(value_from_fraction(0.5, 0.0, 100.0, None), 50.0);
    }

    #[test]
    fn step_snaps_to_nearest_increment() {
        assert_eq!(value_from_fraction(0.27, 0.0, 100.0, Some(10.0)), 30.0);
        assert_eq!(value_from_fraction(0.22, 0.0, 100.0, Some(10.0)), 20.0);
    }

    #[test]
    fn step_rounding_stays_within_range() {
        // A step that doesn't divide the range evenly: rounding could push
        // the value past `max`, so clamp catches it.
        let val = value_from_fraction(1.0, 0.0, 100.0, Some(30.0));
        assert!(val <= 100.0);
    }

    #[test]
    fn negative_range_reversed_bounds_still_clamp() {
        let val = value_from_fraction(0.5, -50.0, 50.0, None);
        assert_eq!(val, 0.0);
    }

    #[test]
    fn zero_range_returns_min() {
        assert_eq!(value_from_fraction(0.5, 42.0, 42.0, None), 42.0);
    }

    fn track(origin_x: f32, width: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(origin_x), px(0.0)),
            size: size(px(width), px(4.0)),
        }
    }

    #[test]
    fn position_maps_across_the_track() {
        let b = track(100.0, 200.0);
        assert_eq!(value_from_position(px(100.0), b, 0.0, 100.0, None), 0.0);
        assert_eq!(value_from_position(px(200.0), b, 0.0, 100.0, None), 50.0);
        assert_eq!(value_from_position(px(300.0), b, 0.0, 100.0, None), 100.0);
    }

    /// The reason the drag goes through gpui's drag system: the pointer
    /// routinely leaves the track when a user slams a slider to an end, and
    /// those positions must pin rather than extrapolate.
    #[test]
    fn position_outside_the_track_pins_to_the_ends() {
        let b = track(100.0, 200.0);
        assert_eq!(value_from_position(px(-500.0), b, 0.0, 100.0, None), 0.0);
        assert_eq!(value_from_position(px(9999.0), b, 0.0, 100.0, None), 100.0);
    }

    #[test]
    fn zero_width_track_does_not_divide_by_zero() {
        let val = value_from_position(px(50.0), track(0.0, 0.0), 0.0, 100.0, None);
        assert!(val.is_finite());
    }

    #[test]
    fn an_arrow_moves_whole_steps_of_a_twentieth() {
        assert_eq!(key_step(0., 100., Some(1.)), 5.);
        assert_eq!(key_step(0., 100., None), 5.);
        assert_eq!(key_step(0., 100., Some(2.)), 6.);
        assert_eq!(key_step(0., 10., Some(1.)), 1.);
        assert_eq!(key_step(0., 1., Some(0.)), 0.05);
    }

    #[test]
    fn invalid_step_ignored() {
        // Step <= 0 should not divide-by-zero; it's simply ignored.
        assert_eq!(value_from_fraction(0.5, 0.0, 100.0, Some(0.0)), 50.0);
    }
}
