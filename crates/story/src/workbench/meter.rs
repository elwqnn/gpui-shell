//! The motion meter readout: how many transitions run at once and how long
//! the last interaction moved.

use std::time::Duration;

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window};
use ui::motion::meter;
use ui::*;

pub struct Meter {
    reading: meter::Reading,
}

impl Meter {
    pub fn new(cx: &mut Context<Self>) -> Self {
        meter::set_enabled(true);
        // Polled, so a frame that animates never pays for the readout.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let reading = meter::read();
                let alive = this.update(cx, |this, cx| {
                    if this.reading != reading {
                        this.reading = reading;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            reading: meter::Reading::default(),
        }
    }
}

impl Render for Meter {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let r = self.reading;
        let last = r
            .last
            .map_or("-".to_string(), |d| format!("{} ms", d.as_millis()));
        h_flex()
            .gap(Spacing::Medium.pixels())
            .child(
                Label::new(format!("moving {}", r.running))
                    .size(TextSize::Small)
                    .color(if r.running > 0 {
                        Color::Accent
                    } else {
                        Color::Muted
                    }),
            )
            .child(
                Label::new(format!("peak {}", r.peak))
                    .size(TextSize::Small)
                    .color(Color::Muted),
            )
            .child(
                Label::new(format!("last {last}"))
                    .size(TextSize::Small)
                    .color(Color::Muted),
            )
    }
}
