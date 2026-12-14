//! A thumbnail screen showing the launcher window: hung from the top edge
//! like the real layer-shell surface, sized and pushed in by the live config.

use gpui::{AnyElement, App, div, prelude::*};
use ui::patterns::SurfaceChrome;
use ui::patterns::launcher::query_rule;
use ui::patterns::preview::{captioned, screen, stand_in_line, unit};
use ui::{Opacity, StyledExt, Surface};

use super::preview::scale_to_display;
use super::schema::ConfigPath;
use crate::launcher::config::LauncherConfig;

pub fn launcher_preview(path: &ConfigPath<LauncherConfig>, cx: &App) -> AnyElement {
    let config = path.read(cx);
    let (config_width, config_height) = (
        f32::from(ui::dimension(|s| s.launcher_width)),
        f32::from(ui::dimension(|s| s.launcher_height)),
    );
    // True to the display, so the window reads at its real share of the screen.
    let width = scale_to_display(config_width, 20., 190., cx);
    let height = scale_to_display(config_height, 12., 110., cx);
    let margin = |value: f32| scale_to_display(value, 0., 100., cx);
    let header = (height * 0.2).clamp(unit() * 4., unit() * 8.);

    let line = |share: f32| stand_in_line(width * share, cx);
    let faint = |share: f32| line(share).opacity(Opacity::Soft.value());
    // The launcher's own chrome, its corner at the window's scale.
    let k = f32::from(width) / config_width.max(1.);
    let window = SurfaceChrome::shell(Surface::Launcher, cx)
        .scale(k)
        .paint(div())
        .ui_font()
        .flex_none()
        .flex()
        .flex_col()
        .w(width)
        .h(height)
        .overflow_hidden()
        .child(
            query_rule(div(), cx)
                .flex()
                .items_center()
                .px(unit() * 4.)
                .h(header)
                .child(line(0.3)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(unit() * 3.)
                .px(unit() * 4.)
                .py(unit() * 3.)
                .child(faint(0.5))
                .child(faint(0.4)),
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
