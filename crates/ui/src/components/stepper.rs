//! Stepper - a compact numeric increment / decrement control.

use std::rc::Rc;

use crate::components::button::{ButtonCommon, ButtonLike, ButtonSize, ButtonStyle, IconButton};
use crate::theme::{Color, Radius, Spacing, dimension};
use gpui::{
    App, ClickEvent, ElementId, IntoElement, RenderOnce, SharedString, Styled, Window, div,
    prelude::*,
};

use crate::components::icon::{Icon, IconName, IconSize};
use crate::components::label::{Label, LabelCommon};
use crate::components::stack::h_flex;
use crate::theme::TextSize;
use crate::traits::handlers::F64Handler;
use crate::traits::{Clickable, Disableable};

/// A compact numeric control with decrement/increment buttons.
#[derive(IntoElement)]
#[must_use = "Stepper does nothing unless rendered"]
pub struct Stepper {
    id: ElementId,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    disabled: bool,
    label: Option<SharedString>,
    inline: bool,
    on_change: Option<F64Handler>,
}

impl Stepper {
    pub fn new(id: impl Into<ElementId>, value: f64) -> Self {
        Self {
            id: id.into(),
            value,
            min: f64::MIN,
            max: f64::MAX,
            step: 1.0,
            disabled: false,
            label: None,
            inline: false,
            on_change: None,
        }
    }

    pub fn min(mut self, min: f64) -> Self {
        self.min = min;
        self
    }

    pub fn max(mut self, max: f64) -> Self {
        self.max = max;
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Ghost buttons and no value, beside a slider that already shows it.
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }

    /// Register a change handler, invoked with the new value when +/- is clicked.
    pub fn on_change(mut self, handler: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Disableable for Stepper {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Stepper {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let label_color = if self.disabled {
            Color::Disabled
        } else {
            Color::Default
        };

        let at_min = self.value <= self.min;
        let at_max = self.value >= self.max;

        let btn_size = dimension(|s| s.control_small);

        let value_text = if self.step == self.step.round() {
            format!("{}", self.value as i64)
        } else {
            format!("{:.1}", self.value)
        };

        let step = |suffix: &str, name: &'static str, icon, delta: f64, enabled: bool| {
            let next = step_value(self.value, delta, self.min, self.max);
            let id = SharedString::from(format!("{}-{suffix}", self.id));
            let on_click = self.on_change.clone().map(|handler| {
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| handler(next, window, cx)
            });
            if self.inline {
                return IconButton::new(id, icon)
                    .aria_label(name)
                    .size(ButtonSize::Compact)
                    .disabled(!enabled)
                    .when_some(on_click, Clickable::on_click)
                    .into_any_element();
            }
            ButtonLike::new(id)
                .aria_label(name)
                .style(ButtonStyle::OutlinedGhost)
                .width(btn_size)
                .height(btn_size)
                .radius(Radius::XSmall.pixels())
                .disabled(!enabled)
                .child(Icon::new(icon).size(IconSize::XSmall).color(if enabled {
                    Color::Default
                } else {
                    Color::Disabled
                }))
                .when_some(on_click, Clickable::on_click)
                .into_any_element()
        };
        let dec = step(
            "dec",
            "Decrease",
            IconName::Dash,
            -self.step,
            !self.disabled && !at_min,
        );
        let inc = step(
            "inc",
            "Increase",
            IconName::Plus,
            self.step,
            !self.disabled && !at_max,
        );

        h_flex()
            .gap(Spacing::Medium.pixels())
            .items_center()
            .when_some(self.label, |this, label| {
                this.child(Label::new(label).size(TextSize::Small).color(label_color))
            })
            .child(
                h_flex()
                    .gap(Spacing::XXSmall.pixels())
                    .items_center()
                    .child(dec)
                    .when(!self.inline, |this| {
                        this.child(
                            div()
                                .min_w(dimension(|s| s.control_large))
                                .flex()
                                .justify_center()
                                .child(
                                    Label::new(value_text)
                                        .size(TextSize::Small)
                                        .color(label_color),
                                ),
                        )
                    })
                    .child(inc),
            )
    }
}

/// Apply a signed `delta` to `value` and clamp to `[min, max]`.
fn step_value(value: f64, delta: f64, min: f64, max: f64) -> f64 {
    (value + delta).clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn increment_within_range() {
        assert_eq!(step_value(5.0, 1.0, 0.0, 10.0), 6.0);
    }

    #[test]
    fn decrement_within_range() {
        assert_eq!(step_value(5.0, -1.0, 0.0, 10.0), 4.0);
    }

    #[test]
    fn increment_past_max_clamps_to_max() {
        assert_eq!(step_value(9.5, 1.0, 0.0, 10.0), 10.0);
    }

    #[test]
    fn decrement_past_min_clamps_to_min() {
        assert_eq!(step_value(0.5, -1.0, 0.0, 10.0), 0.0);
    }

    #[test]
    fn at_max_no_overshoot() {
        assert_eq!(step_value(10.0, 1.0, 0.0, 10.0), 10.0);
    }

    #[test]
    fn at_min_no_undershoot() {
        assert_eq!(step_value(0.0, -1.0, 0.0, 10.0), 0.0);
    }

    #[test]
    fn negative_range_clamps_both_ends() {
        assert_eq!(step_value(-5.0, -10.0, -10.0, 0.0), -10.0);
        assert_eq!(step_value(-5.0, 10.0, -10.0, 0.0), 0.0);
    }

    #[test]
    fn fractional_step_preserved() {
        let v = step_value(1.0, 0.25, 0.0, 10.0);
        assert!((v - 1.25).abs() < f64::EPSILON);
    }
}
