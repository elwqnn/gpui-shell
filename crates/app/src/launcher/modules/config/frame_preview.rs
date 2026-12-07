//! A thumbnail screen with the frame around its work area: the bar's and a
//! taskbar dock's edges as deep as they are, the rest as the band.

use gpui::{AnyElement, App, prelude::*};
use ui::Radius;
use ui::patterns::preview;

use super::schema::ConfigPath;
use crate::config::{Config, FrameConfig};

pub fn frame_preview(path: &ConfigPath<FrameConfig>, cx: &App) -> AnyElement {
    let edited = path.read(cx).clone();
    if !edited.enabled {
        return preview::captioned(preview::screen(cx), "Off");
    }
    // The bar and dock come from the live config: the frame form only edits its own keys.
    let config = Config {
        frame: edited,
        ..Config::global(cx).clone()
    };
    let sides = crate::frame::sides(&config, crate::frame::uncapped);
    let caption = format!(
        "{:.0} px band · {:.0} px corners",
        f32::from(preview::band(&sides)),
        f32::from(Radius::BarFrame.pixels())
    );
    let sides = preview::sides(&sides);
    preview::captioned(
        preview::screen(cx).child(preview::frame(sides, config.bar_spec().show_border)),
        caption,
    )
}
