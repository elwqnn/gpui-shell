//! Clock widget that displays the current date and time, and opens a calendar.

mod config;
pub use config::ClockConfig;

mod panel;
use panel::CalendarPanel;

use chrono::{DateTime, Local};
use gpui::{AnyElement, App, ClickEvent, Context, Pixels, Point, Window, prelude::*};
use std::fmt::Write as _;
use std::time::Duration;
use ui::IconName;

use ui::patterns::Chrome;
use ui::patterns::bar::parts;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::ActiveConfig;
use crate::launcher::modules::config::schema::Field;
use crate::windows::{PanelAnchor, PanelId, ShellWindows};

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "Clock",
            aliases: &[],
            label: "Clock",
            description: "Current time and date; opens a calendar.",
            icon: IconName::Clock,
        },
        |cx| boxed(cx, Clock::new),
    )
    .settings(|label| Field::nested("clock", label, |m| &m.clock, |m| &mut m.clock))
}

/// Shown when the configured format is not valid strftime.
const FALLBACK_FORMAT: &str = "%H:%M";

/// Time left in the current wall-clock second, so ticks do not drift.
fn until_next_second() -> Duration {
    let nanos = u64::from(Local::now().timestamp_subsec_nanos()) % 1_000_000_000;
    Duration::from_nanos(1_000_000_000 - nanos)
}

/// chrono's `to_string()` panics on a bad specifier; `write!` returns `Err`.
fn format_at(now: DateTime<Local>, format: &str) -> String {
    let mut out = String::new();
    if write!(out, "{}", now.format(format)).is_err() {
        out.clear();
        let _ = write!(out, "{}", now.format(FALLBACK_FORMAT));
    }
    out
}

/// A clock widget that redraws when its text changes.
pub struct Clock {
    /// The widget, so the calendar opens centred on it.
    bounds: ui::BoundsSlot,
}

impl Clock {
    /// Create a new clock widget that auto-updates.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut shown = Vec::new();
        crate::task::every(cx, until_next_second, move |_, cx| {
            // Notify only on new text: a format without seconds redraws once a minute.
            let bar = &cx.config().bar;
            let clock = &bar.modules.clock;
            let text = if bar.is_vertical() {
                Self::lines(&clock.format_vertical, &clock.format_horizontal)
            } else {
                vec![Self::formatted(&clock.format_horizontal)]
            };
            if text != shown {
                shown = text;
                cx.notify();
            }
        });

        Clock {
            bounds: Default::default(),
        }
    }

    fn toggle_panel(&self, at: Point<Pixels>, window: &Window, cx: &mut App) {
        ShellWindows::toggle_panel(
            cx,
            window,
            PanelId::Calendar,
            self.bounds
                .get()
                .map_or(PanelAnchor::Click(at), PanelAnchor::centre),
            ui::patterns::calendar::panel_size,
            CalendarPanel::new,
        );
    }

    fn button(
        &self,
        ctx: &BarCtx,
        lines: &[String],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        ShellWindows::anchor_panel(
            cx,
            window,
            PanelId::Calendar,
            &self.bounds,
            PanelAnchor::centre,
        );
        style::button(
            "clock",
            cx.listener(|this, event: &ClickEvent, window, cx| {
                this.toggle_panel(event.position(), window, cx);
            }),
        )
        .child(parts::clock(ctx, lines))
        .child(ui::bounds_of(&self.bounds))
        .into_any_element()
    }

    fn formatted(format: &str) -> String {
        format_at(Local::now(), format)
    }

    /// One entry per non-empty line of the vertical format, falling back to
    /// the horizontal format when it yields nothing.
    fn lines(vertical_format: &str, horizontal_fallback: &str) -> Vec<String> {
        let lines: Vec<String> = Self::formatted(vertical_format)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            vec![Self::formatted(horizontal_fallback)]
        } else {
            lines
        }
    }
}

/// Toggle the calendar from outside the bar (`gpuishell --toggle`).
pub fn toggle_panel(cx: &mut App) {
    ShellWindows::toggle_panel_from_bar(
        cx,
        PanelId::Calendar,
        ui::patterns::calendar::panel_size,
        CalendarPanel::new,
    );
}

impl BarWidget for Clock {
    fn chrome(&self) -> Chrome {
        Chrome::CLOCK
    }

    fn render(&mut self, ctx: &BarCtx, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.render_horizontal(ctx, window, cx)
    }

    fn render_vertical(
        &mut self,
        ctx: &BarCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let config = &cx.config().bar.modules.clock;
        let lines = Self::lines(&config.format_vertical, &config.format_horizontal);
        self.button(ctx, &lines, window, cx)
    }

    fn render_horizontal(
        &mut self,
        ctx: &BarCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let config = &cx.config().bar.modules.clock;
        let text = vec![Self::formatted(&config.format_horizontal)];
        self.button(ctx, &text, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn bad_format_falls_back_instead_of_panicking() {
        let t = Local.with_ymd_and_hms(2024, 1, 2, 3, 4, 5).unwrap();
        assert_eq!(format_at(t, "%Q"), "03:04");
        assert_eq!(format_at(t, "%H:%M"), "03:04");
        assert_eq!(format_at(t, "%S"), "05");
        assert_eq!(Clock::lines("%Q", "%H").len(), 1);
    }

    #[test]
    fn tick_lands_inside_the_next_second() {
        let delay = until_next_second();
        assert!(delay > Duration::ZERO && delay <= Duration::from_secs(1));
    }
}
