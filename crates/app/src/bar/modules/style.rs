//! Content helpers for bar widgets that need service data; the drawing is
//! in `ui::patterns::bar::parts`.

use gpui::{App, ClickEvent, Div, ElementId, Window};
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
        .on_click(on_click)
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
    use super::fit_words;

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
