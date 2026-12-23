//! The theme's settings that no scheme holds - the profile, font size, corner
//! radius, surface opacity and high contrast - on their own page behind one
//! row of the `;theme` list, so the list stays about schemes. They are `;cfg`
//! schema fields: Enter steps a number up, Shift+Enter down, Tab offers its
//! presets; every change applies at once and is saved to `theme.toml`.

use gpui::{AnyElement, App, Context, FontWeight, div, prelude::*};
use ui::patterns::{PanelSurface, SurfaceChrome};
use ui::{
    ActiveTheme, Chip, Color, Icon, IconName, IconSize, Label, LabelCommon, Level, Radius, Spacing,
    TextSize, Theme,
};

use crate::config::Config;
use crate::launcher::action::ActionPanel;
use crate::launcher::content::{Content, List, Section};
use crate::launcher::modules::config::profile_field;
use crate::launcher::modules::config::schema::{ConfigPath, Field, token};
use crate::launcher::modules::config::section_page::{field_item, file_actions, watch_revision};
use crate::launcher::page::LauncherPage;

const RADII: &[(&str, f64)] = &[
    ("Square", 0.0),
    ("Soft", 0.5),
    ("Default", 1.0),
    ("Round", 1.5),
    ("Pill", 2.0),
];

fn font_size() -> Field<Config> {
    Field::token("Font size", token!(raw text.base_size))
        .unit("px")
        .icon(IconName::FileText)
        .describe("Base size every text size scales from")
        .named(&[
            ("11 px", 11.0),
            ("12 px", 12.0),
            ("13 px", 13.0),
            ("14 px", 14.0),
            ("15 px", 15.0),
            ("16 px", 16.0),
        ])
}

fn radius() -> Field<Config> {
    Field::token("Corner radius", token!(raw radius.scale))
        .icon(IconName::Square)
        .describe("Square at 0, rounder past 1; applies to every surface and chip")
        .format(radius_text)
        .named(RADII)
}

fn opacity() -> Field<Config> {
    Field::token("Surface opacity", token!(raw surface.opacity))
        .icon(IconName::Eye)
        .describe(
            "Bar, panels, launcher, OSD, popups and dock; each can override it \
             under [tokens.surface] in theme.toml",
        )
        .format(|value| ui::format::percent(value * 100.))
        .named(&[
            ("100%", 1.0),
            ("90%", 0.9),
            ("80%", 0.8),
            ("70%", 0.7),
            ("60%", 0.6),
            ("50%", 0.5),
        ])
}

fn high_contrast(cx: &App) -> Field<Config> {
    let on = cx.theme().high_contrast();
    Field::theme_switch(
        "high_contrast",
        "High contrast",
        on,
        Theme::set_high_contrast,
    )
    .icon(IconName::Eye)
    .describe(
        "Status colours light or dark enough to read; off keeps the ones \
             of the palette",
    )
    .preview(|_, cx| preview(cx))
}

fn radius_text(value: f64) -> String {
    RADII
        .iter()
        .find(|(_, preset)| (preset - value).abs() < 1e-4)
        .map_or_else(|| format!("{value:.2}×"), |(label, _)| label.to_string())
}

/// The page the settings live on.
pub(super) struct AppearancePage {
    fields: Vec<Field<Config>>,
}

impl AppearancePage {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        watch_revision(cx);
        // Token edits change the theme, not the config revision.
        cx.observe_global::<Theme>(|_, cx| cx.notify()).detach();
        let preview = |_: &ConfigPath<Config>, cx: &App| preview(cx);
        Self {
            fields: std::iter::once(profile_field(|c: &Config| &c.bar))
                .chain([font_size(), radius(), opacity()].map(|f| f.preview(preview)))
                .collect(),
        }
    }
}

impl LauncherPage for AppearancePage {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let root = ConfigPath::root();
        let high_contrast = high_contrast(cx);
        List::new()
            .title("Appearance")
            .placeholder("Enter steps up, Shift+Enter down, Tab for presets")
            .unit("setting")
            .actions(file_actions(ActionPanel::new()))
            .section(
                Section::new("Appearance").items(
                    self.fields
                        .iter()
                        .chain([&high_contrast])
                        .map(|field| field_item(&root, field, cx)),
                ),
            )
    }
}

pub(super) fn summary(cx: &App) -> String {
    let config = Config::global(cx);
    [font_size(), radius(), opacity()]
        .map(|field| field.display(config))
        .join(" · ")
}

/// A miniature of the shell drawn with the live tokens: a bar with two
/// chips over a panel with a card, so every knob shows at once.
fn preview(cx: &App) -> AnyElement {
    let theme = cx.theme();
    let colors = theme.colors();
    let chip = |icon: IconName, text: &'static str| {
        div()
            .flex()
            .items_center()
            .gap(Spacing::XSmall.pixels())
            .px(Spacing::Medium.pixels())
            .py(Spacing::XSmall.pixels())
            .map(|chip| SurfaceChrome::card(cx).paint(chip))
            .child(Icon::new(icon).size(IconSize::XSmall))
            .child(Label::new(text).size(TextSize::Small))
    };

    // Something behind the sample so its opacity shows.
    div()
        .w_full()
        .p(Spacing::Medium.pixels())
        .rounded(Radius::Large.pixels())
        .bg(colors.accent)
        .flex()
        .flex_col()
        .gap(Spacing::Medium.pixels())
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .px(Spacing::Medium.pixels())
                .py(Spacing::XSmall.pixels())
                .map(|bar| {
                    SurfaceChrome::popover(cx)
                        .corner(Radius::XLarge.pixels())
                        .paint(bar)
                })
                .child(chip(IconName::Layers, "1"))
                .child(chip(IconName::Clock, "09:41")),
        )
        .child(
            div()
                .w_full()
                .p(Spacing::Large.pixels())
                .map(|panel| {
                    SurfaceChrome::popover(cx)
                        .corner(Radius::Large.pixels())
                        .paint(panel)
                })
                .child(
                    div()
                        .panel_card(cx)
                        .p(Spacing::Medium.pixels())
                        .flex()
                        .flex_col()
                        .gap(Spacing::XSmall.pixels())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(Spacing::XSmall.pixels())
                                .child(
                                    div().flex_1().child(
                                        Label::new("Panel")
                                            .size(TextSize::Default)
                                            .weight(FontWeight::SEMIBOLD),
                                    ),
                                )
                                .children(
                                    [
                                        ("Error", Level::Error),
                                        ("Warning", Level::Warning),
                                        ("Success", Level::Success),
                                    ]
                                    .map(|(name, level)| Chip::new(name).level(level)),
                                ),
                        )
                        .child(
                            Label::new("Text at the base font size, in a panel card.")
                                .size(TextSize::Small)
                                .color(Color::Muted),
                        ),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds every Appearance field, so a token key with no range panics here.
    #[test]
    fn values_read_as_their_preset_name_or_number() {
        assert_eq!(radius().number_text(0.0), "Square");
        assert_eq!(radius_text(f64::from(1.0_f32)), "Default");
        assert_eq!(radius_text(0.75), "0.75×");
        assert_eq!(opacity().number_text(0.85), "85%");
        assert_eq!(font_size().number_text(13.0), "13 px");
    }
}
