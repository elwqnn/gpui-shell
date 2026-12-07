//! A thumbnail screen showing where the bar sits and how its style looks,
//! redrawn from the live config. Clicking an edge moves the bar there.

use gpui::{AnyElement, App, prelude::*, px};
use ui::patterns::preview;

use super::preview::{Zone, hit_zones, set_field};
use super::schema::ConfigPath;
use crate::bar::config::{BarConfig, BarPosition};
use crate::config::Config;

pub fn bar_preview(path: &ConfigPath<BarConfig>, cx: &App) -> AnyElement {
    let bar = path.read(cx).clone();
    // The frame comes from the live config: the bar form only edits its own keys.
    let config = Config {
        bar: bar.clone(),
        ..Config::global(cx).clone()
    };
    let spec = config.bar_spec();

    let mut screen = preview::screen(cx);
    let mut band = px(0.);
    if config.has_frame() {
        let sides = preview::sides(&crate::frame::sides(&config, crate::frame::uncapped));
        band = preview::band(&sides);
        screen = screen.child(preview::frame(sides, spec.show_border));
    }
    screen = screen.child(preview::bar(spec, band, cx));

    let setter = path.clone();
    screen = hit_zones(
        screen,
        "bar-preview",
        &BarPosition::ALL,
        bar.position,
        bar_zone,
        move |position, cx| {
            set_field(&setter, "position", position, |bar, p| bar.position = p, cx);
        },
        cx,
    );

    preview::captioned(
        screen,
        format!("{} · {}", bar.position.label(), bar.style.label()),
    )
}

pub fn bar_zone(position: BarPosition) -> Zone {
    match position {
        BarPosition::Left => Zone::Left,
        BarPosition::Right => Zone::Right,
        BarPosition::Top => Zone::Top,
        BarPosition::Bottom => Zone::Bottom,
    }
}
