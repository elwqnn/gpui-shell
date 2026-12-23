use crate::patterns::surface::{SurfaceChrome, artwork as artwork_frame, well};
use crate::patterns::{BarSpec, preview};
use crate::theme::{border_width, dimension, grid, inset_radius};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, Hsla, IntoElement, Pixels, SharedString, Window, div, prelude::*, px,
    relative, size,
};

use super::{ElementBuilder, Lead, render_cover, render_picture};
use crate::traits::Handler;
use crate::{
    ActiveTheme, Base16Palette, CircularProgress, Color, Icon, IconName, IconSize, IconSource,
    Label, LabelCommon, Level, LevelDot, Profile, Radius, Spacing, StyledExt, TextRole, Theme,
    Thresholds, radius_px,
};

fn hero_width() -> Pixels {
    dimension(|s| s.launcher_hero_width)
}

fn hero_height() -> Pixels {
    dimension(|s| s.launcher_hero_height)
}

const CHART_BARS: usize = 12;

/// An icon that fills a box of `side`.
fn icon_box(side: Pixels, icon: Icon) -> Div {
    div().size(side).child(icon.size(IconSize::Fill))
}

#[derive(Clone)]
pub struct MediaControls {
    pub previous: Handler,
    pub toggle: Handler,
    pub next: Handler,
}

#[derive(Clone)]
pub enum Hero {
    App(Lead),
    Strip(Vec<Lead>),
    Number {
        glyph: IconName,
        expression: SharedString,
        steps: Vec<SharedString>,
        result: SharedString,
    },
    Code {
        command: Option<SharedString>,
        lines: Vec<SharedString>,
    },
    /// Wrapped text. It grows into the room that the facts and rows leave, then scrolls.
    Text(SharedString),
    Media {
        cover: Lead,
        title: SharedString,
        subtitle: SharedString,
        progress: Option<(f32, SharedString, SharedString)>,
        playing: bool,
        controls: Option<MediaControls>,
    },
    Metric {
        level: f32,
        reading: SharedString,
        summary: SharedString,
        history: Vec<f32>,
    },
    Image(Lead),
    /// `palette` on the live bar `BarSpec`.
    Theme(Base16Palette, BarSpec),
    /// The bar `spec` draws, as `profile` would leave it.
    Bar(BarSpec, Option<&'static Profile>),
    Provider {
        icon: IconSource,
        query: SharedString,
        url: SharedString,
        url_query: SharedString,
        note: SharedString,
    },
    Workspace {
        windows: Vec<(Lead, SharedString)>,
        /// The live bar.
        bar: BarSpec,
    },
    Status {
        glyph: IconName,
        level: Level,
        label: SharedString,
        lines: Vec<SharedString>,
    },
    Custom(ElementBuilder),
}

impl Hero {
    pub fn custom(build: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Hero::Custom(Rc::new(build))
    }

    pub fn render(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let colors = *cx.theme().colors();
        // The hero's well takes the larger corner.
        let well = well(div(), cx)
            .w_full()
            .h(hero_height())
            .flex_none()
            .rounded(Radius::XLarge.pixels())
            .overflow_hidden();
        // The picture in an app tile, in a strip tile, and a media cover.
        let (app, strip, artwork) = (grid(14.), grid(10.), grid(28.));
        // A card on the hero's well: a tile, a stand-in window.
        let card = SurfaceChrome::card(cx).fill(colors.surface_background);
        // A tile's corner is a quarter of its side, like an app icon.
        let tile = |side: Pixels| {
            card.corner(radius_px((side / 4.).as_f32()))
                .paint(div())
                .flex_none()
                .size(side)
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
        };
        match self {
            Hero::App(lead) => well
                .flex()
                .items_center()
                .justify_center()
                .child(tile(grid(22.)).child(div().size(app).child(render_picture(
                    lead,
                    size(app, app),
                    px(0.),
                    window,
                    cx,
                ))))
                .into_any_element(),
            Hero::Strip(leads) => well
                .flex()
                .items_center()
                .justify_center()
                .gap(Spacing::XLarge.pixels())
                .children(leads.iter().take(5).map(|lead| {
                    tile(grid(18.)).child(div().size(strip).child(render_picture(
                        lead,
                        size(strip, strip),
                        px(0.),
                        window,
                        cx,
                    )))
                }))
                .into_any_element(),
            Hero::Number {
                glyph,
                expression,
                steps,
                result,
            } => well
                .relative()
                .px(Spacing::XXXLarge.pixels())
                .flex()
                .flex_col()
                .items_end()
                .justify_center()
                .gap(Spacing::XXSmall.pixels())
                .child(
                    div()
                        .absolute()
                        .left(Spacing::XXLarge.pixels())
                        .top(Spacing::XXLarge.pixels())
                        .child(
                            Icon::new(*glyph)
                                .size(IconSize::Medium)
                                .color(Color::Accent),
                        ),
                )
                .child(
                    Label::new(expression.clone())
                        .size(TextRole::DataLg)
                        .color(Color::Muted),
                )
                .children(steps.iter().map(|step| {
                    Label::new(step.clone())
                        .size(TextRole::DataMd)
                        .color(Color::Placeholder)
                }))
                .child(Label::new(result.clone()).size(TextRole::Display))
                .into_any_element(),
            Hero::Code { command, lines } => well
                .px(Spacing::XXLarge.pixels())
                .py(Spacing::XLarge.pixels())
                .flex()
                .flex_col()
                .text_role(TextRole::Log)
                .text_color(if command.is_some() {
                    colors.text_muted
                } else {
                    colors.text
                })
                .children(command.clone().map(|command| {
                    div()
                        .flex()
                        .whitespace_nowrap()
                        .child(div().text_color(colors.accent).child("$"))
                        .child(div().text_color(colors.text).child(format!(" {command}")))
                }))
                .children(lines.iter().map(|line| {
                    div()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(line.clone())
                }))
                .into_any_element(),
            Hero::Text(text) => well
                .h_auto()
                .flex_initial()
                .min_h(hero_height())
                // A new text starts at its top.
                .id(text.clone())
                .overflow_y_scroll()
                .px(Spacing::XXLarge.pixels())
                .py(Spacing::XLarge.pixels())
                .text_role(TextRole::Log)
                .text_color(colors.text)
                .child(text.clone())
                .into_any_element(),
            Hero::Media {
                cover,
                title,
                subtitle,
                progress,
                playing,
                controls,
            } => {
                let button = |id: &'static str, icon: IconName, primary: bool| {
                    div()
                        .id(id)
                        .size(dimension(|s| s.control_medium))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .map(|el| {
                            if primary {
                                el.bg(colors.accent)
                            } else {
                                el.bg(colors.surface_background)
                                    .border(border_width())
                                    .border_color(colors.border)
                            }
                        })
                        .child(Icon::new(icon).size(IconSize::Medium).color(if primary {
                            Color::Custom(colors.background)
                        } else {
                            Color::Default
                        }))
                };
                let controls = controls.clone().map(|controls| {
                    let MediaControls {
                        previous,
                        toggle,
                        next,
                    } = controls;
                    div()
                        .flex()
                        .gap(Spacing::Medium.pixels())
                        .child(
                            button("media-previous", IconName::SkipBack, false)
                                .on_click(move |_, window, cx| previous(window, cx)),
                        )
                        .child(
                            button(
                                "media-toggle",
                                if *playing {
                                    IconName::Pause
                                } else {
                                    IconName::Play
                                },
                                true,
                            )
                            .on_click(move |_, window, cx| toggle(window, cx)),
                        )
                        .child(
                            button("media-next", IconName::SkipForward, false)
                                .on_click(move |_, window, cx| next(window, cx)),
                        )
                });
                well.flex()
                    .items_center()
                    .gap(Spacing::XXLarge.pixels())
                    .pl(Spacing::XLarge.pixels())
                    .pr(Spacing::XXLarge.pixels())
                    .child(artwork_frame(artwork).bg(colors.surface_background).child(
                        render_cover(
                            cover,
                            size(artwork, artwork),
                            Radius::Large.pixels(),
                            window,
                            cx,
                        ),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(Spacing::XSmall.pixels())
                            .child(Label::new(title.clone()).size(TextRole::Title).truncate())
                            .child(
                                Label::new(subtitle.clone())
                                    .size(TextRole::Body)
                                    .color(Color::Muted)
                                    .truncate(),
                            )
                            .children(progress.clone().map(|(level, elapsed, length)| {
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(Spacing::XSmall.pixels())
                                    .child(
                                        div()
                                            .w_full()
                                            .h(Spacing::XSmall.pixels())
                                            .rounded(Radius::XSmall.pixels())
                                            .overflow_hidden()
                                            .bg(colors.border)
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(relative(level.clamp(0., 1.)))
                                                    .bg(colors.accent),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .justify_between()
                                            .text_role(TextRole::DataSm)
                                            .text_color(colors.text_muted)
                                            .child(elapsed)
                                            .child(length),
                                    )
                            }))
                            .children(controls),
                    )
                    .into_any_element()
            }
            Hero::Metric {
                level,
                reading,
                summary,
                history,
            } => {
                let tone = colors
                    .level(Level::from_ratio(level.clamp(0., 1.), &Thresholds::METER))
                    .fg;
                let peak = history.iter().copied().fold(0f32, f32::max);
                let shown = history.len().saturating_sub(CHART_BARS);
                let last = history.len().saturating_sub(1);
                let empty = (history.len()..CHART_BARS).map(|_| div().flex_1());
                let bars = history.iter().enumerate().skip(shown).map(|(ix, value)| {
                    let floor = Spacing::XSmall.pixels();
                    let height = if peak > 0. {
                        floor + grid(12.) * (value / peak)
                    } else {
                        floor
                    };
                    div()
                        .flex_1()
                        .h(height)
                        .rounded_t(Radius::XSmall.pixels())
                        .bg(if ix == last {
                            colors.accent
                        } else {
                            colors.level(Level::Success).fg
                        })
                });
                let dial = grid(24.);
                // The ring's stroke straddles the dial edge.
                let stroke = dimension(|s| s.track_thickness);
                well.flex()
                    .items_center()
                    .gap(Spacing::XXXLarge.pixels())
                    .px(Spacing::XXLarge.pixels())
                    .child(
                        div()
                            .relative()
                            .size(dial)
                            .flex_none()
                            .child(
                                div().absolute().left(-stroke / 2.).top(-stroke / 2.).child(
                                    CircularProgress::new(
                                        level.clamp(0., 1.) * 100.,
                                        100.,
                                        dial + stroke,
                                    )
                                    .stroke_width(stroke)
                                    .bg_color(colors.border)
                                    .progress_color(tone),
                                ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Label::new(reading.clone()).size(TextRole::DataLg)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(Spacing::Medium.pixels())
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .justify_between()
                                    .child(
                                        Label::new("Last 60 s")
                                            .size(TextRole::Tag)
                                            .color(Color::Muted),
                                    )
                                    .child(
                                        Label::new(summary.clone())
                                            .size(TextRole::DataSm)
                                            .color(Color::Placeholder),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(grid(18.))
                                    .flex()
                                    .items_end()
                                    .gap(Spacing::XSmall.pixels())
                                    .overflow_hidden()
                                    .border_b(border_width())
                                    .border_color(colors.border)
                                    .children(empty)
                                    .children(bars),
                            ),
                    )
                    .into_any_element()
            }
            Hero::Image(lead) => well
                .child(render_picture(
                    lead,
                    size(hero_width(), hero_height()),
                    Radius::XLarge.pixels(),
                    window,
                    cx,
                ))
                .into_any_element(),
            Hero::Theme(palette, bar) => {
                well.flex()
                    .flex_col()
                    .justify_center()
                    .gap(Spacing::Large.pixels())
                    .px(Spacing::XLarge.pixels())
                    .child(mini_bar(*bar, palette_theme(palette, cx), HERO_BAR))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(Spacing::Medium.pixels())
                            .children(palette_rows(palette).map(|row| {
                                div().flex().gap(Spacing::Medium.pixels()).children(row.map(
                                    |color| {
                                        div()
                                            .flex_1()
                                            .h(IconSize::Large.pixels())
                                            .rounded(Radius::Small.pixels())
                                            .bg(color)
                                            .border(border_width())
                                            .border_color(palette.base02)
                                    },
                                ))
                            })),
                    )
                    .into_any_element()
            }
            Hero::Bar(spec, profile) => {
                let window_box = || card.paint(div()).h(grid(16.));
                well.flex()
                    .flex_col()
                    .gap(Spacing::Large.pixels())
                    .p(Spacing::XLarge.pixels())
                    .child(profile_bar(*spec, *profile, cx))
                    .child(
                        div()
                            .flex()
                            .gap(Spacing::Large.pixels())
                            .child(window_box().w(grid(75.)))
                            .child(window_box().flex_1()),
                    )
                    .into_any_element()
            }
            Hero::Provider {
                icon,
                query,
                url,
                url_query,
                note,
            } => well
                .flex()
                .items_center()
                .gap(Spacing::XXLarge.pixels())
                .px(Spacing::XXXLarge.pixels())
                .child(tile(grid(18.)).child(icon_box(grid(9.), Icon::new(icon.clone()))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(Spacing::Medium.pixels())
                        .child(Label::new(query.clone()).size(TextRole::Heading).truncate())
                        .child(
                            div()
                                .flex()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_role(TextRole::DataSm)
                                .text_color(colors.text_muted)
                                .child(url.clone())
                                .child(div().text_color(colors.accent).child(url_query.clone())),
                        )
                        .child(
                            Label::new(note.clone())
                                .size(TextRole::Tag)
                                .color(Color::Placeholder),
                        ),
                )
                .into_any_element(),
            Hero::Workspace { windows, bar } => well
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(Spacing::Medium.pixels())
                .py(Spacing::Large.pixels())
                .child(mini_bar(*bar, cx.theme().clone(), HERO_BAR * 0.75).w(grid(80.)))
                .child(div().flex().gap(Spacing::Large.pixels()).children(
                    windows.iter().take(2).map(|(lead, title)| {
                        card.paint(div())
                            .w(grid(45.))
                            .h(grid(21.))
                            .p(Spacing::Medium.pixels())
                            .flex()
                            .flex_col()
                            .gap(Spacing::Medium.pixels())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(Spacing::XSmall.pixels())
                                    .child(div().size(IconSize::Medium.pixels()).flex_none().child(
                                        render_picture(
                                            lead,
                                            size(
                                                IconSize::Medium.pixels(),
                                                IconSize::Medium.pixels(),
                                            ),
                                            px(0.),
                                            window,
                                            cx,
                                        ),
                                    ))
                                    .child(
                                        div().min_w_0().child(
                                            Label::new(title.clone())
                                                .size(TextRole::Tag)
                                                .color(Color::Muted)
                                                .truncate(),
                                        ),
                                    ),
                            )
                            .children([0.8, 0.6, 0.7].map(|width| {
                                div()
                                    .w(relative(width))
                                    .h(Spacing::XSmall.pixels())
                                    .rounded(Radius::XSmall.pixels())
                                    .bg(colors.border)
                            }))
                    }),
                ))
                .into_any_element(),
            Hero::Status {
                glyph,
                level,
                label,
                lines,
            } => {
                let color = LevelDot::color(*level);
                well.flex()
                    .items_center()
                    .gap(Spacing::XXXLarge.pixels())
                    .px(grid(7.))
                    .child(
                        div()
                            .size(grid(22.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border(border_width() * 3.)
                            .border_color(color.hsla(&colors))
                            .child(icon_box(grid(8.), Icon::new(*glyph).color(color))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(Spacing::XSmall.pixels())
                            .child(
                                Label::new(label.clone())
                                    .size(TextRole::Heading)
                                    .color(color),
                            )
                            .children(lines.iter().enumerate().map(|(ix, line)| {
                                Label::new(line.clone())
                                    .size(TextRole::DataSm)
                                    .color(if ix == 0 {
                                        Color::Muted
                                    } else {
                                        Color::Placeholder
                                    })
                            })),
                    )
                    .into_any_element()
            }
            Hero::Custom(build) => well
                .flex()
                .items_center()
                .justify_center()
                .child(build(window, cx))
                .into_any_element(),
        }
    }
}

fn palette_rows(p: &Base16Palette) -> [[Hsla; 8]; 2] {
    [
        [
            p.base00, p.base01, p.base02, p.base03, p.base04, p.base05, p.base06, p.base07,
        ],
        [
            p.base08, p.base09, p.base0a, p.base0b, p.base0c, p.base0d, p.base0e, p.base0f,
        ],
    ]
}

/// The heroes' bar at real size, as the thumbnail scale's multiple.
const HERO_BAR: f32 = 1. / preview::SCALE;

/// `bar` under `theme`, `zoom` times the thumbnail scale.
fn mini_bar(bar: BarSpec, theme: Theme, zoom: f32) -> Div {
    preview::bar_strip(bar, theme, zoom)
}

/// The live theme with `palette` in place of its own colors and overrides.
fn palette_theme(palette: &Base16Palette, cx: &App) -> Theme {
    let mut theme = cx.theme().clone();
    theme.set_overrides(Default::default());
    theme.set_palette(theme.name.clone(), *palette);
    theme
}

/// `spec` as `profile` leaves it, under the live theme with its tokens.
fn profile_bar(mut spec: BarSpec, profile: Option<&Profile>, cx: &App) -> Div {
    let mut theme = cx.theme().clone();
    if let Some(profile) = profile {
        spec.apply(&profile.bar);
        theme.set_token_fallback(Default::default());
        theme.set_token_file((profile.tokens)().to_partial());
    }
    preview::bar_strip(spec, theme, HERO_BAR)
}

/// `palette` on the live bar `bar`, as a theme grid cell.
pub fn theme_thumbnail(palette: &Base16Palette, bar: BarSpec, cx: &App) -> AnyElement {
    let inset = grid(3.);
    div()
        .relative()
        .size_full()
        // Sits inside a thumb cell's 1 px ring.
        .rounded(inset_radius(Radius::Large.pixels(), border_width()))
        .bg(palette.base00)
        .child(
            mini_bar(bar, palette_theme(palette, cx), 1.)
                .absolute()
                .left(grid(2.))
                .top(grid(2.))
                .w(grid(33.)),
        )
        .child(
            div()
                .absolute()
                .left(inset)
                .top(grid(9.))
                .flex()
                .gap(grid(1.))
                .children(
                    palette_rows(palette)[1]
                        .map(|color| div().size(grid(3.)).rounded_full().bg(color)),
                ),
        )
        .child(
            div()
                .absolute()
                .left(inset)
                .top(grid(15.))
                .w(grid(21.))
                .h(Spacing::XSmall.pixels())
                .rounded(Radius::XSmall.pixels())
                .bg(palette.base03),
        )
        .child(
            div()
                .absolute()
                .left(inset)
                .top(grid(18.))
                .w(grid(14.))
                .h(Spacing::XSmall.pixels())
                .rounded(Radius::XSmall.pixels())
                .bg(palette.base02),
        )
        .into_any_element()
}
