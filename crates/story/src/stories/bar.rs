//! Bar - the edge-anchored status surface, in every style at both
//! orientations, through the builder `Bar::render` uses.
//!
//! Sizes, radii and fills come from the workbench's profile (or a fresh
//! config) and the tokens; the story picks only the style and the edge.

use gpui::{AnyElement, div};
use ui::patterns::{BarEdge, BarSpec, BarStyle};

use super::bar_states;
use crate::prelude::*;

/// Each style the shell draws: (label, style, framed, description).
const STYLES: [(&str, BarStyle, bool, &str); 4] = [
    (
        "Bubbles",
        BarStyle::Bubbles,
        false,
        "One island per entry, shared islands for nested lists.",
    ),
    (
        "Attached",
        BarStyle::Attached,
        false,
        "Flush with the screen edge; only the inner edge is bordered.",
    ),
    (
        "Floating",
        BarStyle::Floating,
        false,
        "Inset from the edges, rounded and bordered all around.",
    ),
    (
        "Framed",
        BarStyle::Attached,
        true,
        "Attached with the screen frame on: the bar is one side of the frame.",
    ),
];

fn bar(id: &'static str, edge: BarEdge, style: BarStyle, framed: bool, cx: &App) -> AnyElement {
    let spec = BarSpec {
        edge,
        style,
        framed,
        ..bar_states::spec(cx)
    };
    bar_states::on_screen(id, spec, bar_states::surface(spec, cx)).into_any_element()
}

pub struct BarStory;

impl Render for BarStory {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let top = STYLES
            .iter()
            .map(|&(name, style, framed, description)| {
                example(name, bar(name, BarEdge::Top, style, framed, cx)).description(description)
            })
            .collect();
        // Vertical bars side by side, so each keeps a screen's height.
        let left = h_flex()
            .items_start()
            .gap(Spacing::XLarge.pixels())
            .children(STYLES.iter().map(|&(name, style, framed, _)| {
                div()
                    .flex_1()
                    .child(example(name, bar(name, BarEdge::Left, style, framed, cx)))
            }));
        v_flex()
            .gap(Spacing::XLarge.pixels())
            .child(example_group("Top", top))
            .child(example_group("Left", vec![]))
            .child(left)
    }
}

pub fn build(_window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_cx| BarStory).into()
}
