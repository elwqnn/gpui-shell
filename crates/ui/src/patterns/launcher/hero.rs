use crate::theme::{border_width, dimension, grid, inset_radius};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, Hsla, IntoElement, Pixels, SharedString, Window, div, prelude::*, px,
    relative, size,
};

use super::{ElementBuilder, Handler, Lead, render_picture};
use crate::{
    ActiveTheme, Base16Palette, CircularProgress, Color, Icon, IconName, IconSize, IconSource,
    Label, LabelCommon, Radius, Spacing, StyledExt, TextRole, radius_px,
};

fn hero_width() -> Pixels {
    dimension(|s| s.launcher_hero_width)
}

fn hero_height() -> Pixels {
    dimension(|s| s.launcher_hero_height)
}

const CHART_BARS: usize = 12;

#[derive(Clone)]
pub struct MediaControls {
    pub previous: Handler,
    pub toggle: Handler,
    pub next: Handler,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BarCorners {
    Square,
    Round,
    Pill,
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
    Theme(Base16Palette),
    Bar(BarCorners),
    Provider {
        icon: IconSource,
        query: SharedString,
        url: SharedString,
        url_query: SharedString,
        note: SharedString,
    },
    Workspace {
        windows: Vec<(Lead, SharedString)>,
    },
    Status {
        glyph: IconName,
        color: Color,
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
        let well = div()
            .w_full()
            .h(hero_height())
            .flex_none()
            .rounded(Radius::XLarge.pixels())
            .overflow_hidden()
            .bg(colors.background);
        // A tile's corner is a quarter of its side, like an app icon.
        let tile = |side: Pixels| {
            div()
                .flex_none()
                .size(side)
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius_px((side / 4.).as_f32()))
                .overflow_hidden()
                .bg(colors.surface_background)
                .border(border_width())
                .border_color(colors.border)
        };
        match self {
            Hero::App(lead) => well
                .flex()
                .items_center()
                .justify_center()
                .child(
                    tile(grid(22.)).child(div().size(grid(14.)).child(render_picture(
                        lead,
                        size(grid(14.), grid(14.)),
                        px(0.),
                        window,
                        cx,
                    ))),
                )
                .into_any_element(),
            Hero::Strip(leads) => well
                .flex()
                .items_center()
                .justify_center()
                .gap(Spacing::XLarge.pixels())
                .children(leads.iter().take(5).map(|lead| {
                    tile(grid(18.)).child(div().size(grid(10.)).child(render_picture(
                        lead,
                        size(grid(10.), grid(10.)),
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
                        .role(TextRole::DataLg)
                        .color(Color::Muted),
                )
                .children(steps.iter().map(|step| {
                    Label::new(step.clone())
                        .role(TextRole::DataMd)
                        .color(Color::Placeholder)
                }))
                .child(Label::new(result.clone()).role(TextRole::Display))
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
                    .child(
                        div()
                            .size(grid(28.))
                            .flex_none()
                            .rounded(Radius::Large.pixels())
                            .overflow_hidden()
                            .bg(colors.surface_background)
                            .child(render_picture(
                                cover,
                                size(grid(28.), grid(28.)),
                                Radius::Large.pixels(),
                                window,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(Spacing::XSmall.pixels())
                            .child(Label::new(title.clone()).role(TextRole::Title).truncate())
                            .child(
                                Label::new(subtitle.clone())
                                    .role(TextRole::Body)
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
                let tone = meter_color(*level, cx);
                let peak = history.iter().copied().fold(0f32, f32::max);
                let shown = history.len().saturating_sub(CHART_BARS);
                let last = history.len().saturating_sub(1);
                let empty = (history.len()..CHART_BARS).map(|_| div().flex_1());
                let bars = history.iter().enumerate().skip(shown).map(|(ix, value)| {
                    let floor = Spacing::XSmall.pixels();
                    let height = if peak > 0. {
                        floor + grid(12.5) * (value / peak)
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
                            colors.status.success
                        })
                });
                let dial = grid(24.);
                // The ring's stroke straddles the dial edge.
                let stroke = grid(1.5);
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
                                    .child(Label::new(reading.clone()).role(TextRole::DataLg)),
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
                                            .role(TextRole::Tag)
                                            .color(Color::Muted),
                                    )
                                    .child(
                                        Label::new(summary.clone())
                                            .role(TextRole::DataSm)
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
            Hero::Theme(palette) => {
                well.flex()
                    .flex_col()
                    .justify_center()
                    .gap(Spacing::Large.pixels())
                    .px(Spacing::XLarge.pixels())
                    .child(mini_bar(palette, 1.5, BarCorners::Pill).w_full())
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
            Hero::Bar(corners) => {
                let palette = cx.theme().palette;
                let window_box = || {
                    div()
                        .h(grid(16.))
                        .rounded(Radius::Large.pixels())
                        .bg(colors.surface_background)
                        .border(border_width())
                        .border_color(colors.border)
                };
                well.flex()
                    .flex_col()
                    .gap(Spacing::Large.pixels())
                    .p(Spacing::XLarge.pixels())
                    .child(mini_bar(&palette, 1.5, *corners).w_full())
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
                .child(
                    tile(grid(18.)).child(
                        div()
                            .size(grid(9.))
                            .child(Icon::new(icon.clone()).size(IconSize::Fill)),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(Spacing::Medium.pixels())
                        .child(Label::new(query.clone()).role(TextRole::Heading).truncate())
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
                                .role(TextRole::Tag)
                                .color(Color::Placeholder),
                        ),
                )
                .into_any_element(),
            Hero::Workspace { windows } => {
                let palette = cx.theme().palette;
                well.flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(Spacing::Medium.pixels())
                    .py(Spacing::Large.pixels())
                    .child(mini_bar(&palette, 1., BarCorners::Pill).w(grid(80.)))
                    .child(div().flex().gap(Spacing::Large.pixels()).children(
                        windows.iter().take(2).map(|(lead, title)| {
                            div()
                                .w(grid(45.))
                                .h(grid(21.))
                                .p(Spacing::Medium.pixels())
                                .flex()
                                .flex_col()
                                .gap(Spacing::Medium.pixels())
                                .rounded(Radius::Large.pixels())
                                .bg(colors.surface_background)
                                .border(border_width())
                                .border_color(colors.border)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(Spacing::XSmall.pixels())
                                        .child(
                                            div()
                                                .size(IconSize::Medium.pixels())
                                                .flex_none()
                                                .child(render_picture(
                                                    lead,
                                                    size(
                                                        IconSize::Medium.pixels(),
                                                        IconSize::Medium.pixels(),
                                                    ),
                                                    px(0.),
                                                    window,
                                                    cx,
                                                )),
                                        )
                                        .child(
                                            div().min_w_0().child(
                                                Label::new(title.clone())
                                                    .role(TextRole::Tag)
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
                    .into_any_element()
            }
            Hero::Status {
                glyph,
                color,
                label,
                lines,
            } => well
                .flex()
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
                        .child(
                            div()
                                .size(grid(8.))
                                .child(Icon::new(*glyph).size(IconSize::Fill).color(*color)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(Spacing::XSmall.pixels())
                        .child(
                            Label::new(label.clone())
                                .role(TextRole::Heading)
                                .color(*color),
                        )
                        .children(lines.iter().enumerate().map(|(ix, line)| {
                            Label::new(line.clone())
                                .role(TextRole::DataSm)
                                .color(if ix == 0 {
                                    Color::Muted
                                } else {
                                    Color::Placeholder
                                })
                        })),
                )
                .into_any_element(),
            Hero::Custom(build) => well
                .flex()
                .items_center()
                .justify_center()
                .child(build(window, cx))
                .into_any_element(),
        }
    }
}

fn meter_color(level: f32, cx: &App) -> Hsla {
    let colors = cx.theme().colors();
    match level {
        l if l > 0.8 => colors.status.error,
        l if l >= 0.5 => colors.accent,
        _ => colors.status.success,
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

pub fn mini_bar(palette: &Base16Palette, scale: f32, corners: BarCorners) -> Div {
    // A miniature bar drawn in grid units, times the scale.
    let s = |units: f32| grid(units * scale);
    let corner = |height: f32| match corners {
        BarCorners::Square => px(0.),
        BarCorners::Round => s(1.),
        BarCorners::Pill => s(height / 2.),
    };
    let glyph = |icon: IconName, color: Hsla| {
        div().size(s(2.)).child(
            Icon::new(icon)
                .size(IconSize::Fill)
                .color(Color::Custom(color)),
        )
    };
    let workspace = |icon: IconName| {
        div()
            .size(s(4.))
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(icon, palette.base04))
    };
    div()
        .h(s(5.5))
        .flex()
        .items_center()
        .gap(s(1.))
        .child(
            div()
                .size(s(5.5))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(corner(5.5))
                .bg(palette.base09)
                .child(
                    div().size(s(3.)).child(
                        Icon::new(IconName::GlyphQuatrefoil)
                            .size(IconSize::Fill)
                            .color(Color::Custom(palette.base05)),
                    ),
                ),
        )
        .child(
            div()
                .h(s(5.5))
                .flex()
                .items_center()
                .gap(s(0.25))
                .px(s(0.5))
                .rounded(corner(5.5))
                .bg(palette.base01)
                .border(border_width() * scale)
                .border_color(palette.base02)
                .child(workspace(IconName::GlyphCircle))
                .child(workspace(IconName::GlyphSquircle))
                .child(
                    div()
                        .h(s(4.))
                        .px(s(1.25))
                        .flex()
                        .items_center()
                        .gap(s(0.75))
                        .rounded(corner(4.))
                        .bg(palette.base0d)
                        .child(glyph(IconName::GlyphPie, palette.base00))
                        .child(
                            div()
                                .font_family(crate::FontFamily::Mono.name())
                                .text_size(s(2.))
                                .text_color(palette.base00)
                                .child("3"),
                        ),
                )
                .child(workspace(IconName::GlyphRing)),
        )
        .child(div().flex_1())
        .child(
            div()
                .h(s(5.5))
                .px(s(2.))
                .flex()
                .items_center()
                .rounded(corner(5.5))
                .bg(palette.base01)
                .border(border_width() * scale)
                .border_color(palette.base02)
                .font_family(crate::FontFamily::Mono.name())
                .text_size(s(2.25))
                .text_color(palette.base05)
                .child("14:32"),
        )
}

pub fn theme_thumbnail(palette: &Base16Palette) -> AnyElement {
    div()
        .relative()
        .size_full()
        // Sits inside a thumb cell's 1 px ring.
        .rounded(inset_radius(Radius::Large.pixels(), border_width()))
        .bg(palette.base00)
        .child(
            mini_bar(palette, 0.425, BarCorners::Pill)
                .absolute()
                .left(grid(1.5))
                .top(grid(2.))
                .w(grid(34.)),
        )
        .child(
            div()
                .absolute()
                .left(grid(2.5))
                .top(grid(9.))
                .flex()
                .gap(grid(1.5))
                .children(
                    palette_rows(palette)[1]
                        .map(|color| div().size(grid(2.5)).rounded_full().bg(color)),
                ),
        )
        .child(
            div()
                .absolute()
                .left(grid(2.5))
                .top(grid(15.))
                .w(grid(21.))
                .h(Spacing::XSmall.pixels())
                .rounded(Radius::XSmall.pixels())
                .bg(palette.base03),
        )
        .child(
            div()
                .absolute()
                .left(grid(2.5))
                .top(grid(17.5))
                .w(grid(14.))
                .h(Spacing::XSmall.pixels())
                .rounded(Radius::XSmall.pixels())
                .bg(palette.base02),
        )
        .into_any_element()
}
