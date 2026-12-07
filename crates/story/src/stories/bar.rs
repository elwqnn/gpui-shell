//! Bar - the edge-anchored status surface, the segments in it and the chips
//! inside those.
//!
//! Shown at both orientations, because that is where bar work goes wrong:
//! the same widget has to read as a pill on a horizontal bar and as a stack
//! on a vertical one. The last two examples are the two looks: blocky
//! (square, flush, full-height) and the floating islands.

use gpui::{AnyElement, Pixels, div};
use ui::patterns::{
    BarChip, BarCtx, BarEdge, BarRhythm, BarSegment, BarShape, BarSpec, BarStyle, BarSurface,
    ScreenFrame,
};

use ui::patterns::frame::FrameSides;

use crate::prelude::*;

const BAR: Pixels = px(32.);

/// Width of the vertical example bar.
const VERTICAL_BAR: Pixels = px(44.);

/// The chips' chrome comes from the shell's own spec, never the story's.
fn attached(vertical: bool, cx: &App) -> BarCtx {
    BarSpec {
        edge: if vertical {
            BarEdge::Left
        } else {
            BarEdge::Top
        },
        style: BarStyle::Attached,
        ..BarSpec::default()
    }
    .ctx(cx.theme())
}

/// Stand-in widgets. The real ones are entities wired to services; what the
/// pattern sees is an element.
fn chip(icon: IconName, label: &'static str, vertical: bool, cx: &App) -> AnyElement {
    BarChip::new(&attached(vertical, cx), content(icon, label, vertical))
        .id(label)
        .interactive(true)
        .into_any_element()
}

fn content(icon: IconName, label: &'static str, vertical: bool) -> AnyElement {
    if vertical {
        v_flex()
            .items_center()
            .gap(px(2.))
            .whitespace_nowrap()
            .child(Icon::new(icon).size(IconSize::Medium))
            .child(Label::new(label).size(TextSize::XSmall))
            .into_any_element()
    } else {
        h_flex()
            .items_center()
            .gap(px(4.))
            .child(Icon::new(icon).size(IconSize::Medium))
            .child(Label::new(label).size(TextSize::Small))
            .into_any_element()
    }
}

fn group(icons: &[IconName], vertical: bool, cx: &App) -> AnyElement {
    let dots = icons
        .iter()
        .map(|icon| Icon::new(*icon).size(IconSize::Medium).into_any_element());

    BarChip::new(
        &attached(vertical, cx),
        div()
            .flex()
            .when(vertical, |el| el.flex_col())
            .items_center()
            .gap(px(3.))
            .children(dots),
    )
    .grouped(true)
    .into_any_element()
}

/// An invisible segment: what every style but bubbles wraps its entries in.
fn flush(widgets: impl IntoIterator<Item = AnyElement>) -> AnyElement {
    BarSegment::new(false).children(widgets).into_any_element()
}

fn horizontal_bar(cx: &App) -> AnyElement {
    div()
        .w_full()
        .h(BAR)
        .child(
            BarSurface::new(BarEdge::Top)
                .border(true)
                .padding(BarRhythm::derive(BarCtx::island()).unit)
                .start([flush([
                    chip(IconName::Layout, "1", false, cx),
                    group(&[IconName::Cpu, IconName::MemoryStick], false, cx),
                ])])
                .center([flush([chip(IconName::Layers, "zed - bar.rs", false, cx)])])
                .end([flush([
                    chip(IconName::Volume, "62%", false, cx),
                    chip(IconName::Battery, "84%", false, cx),
                    chip(IconName::Clock, "09:41", false, cx),
                ])]),
        )
        .into_any_element()
}

fn vertical_bar(cx: &App) -> AnyElement {
    div()
        .w(VERTICAL_BAR)
        .h(px(320.))
        .child(
            BarSurface::new(BarEdge::Left)
                .border(true)
                .start([
                    chip(IconName::Layout, "1", true, cx),
                    group(&[IconName::Cpu, IconName::MemoryStick], true, cx),
                ])
                .end([
                    chip(IconName::Volume, "62", true, cx),
                    chip(IconName::Clock, "9:41", true, cx),
                ]),
        )
        .into_any_element()
}

fn floating_bar(cx: &App) -> AnyElement {
    div()
        .w_full()
        .h(px(48.))
        .p(px(8.))
        .child(
            BarSurface::new(BarEdge::Top)
                .shape(BarShape::Floating {
                    radius: Radius::XLarge.pixels(),
                })
                .border(true)
                .padding(BarRhythm::derive(BarCtx::island()).unit)
                .start([chip(IconName::Layout, "1", false, cx)])
                .end([chip(IconName::Clock, "09:41", false, cx)]),
        )
        .into_any_element()
}

fn framed_screen(cx: &App) -> AnyElement {
    let colors = cx.theme().colors();
    div()
        .relative()
        .w(px(480.))
        .h(px(270.))
        .bg(colors.background)
        .child(
            div().absolute().size_full().child(
                // The bar is the top side; it is laid out inside the two
                // side bands, so the frame paints the corners under it.
                ScreenFrame::new(FrameSides::new(px(6.), Some((BarEdge::Top, BAR)), None))
                    .bar_border(true),
            ),
        )
        .child(
            div().absolute().left(px(6.)).right(px(6.)).h(BAR).child(
                BarSurface::new(BarEdge::Top)
                    .shape(BarShape::Framed)
                    .padding(BarRhythm::derive(BarCtx::island()).unit)
                    .start([chip(IconName::Layout, "1", false, cx)])
                    .end([chip(IconName::Clock, "09:41", false, cx)]),
            ),
        )
        .into_any_element()
}

/// A chip with no background or border - what `widget_background = false`
/// and `widget_border = false` in the bar config look like.
fn bare_chips(cx: &App) -> AnyElement {
    let ctx = BarSpec {
        style: BarStyle::Attached,
        widget_background: false,
        widget_border: false,
        ..BarSpec::default()
    }
    .ctx(cx.theme());
    div()
        .flex()
        .items_center()
        .child(
            BarChip::new(
                &ctx,
                h_flex()
                    .items_center()
                    .gap(px(4.))
                    .child(Icon::new(IconName::Wifi).size(IconSize::Medium))
                    .child(Label::new("Home").size(TextSize::Small)),
            )
            .id("home"),
        )
        .child(
            BarChip::new(&ctx, Label::new("09:41").size(TextSize::Small))
                .id("clock")
                .interactive(true),
        )
        .into_any_element()
}

/// Reference A: an attached bar with no border, `widget_stretch = true` and
/// bare chips, at `radius_scale = 0`. Chips fill the bar's thickness and
/// touch; workspace cells are full-height squares.
fn blocky_bar(cx: &App) -> AnyElement {
    let colors = cx.theme().colors();
    let ctx = BarSpec {
        style: BarStyle::Attached,
        show_border: false,
        widget_stretch: true,
        ..BarSpec::default()
    }
    .ctx(cx.theme());
    let stretched = |content: AnyElement| BarChip::new(&ctx, content).into_any_element();
    let cell = |label: &'static str, active: bool, occupied: bool| {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(BAR)
            .rounded(Radius::Small.pixels())
            .bg(if active {
                colors.accent
            } else if occupied {
                colors.elevated_surface_background
            } else {
                gpui::transparent_black()
            })
            .child(
                Label::new(label)
                    .size(TextSize::Small)
                    .color(Color::Custom(if active {
                        colors.background
                    } else {
                        colors.text
                    })),
            )
    };
    let cells = BarChip::new(
        &ctx,
        h_flex()
            .child(cell("1", false, true))
            .child(cell("2", true, true))
            .child(cell("3", false, false))
            .child(cell("4", false, false)),
    )
    .grouped(true)
    .into_any_element();
    let icons = |names: &[IconName]| {
        h_flex()
            .gap(px(8.))
            .children(
                names
                    .iter()
                    .map(|name| Icon::new(*name).size(IconSize::Medium)),
            )
            .into_any_element()
    };

    div()
        .w_full()
        .h(BAR)
        .child(
            BarSurface::new(BarEdge::Top)
                .border(false)
                .start([flush([
                    stretched(
                        Icon::new(IconName::Layers)
                            .size(IconSize::Medium)
                            .color(Color::Custom(ctx.ink.text))
                            .into_any_element(),
                    ),
                    cells,
                    stretched(content(IconName::Cpu, "12%", false)),
                ])])
                .center([flush([stretched(content(
                    IconName::Globe,
                    "FIREFOX  gpui-shell/crates/app/src/bar",
                    false,
                ))])])
                .end([
                    flush([stretched(content(
                        IconName::Play,
                        "Boards of Canada",
                        false,
                    ))]),
                    flush([stretched(content(IconName::Bell, "3", false))]),
                    flush([stretched(icons(&[
                        IconName::Wifi,
                        IconName::Volume,
                        IconName::Bluetooth,
                        IconName::Battery,
                    ]))]),
                    flush([stretched(content(
                        IconName::Clock,
                        "MON 19 OCT  14:32",
                        false,
                    ))]),
                ]),
        )
        .into_any_element()
}

pub struct BarStory;

impl Render for BarStory {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap(Spacing::XLarge.pixels())
            .child(example_group(
                "Bar",
                vec![
                    example("Horizontal", horizontal_bar(cx)).description(
                        "Start, centre and end sections; only the screen edge is bordered.",
                    ),
                    example("Vertical", vertical_bar(cx))
                        .description("Chips stack, radii tighten, labels drop a size."),
                    example("Floating", floating_bar(cx))
                        .description("Inset from the edges, rounded and bordered all around."),
                    example("Frame", framed_screen(cx)).description(
                        "The bar carried around the screen, with rounded inner corners.",
                    ),
                    example("Chip without chrome", bare_chips(cx)).description(
                        "Background and border are the app's call, so both are optional.",
                    ),
                ],
            ))
            .child(example_group(
                "Reference looks",
                vec![
                    example("Blocky (reference A)", blocky_bar(cx)).description(
                        "attached, no border, widget_stretch, radius_scale 0: flush full-height \
                         segments and square cells. Set Radius to 0 in the sidebar.",
                    ),
                    example("Islands", super::bar_states::sample(cx)).description(
                        "bubbles, the stock look: one island per entry, shared islands for \
                         nested lists. The Bar group has one story per Figma state.",
                    ),
                ],
            ))
    }
}

pub fn build(_window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_cx| BarStory).into()
}
