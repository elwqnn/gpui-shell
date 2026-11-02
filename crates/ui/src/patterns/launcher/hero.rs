//! The hero at the top of the inspector, 512 × 144 on a base00 well: one
//! kind for each item type.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, Hsla, IntoElement, Pixels, SharedString, Window, div, prelude::*, px,
    relative, size,
};

use super::{ElementBuilder, Handler, Lead, render_picture};
use crate::{
    ActiveTheme, Base16Palette, CircularProgress, Color, Icon, IconName, IconSize, IconSource,
    Label, LabelCommon, StyledExt, TextRole, radius_px,
};

const HERO_WIDTH: Pixels = px(512.);
const HERO_HEIGHT: Pixels = px(144.);
const CHART_BARS: usize = 28;

/// Prev, play or pause, next.
#[derive(Clone)]
pub struct MediaControls {
    pub previous: Handler,
    pub toggle: Handler,
    pub next: Handler,
}

/// The corners of the bar in a preview: the three looks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BarCorners {
    Square,
    Round,
    Pill,
}

#[derive(Clone)]
pub enum Hero {
    /// An app icon on a tile.
    App(Lead),
    /// A result in display, its expression and steps above it.
    Number {
        glyph: IconName,
        expression: SharedString,
        steps: Vec<SharedString>,
        result: SharedString,
    },
    /// A command and its output in log.
    Code {
        command: Option<SharedString>,
        lines: Vec<SharedString>,
    },
    Media {
        cover: Lead,
        title: SharedString,
        subtitle: SharedString,
        /// Level, elapsed and length.
        progress: Option<(f32, SharedString, SharedString)>,
        playing: bool,
        controls: Option<MediaControls>,
    },
    /// A ring, and the history of the last 60 s as bars.
    Metric {
        /// From 0 to 1.
        level: f32,
        reading: SharedString,
        summary: SharedString,
        /// From 0 to 1, oldest first.
        history: Vec<f32>,
    },
    Image(Lead),
    /// A bar in the palette and its 16 colours.
    Theme(Base16Palette),
    Bar(BarCorners),
    /// A web provider, the query and the URL it opens.
    Provider {
        icon: IconSource,
        query: SharedString,
        url: SharedString,
        url_query: SharedString,
        note: SharedString,
    },
    /// The bar over a workspace's windows.
    Workspace {
        windows: Vec<(Lead, SharedString)>,
    },
    /// A status ring with the module glyph, the status and two lines.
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
            .h(HERO_HEIGHT)
            .flex_none()
            .rounded(radius_px(12.))
            .overflow_hidden()
            .bg(colors.background);
        let tile = |side: f32, radius: f32| {
            div()
                .flex_none()
                .size(px(side))
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius_px(radius))
                .overflow_hidden()
                .bg(colors.surface_background)
                .border_1()
                .border_color(colors.border)
        };
        match self {
            Hero::App(lead) => well
                .flex()
                .items_center()
                .justify_center()
                .child(
                    tile(88., 22.).child(div().size(px(56.)).child(render_picture(
                        lead,
                        size(px(56.), px(56.)),
                        px(0.),
                        window,
                        cx,
                    ))),
                )
                .into_any_element(),
            Hero::Number {
                glyph,
                expression,
                steps,
                result,
            } => well
                .relative()
                .px(px(24.))
                .flex()
                .flex_col()
                .items_end()
                .justify_center()
                .gap(px(2.))
                .child(
                    div().absolute().left(px(20.)).top(px(20.)).child(
                        Icon::new(*glyph)
                            .size(IconSize::design(16.))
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
                .px(px(20.))
                .py(px(16.))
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
                        .size(px(28.))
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
                                    .border_1()
                                    .border_color(colors.border)
                            }
                        })
                        .child(
                            Icon::new(icon)
                                .size(IconSize::design(14.))
                                .color(if primary {
                                    Color::Custom(colors.background)
                                } else {
                                    Color::Default
                                }),
                        )
                };
                let controls = controls.clone().map(|controls| {
                    let MediaControls {
                        previous,
                        toggle,
                        next,
                    } = controls;
                    div()
                        .flex()
                        .gap(px(8.))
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
                    .gap(px(20.))
                    .pl(px(16.))
                    .pr(px(20.))
                    .child(
                        div()
                            .size(px(112.))
                            .flex_none()
                            .rounded(radius_px(8.))
                            .overflow_hidden()
                            .bg(colors.surface_background)
                            .child(render_picture(
                                cover,
                                size(px(112.), px(112.)),
                                radius_px(8.),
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
                            .gap(px(4.))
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
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(4.))
                                            .rounded(px(2.))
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
                let bars = history.iter().enumerate().skip(shown).map(|(ix, value)| {
                    let height = if peak > 0. {
                        4. + 50. * value / peak
                    } else {
                        4.
                    };
                    div()
                        .w(px(10.))
                        .h(px(height))
                        .flex_none()
                        .rounded_t(px(2.))
                        .bg(if ix == last {
                            colors.accent
                        } else {
                            colors.status.success
                        })
                });
                well.flex()
                    .items_center()
                    .gap(px(24.))
                    .px(px(20.))
                    .child(
                        div()
                            .relative()
                            .size(px(96.))
                            .flex_none()
                            .child(
                                div().absolute().left(px(-3.)).top(px(-3.)).child(
                                    CircularProgress::new(
                                        level.clamp(0., 1.) * 100.,
                                        100.,
                                        px(102.),
                                    )
                                    .stroke_width(px(6.))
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
                            .gap(px(8.))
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
                                    .h(px(72.))
                                    .flex()
                                    .items_end()
                                    .justify_end()
                                    .gap(px(3.))
                                    .overflow_hidden()
                                    .border_b_1()
                                    .border_color(colors.border)
                                    .children(bars),
                            ),
                    )
                    .into_any_element()
            }
            Hero::Image(lead) => well
                .child(render_picture(
                    lead,
                    size(HERO_WIDTH, HERO_HEIGHT),
                    radius_px(12.),
                    window,
                    cx,
                ))
                .into_any_element(),
            Hero::Theme(palette) => well
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(14.))
                .px(px(16.))
                .child(mini_bar(palette, 1.5, BarCorners::Pill).w(px(480.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .children(palette_rows(palette).map(|row| {
                            div().flex().gap(px(8.)).children(row.map(|color| {
                                div()
                                    .w(px(53.))
                                    .h(px(20.))
                                    .rounded(radius_px(4.))
                                    .bg(color)
                                    .border_1()
                                    .border_color(palette.base02)
                            }))
                        })),
                )
                .into_any_element(),
            Hero::Bar(corners) => {
                let palette = cx.theme().palette;
                let window_box = |width: f32| {
                    div()
                        .w(px(width))
                        .h(px(64.))
                        .rounded(radius_px(8.))
                        .bg(colors.surface_background)
                        .border_1()
                        .border_color(colors.border)
                };
                well.flex()
                    .flex_col()
                    .gap(px(15.))
                    .p(px(16.))
                    .child(mini_bar(&palette, 1.5, *corners).w(px(480.)))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .child(window_box(300.))
                            .child(window_box(168.)),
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
                .gap(px(20.))
                .px(px(24.))
                .child(tile(72., 18.).child(Icon::new(icon.clone()).size(IconSize::design(36.))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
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
                    .gap(px(10.))
                    .py(px(12.))
                    .child(mini_bar(&palette, 1., BarCorners::Pill).w(px(320.)))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .children(windows.iter().take(2).map(|(lead, title)| {
                                div()
                                    .w(px(182.))
                                    .h(px(84.))
                                    .p(px(8.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.))
                                    .rounded(radius_px(8.))
                                    .bg(colors.surface_background)
                                    .border_1()
                                    .border_color(colors.border)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(div().size(px(14.)).flex_none().child(
                                                render_picture(
                                                    lead,
                                                    size(px(14.), px(14.)),
                                                    px(0.),
                                                    window,
                                                    cx,
                                                ),
                                            ))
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
                                            .h(px(4.))
                                            .rounded(px(2.))
                                            .bg(colors.border)
                                    }))
                            })),
                    )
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
                .gap(px(24.))
                .px(px(28.))
                .child(
                    div()
                        .size(px(88.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border(px(3.))
                        .border_color(color.hsla(&colors))
                        .child(Icon::new(*glyph).size(IconSize::design(32.)).color(*color)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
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

/// base0B under 50 %, base0A to 80 %, base08 over.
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

/// The proposal bar in `palette`, 22 px high at scale 1: launcher, four
/// workspaces, the clock.
pub fn mini_bar(palette: &Base16Palette, scale: f32, corners: BarCorners) -> Div {
    let s = |value: f32| px(value * scale);
    let corner = |height: f32| match corners {
        BarCorners::Square => px(0.),
        BarCorners::Round => s(4.),
        BarCorners::Pill => s(height / 2.),
    };
    let glyph = |icon: IconName, color: Hsla| {
        Icon::new(icon)
            .size(IconSize::Exact(8. * scale))
            .color(Color::Custom(color))
    };
    let workspace = |icon: IconName| {
        div()
            .size(s(16.))
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(icon, palette.base04))
    };
    div()
        .h(s(22.))
        .flex()
        .items_center()
        .gap(s(4.))
        .child(
            div()
                .size(s(22.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(corner(22.))
                .bg(palette.base09)
                .child(
                    Icon::new(IconName::GlyphQuatrefoil)
                        .size(IconSize::Exact(12. * scale))
                        .color(Color::Custom(palette.base05)),
                ),
        )
        .child(
            div()
                .h(s(22.))
                .flex()
                .items_center()
                .gap(s(1.))
                .px(s(2.))
                .rounded(corner(22.))
                .bg(palette.base01)
                .border(s(1.))
                .border_color(palette.base02)
                .child(workspace(IconName::GlyphCircle))
                .child(workspace(IconName::GlyphSquircle))
                .child(
                    div()
                        .h(s(16.))
                        .px(s(5.))
                        .flex()
                        .items_center()
                        .gap(s(3.))
                        .rounded(corner(16.))
                        .bg(palette.base0d)
                        .child(glyph(IconName::GlyphPie, palette.base00))
                        .child(
                            div()
                                .font_family(crate::FontFamily::Mono.name())
                                .text_size(s(8.))
                                .text_color(palette.base00)
                                .child("3"),
                        ),
                )
                .child(workspace(IconName::GlyphRing)),
        )
        .child(div().flex_1())
        .child(
            div()
                .h(s(22.))
                .px(s(8.))
                .flex()
                .items_center()
                .rounded(corner(22.))
                .bg(palette.base01)
                .border(s(1.))
                .border_color(palette.base02)
                .font_family(crate::FontFamily::Mono.name())
                .text_size(s(9.))
                .text_color(palette.base05)
                .child("14:32"),
        )
}

/// A theme's grid thumbnail, 148 × 84: its bar, accents and two lines.
pub fn theme_thumbnail(palette: &Base16Palette) -> AnyElement {
    div()
        .relative()
        .size_full()
        .rounded(radius_px(7.))
        .bg(palette.base00)
        .child(
            mini_bar(palette, 0.425, BarCorners::Pill)
                .absolute()
                .left(px(6.))
                .top(px(8.))
                .w(px(136.)),
        )
        .child(
            div()
                .absolute()
                .left(px(10.))
                .top(px(36.))
                .flex()
                .gap(px(6.))
                .children(
                    palette_rows(palette)[1]
                        .map(|color| div().size(px(10.)).rounded_full().bg(color)),
                ),
        )
        .child(
            div()
                .absolute()
                .left(px(10.))
                .top(px(60.))
                .w(px(84.))
                .h(px(4.))
                .rounded(px(2.))
                .bg(palette.base03),
        )
        .child(
            div()
                .absolute()
                .left(px(10.))
                .top(px(70.))
                .w(px(56.))
                .h(px(4.))
                .rounded(px(2.))
                .bg(palette.base02),
        )
        .into_any_element()
}
