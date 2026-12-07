//! A thumbnail screen showing the launcher window: hung from the top edge
//! like the real layer-shell surface, sized and pushed in by the live config.

use gpui::{AnyElement, App, div, prelude::*, px};
use ui::patterns::preview::{captioned, screen, unit};
use ui::patterns::surface::surface_chrome;
use ui::{ActiveTheme, Fade, Opacity, Radius, Surface, border_width};

use super::preview::scale_to_display;
use super::schema::ConfigPath;
use crate::launcher::config::LauncherConfig;

pub fn launcher_preview(path: &ConfigPath<LauncherConfig>, cx: &App) -> AnyElement {
    let config = path.read(cx);
    let (config_width, config_height) = (
        f32::from(ui::dimension(|s| s.launcher_width)),
        f32::from(ui::dimension(|s| s.launcher_height)),
    );
    let colors = cx.theme().colors();
    // True to the display, so the window reads at its real share of the screen.
    let width = scale_to_display(config_width, 20., 190., cx);
    let height = scale_to_display(config_height, 12., 110., cx);
    let margin = |value: f32| scale_to_display(value, 0., 100., cx);
    let header = (height * 0.2).clamp(unit() * 4., unit() * 8.);

    let line = |width: f32, opacity: Option<Opacity>| {
        div()
            .h(unit() * 2.)
            .w(px(width))
            .rounded(Radius::Full.pixels())
            .bg(opacity.map_or(colors.border, |opacity| colors.border.fade(opacity)))
    };
    // The launcher's own chrome, its corner at the window's scale.
    let k = f32::from(width) / config_width.max(1.);
    let window = surface_chrome(div(), Surface::Launcher, k, cx)
        .flex_none()
        .flex()
        .flex_col()
        .w(width)
        .h(height)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .px(unit() * 4.)
                .h(header)
                .border_b(border_width())
                .border_color(colors.border)
                .child(line(f32::from(width) * 0.3, None)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(unit() * 3.)
                .px(unit() * 4.)
                .py(unit() * 3.)
                .child(line(f32::from(width) * 0.5, Some(Opacity::Soft)))
                .child(line(f32::from(width) * 0.4, Some(Opacity::Soft))),
        );

    // The margins shrink the area the window is centred in, top first.
    let area = div()
        .absolute()
        .top(margin(config.margin_top))
        .right(margin(config.margin_right))
        .bottom(margin(config.margin_bottom))
        .left(margin(config.margin_left))
        .flex()
        .justify_center()
        .items_start()
        .child(window);

    captioned(
        screen(cx).child(area),
        format!(
            "{:.0} × {:.0} px · {:.0} px from top",
            config_width, config_height, config.margin_top
        ),
    )
}
