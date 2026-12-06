//! Progress indicators - [`ProgressBar`] (track and meter) and [`CircularProgress`].

use std::f32::consts::PI;

use crate::theme::{ActiveTheme, dimension, motion};
use gpui::{
    AnimationExt as _, App, ElementId, Hsla, IntoElement, PathBuilder, PathStyle, Pixels,
    RenderOnce, StrokeOptions, Styled, Window, canvas, div, point, prelude::*, px, relative,
};
use lyon::tessellation::LineCap;

// -------------------- ProgressBar --------------------

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ProgressTone {
    #[default]
    Accent,
    Warning,
    Error,
    Muted,
    Success,
}

#[derive(IntoElement)]
#[must_use = "ProgressBar does nothing unless rendered"]
pub struct ProgressBar {
    id: Option<ElementId>,
    value: f32,
    max_value: f32,
    tone: ProgressTone,
    vertical: bool,
    thickness: Pixels,
    length: Option<Pixels>,
    bg_color: Option<Hsla>,
    fg_color: Option<Hsla>,
}

impl ProgressBar {
    pub fn new(value: f32, max_value: f32) -> Self {
        Self {
            id: None,
            value,
            max_value,
            tone: ProgressTone::default(),
            vertical: false,
            thickness: dimension(|s| s.track_thickness),
            length: None,
            bg_color: None,
            fg_color: None,
        }
    }

    pub fn meter(value: f32, max_value: f32) -> Self {
        let level = value / max_value;
        let tone = if level > 0.8 {
            ProgressTone::Error
        } else if level >= 0.5 {
            ProgressTone::Accent
        } else {
            ProgressTone::Success
        };
        Self::new(value, max_value)
            .tone(tone)
            .length(dimension(|s| s.meter_length))
    }

    /// Springs the level to each new value; without an id it jumps.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn value(mut self, value: f32) -> Self {
        self.value = value;
        self
    }

    pub fn max_value(mut self, max_value: f32) -> Self {
        self.max_value = max_value;
        self
    }

    pub fn tone(mut self, tone: ProgressTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    pub fn thickness(mut self, thickness: Pixels) -> Self {
        self.thickness = thickness;
        self
    }

    pub fn length(mut self, length: Pixels) -> Self {
        self.length = Some(length);
        self
    }

    pub fn bg_color(mut self, color: Hsla) -> Self {
        self.bg_color = Some(color);
        self
    }

    pub fn fg_color(mut self, color: Hsla) -> Self {
        self.fg_color = Some(color);
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let tone = if self.value > self.max_value {
            ProgressTone::Warning
        } else {
            self.tone
        };
        let fg = self.fg_color.unwrap_or(match tone {
            ProgressTone::Accent => colors.accent,
            ProgressTone::Warning => colors.status.warning,
            ProgressTone::Error => colors.status.error,
            ProgressTone::Muted => colors.text_muted,
            ProgressTone::Success => colors.status.success,
        });
        let level = (self.value / self.max_value).clamp(0.0, 1.0);
        let vertical = self.vertical;
        let fill = move |level: f32| {
            let fill = div().flex_none().bg(fg);
            if vertical {
                fill.w_full().h(relative(level))
            } else {
                fill.h_full().w(relative(level))
            }
        };

        let track = div()
            .flex()
            .overflow_hidden()
            .rounded(self.thickness / 2.)
            .bg(self.bg_color.unwrap_or(colors.text_disabled))
            .map(|this| {
                if self.vertical {
                    this.flex_col()
                        .justify_end()
                        .w(self.thickness)
                        .map(|this| match self.length {
                            Some(length) => this.h(length),
                            None => this.h_full(),
                        })
                } else {
                    this.h(self.thickness).map(|this| match self.length {
                        Some(length) => this.w(length),
                        None => this.w_full(),
                    })
                }
            });
        match self.id {
            Some(id) => track
                .with_spring(
                    id,
                    motion::spring(motion::Transition::Value, motion::snappy()).to(level),
                    move |track, level| track.child(fill(level)),
                )
                .into_any_element(),
            None => track.child(fill(level)).into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_tone_follows_the_level() {
        assert_eq!(ProgressBar::meter(30., 100.).tone, ProgressTone::Success);
        assert_eq!(ProgressBar::meter(60., 100.).tone, ProgressTone::Accent);
        assert_eq!(ProgressBar::meter(90., 100.).tone, ProgressTone::Error);
    }
}

// -------------------- CircularProgress --------------------

/// A circular progress indicator that draws an arc from the top, clockwise.
#[derive(IntoElement)]
#[must_use = "CircularProgress does nothing unless rendered"]
pub struct CircularProgress {
    value: f32,
    max_value: f32,
    size: Pixels,
    stroke_width: Pixels,
    bg_color: Option<Hsla>,
    progress_color: Option<Hsla>,
}

impl CircularProgress {
    pub fn new(value: f32, max_value: f32, size: Pixels) -> Self {
        Self {
            value,
            max_value,
            size,
            stroke_width: px(4.0),
            bg_color: None,
            progress_color: None,
        }
    }

    pub fn stroke_width(mut self, stroke_width: Pixels) -> Self {
        self.stroke_width = stroke_width;
        self
    }

    pub fn bg_color(mut self, color: Hsla) -> Self {
        self.bg_color = Some(color);
        self
    }

    pub fn progress_color(mut self, color: Hsla) -> Self {
        self.progress_color = Some(color);
        self
    }
}

impl RenderOnce for CircularProgress {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let bg_color = self.bg_color.unwrap_or(colors.border_variant);
        let progress_color = self.progress_color.unwrap_or(colors.status.info);
        let value = self.value;
        let max_value = self.max_value;
        let size = self.size;
        let stroke_width = self.stroke_width;

        canvas(
            |_, _, _| {},
            move |bounds, _, window, _cx| {
                let center_x = bounds.origin.x + bounds.size.width / 2.0;
                let center_y = bounds.origin.y + bounds.size.height / 2.0;
                let radius = (size / 2.0) - stroke_width;

                // Background circle
                let mut bg_builder = PathBuilder::stroke(stroke_width);
                bg_builder.move_to(point(center_x + radius, center_y));
                bg_builder.arc_to(
                    point(radius, radius),
                    px(0.),
                    false,
                    true,
                    point(center_x - radius, center_y),
                );
                bg_builder.arc_to(
                    point(radius, radius),
                    px(0.),
                    false,
                    true,
                    point(center_x + radius, center_y),
                );
                bg_builder.close();
                if let Ok(path) = bg_builder.build() {
                    window.paint_path(path, bg_color);
                }

                // Progress arc - rounded caps so the leading/trailing ends of
                // a partial arc look like SVG `stroke-linecap="round"`.
                let progress = (value / max_value).clamp(0.0, 1.0);
                if progress > 0.0 {
                    let stroke_opts = StrokeOptions::default()
                        .with_line_width(f32::from(stroke_width))
                        .with_start_cap(LineCap::Round)
                        .with_end_cap(LineCap::Round);
                    let mut pb = PathBuilder::default().with_style(PathStyle::Stroke(stroke_opts));

                    if progress >= 0.999 {
                        pb.move_to(point(center_x + radius, center_y));
                        pb.arc_to(
                            point(radius, radius),
                            px(0.),
                            false,
                            true,
                            point(center_x - radius, center_y),
                        );
                        pb.arc_to(
                            point(radius, radius),
                            px(0.),
                            false,
                            true,
                            point(center_x + radius, center_y),
                        );
                        pb.close();
                    } else {
                        let start_x = center_x;
                        let start_y = center_y - radius;
                        pb.move_to(point(start_x, start_y));

                        let angle = -PI / 2.0 + (progress * 2.0 * PI);
                        let end_x = center_x + radius * angle.cos();
                        let end_y = center_y + radius * angle.sin();

                        pb.arc_to(
                            point(radius, radius),
                            px(0.),
                            progress > 0.5,
                            true,
                            point(end_x, end_y),
                        );
                    }

                    if let Ok(path) = pb.build() {
                        window.paint_path(path, progress_color);
                    }
                }
            },
        )
        .size(size)
    }
}
