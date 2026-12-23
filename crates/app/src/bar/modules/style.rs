//! Content helpers for bar widgets that need service data; the drawing is
//! in `ui::patterns::bar::parts`.

use gpui::{App, ClickEvent, Div, ElementId, Pixels, ScrollDelta, Window, px};
use services::UPowerData;
use ui::patterns::BarCtx;
use ui::patterns::bar::parts;
use ui::{ButtonCommon, ButtonLike, ButtonStyle, Clickable};

/// The click target a widget wraps its part in.
pub fn button(
    id: impl Into<ElementId>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> ButtonLike {
    ButtonLike::new(id)
        .style(ButtonStyle::Transparent)
        .no_focus()
        .on_click(on_click)
}

/// The lines gpui counts for one wheel notch, and the touchpad distance that
/// does the same: 30 units of the compositor, which gpui multiplies by 3 on
/// Wayland. Input units, not layout.
const NOTCH_LINES: f32 = 3.;
const NOTCH_DISTANCE: Pixels = px(90.);

/// Adds scroll events up to whole notches: a touchpad and a high-resolution
/// wheel send parts of one.
#[derive(Default)]
pub struct ScrollNotches {
    part: f32,
}

impl ScrollNotches {
    /// The notches that `delta` completes, positive for up.
    pub fn add(&mut self, delta: &ScrollDelta) -> i32 {
        let part = match delta {
            ScrollDelta::Lines(lines) => lines.y / NOTCH_LINES,
            ScrollDelta::Pixels(distance) => distance.y / NOTCH_DISTANCE,
        };
        if part * self.part < 0. {
            self.part = 0.;
        }
        self.part += part;
        let notches = self.part.trunc();
        self.part -= notches;
        notches as i32
    }
}

/// `62%` on a horizontal bar, `62` on a vertical one.
pub fn compact_percent(ctx: &BarCtx, value: u32) -> String {
    if ctx.vertical {
        value.to_string()
    } else {
        ui::format::percent(value)
    }
}

/// The battery block of the status island, or `None` without a battery.
pub fn battery(
    ctx: &BarCtx,
    upower: &UPowerData,
    show_icon: bool,
    show_percentage: bool,
) -> Option<Div> {
    let battery = upower.battery.as_ref()?;
    let profile = crate::status::icons::power_profile_badge(upower.power_profile);
    let charge = show_percentage.then(|| compact_percent(ctx, battery.percentage.into()).into());
    let icon = show_icon.then(|| crate::status::icons::battery_data_icon(Some(battery)));
    let level = crate::status::battery(battery.level());
    Some(parts::battery(ctx, profile, icon, charge, level))
}

/// `text` cut to at most `max_chars` characters at a word boundary, with an
/// ellipsis. The cut falls back to mid-word when the last boundary would
/// drop more than half the room.
pub fn fit_words(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    if max_chars == 0 || text.chars().count() <= max_chars {
        return text.to_string();
    }
    let room = max_chars.saturating_sub(1);
    let hard: String = text.chars().take(room).collect();
    let cut = match hard.rfind(char::is_whitespace) {
        Some(at) if at >= room / 2 => hard[..at].trim_end(),
        _ => hard.as_str(),
    };
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::{NOTCH_DISTANCE, NOTCH_LINES, ScrollNotches, fit_words};
    use gpui::{Pixels, ScrollDelta, point, px};

    #[test]
    fn scroll_events_add_up_to_notches() {
        let lines = |y| ScrollDelta::Lines(point(0., y));
        let distance = |y: Pixels| ScrollDelta::Pixels(point(px(0.), y));

        let mut wheel = ScrollNotches::default();
        assert_eq!(wheel.add(&lines(NOTCH_LINES)), 1);
        assert_eq!(wheel.add(&lines(-NOTCH_LINES)), -1);
        assert_eq!(wheel.add(&lines(2. * NOTCH_LINES)), 2);
        let parts: Vec<i32> = (0..8)
            .map(|_| wheel.add(&lines(NOTCH_LINES / 8.)))
            .collect();
        assert_eq!(parts, [0, 0, 0, 0, 0, 0, 0, 1]);

        let mut touchpad = ScrollNotches::default();
        assert_eq!(touchpad.add(&distance(NOTCH_DISTANCE * 0.75)), 0);
        assert_eq!(touchpad.add(&distance(NOTCH_DISTANCE * 0.5)), 1);
        // A turn starts again from nothing.
        assert_eq!(touchpad.add(&distance(NOTCH_DISTANCE * -0.75)), 0);
        assert_eq!(touchpad.add(&distance(NOTCH_DISTANCE * -0.25)), -1);
    }

    #[test]
    fn fit_words_cuts_between_words() {
        assert_eq!(
            fit_words("Strawberry Fields Forever", 40),
            "Strawberry Fields Forever"
        );
        assert_eq!(
            fit_words("Strawberry Fields Forever", 20),
            "Strawberry Fields…"
        );
        assert_eq!(fit_words("Strawberry Fields Forever", 12), "Strawberry…");
        // One long word: no boundary worth keeping, so cut it.
        assert_eq!(fit_words("Antidisestablishmentarianism", 10), "Antidises…");
        assert_eq!(fit_words("  padded  ", 10), "padded");
        assert_eq!(fit_words("anything", 0), "anything");
    }
}
