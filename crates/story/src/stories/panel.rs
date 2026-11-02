//! Panel - the chrome of every panel and popup, and the card inside one.
//!
//! A `Styled` extension, not an element, so a panel keeps its own id, focus
//! handle and scroll handle: `div().id("x").panel_surface(cx)`.

use gpui::{AnyElement, div};
use ui::patterns::{PanelSurface, surface_gap, surface_padding};

use crate::prelude::*;

const DEVICES: [(IconName, &str); 8] = [
    (IconName::Headphones, "WH-1000XM4"),
    (IconName::Mouse, "MX Master 3"),
    (IconName::Keyboard, "Keychron K2"),
    (IconName::Phone, "Pixel 7"),
    (IconName::Clock, "Galaxy Watch"),
    (IconName::Gamepad, "Xbox Controller"),
    (IconName::Volume, "SoundCore 2"),
    (IconName::Mouse, "ThinkPad Mouse"),
];

fn header(id: &str) -> impl IntoElement {
    h_flex()
        .min_h(px(32.))
        .pl(px(10.))
        .gap(Spacing::Medium.pixels())
        .child(
            div()
                .flex_1()
                .child(Label::new("Bluetooth").role(TextRole::Title)),
        )
        .child(IconButton::new(
            SharedString::from(format!("{id}-refresh")),
            IconName::Refresh,
        ))
}

fn panel(id: &str, rows: usize, error: bool, cx: &App) -> AnyElement {
    let colors = cx.theme().colors();
    v_flex()
        .id(SharedString::from(id.to_string()))
        .w(px(340.))
        .p(surface_padding())
        .gap(surface_gap())
        .panel_surface(cx)
        .when(error, |this| this.border_color(colors.status.error))
        .when(rows > 3, |this| this.h(px(320.)).overflow_y_scroll())
        .child(header(id))
        .child(SectionLabel::new("Paired").count(rows.to_string()))
        .child(
            v_flex().children(
                DEVICES
                    .iter()
                    .take(rows)
                    .enumerate()
                    .map(|(ix, (icon, name))| {
                        let row = ListItem::new(SharedString::from(format!("{id}-{ix}")))
                            .icon(*icon)
                            .label(*name);
                        if ix == 0 {
                            row.sublabel("Connected").end_slot(
                                Label::new("80%").role(TextRole::DataSm).color(Color::Muted),
                            )
                        } else {
                            row
                        }
                    }),
            ),
        )
        .into_any_element()
}

fn card(error: bool, cx: &App) -> AnyElement {
    let colors = cx.theme().colors();
    h_flex()
        .w(px(316.))
        .p(surface_padding())
        .gap(surface_gap())
        .panel_card(cx)
        .when(error, |this| {
            this.border_1().border_color(colors.status.error)
        })
        .child(IconButton::new(
            SharedString::from(format!("card-{error}")),
            IconName::Volume,
        ))
        .child(
            Slider::new(SharedString::from(format!("card-slider-{error}")), 60.)
                .step(1.)
                .show_value(true)
                .unit("%"),
        )
        .into_any_element()
}

pub struct PanelStory;

impl Render for PanelStory {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap(Spacing::XLarge.pixels())
            .child(example_group(
                "shell/panel",
                vec![
                    example(
                        "fit",
                        h_flex()
                            .gap(Spacing::XXXLarge.pixels())
                            .items_start()
                            .child(panel("fit", 3, false, cx))
                            .child(panel("fit-error", 3, true, cx))
                            .into_any_element(),
                    )
                    .description("base01, 1 px base02 border, radius 20, padding 12, gap 8."),
                    example(
                        "scroll",
                        h_flex()
                            .gap(Spacing::XXXLarge.pixels())
                            .child(panel("scroll", 8, false, cx))
                            .child(panel("scroll-error", 8, true, cx))
                            .into_any_element(),
                    )
                    .description("A fixed height that scrolls."),
                ],
            ))
            .child(example_group(
                "shell/card",
                vec![
                    example(
                        "default",
                        div()
                            .p(surface_padding())
                            .panel_surface(cx)
                            .child(card(false, cx))
                            .into_any_element(),
                    )
                    .description("A base00 well, radius 8 (20 - 12), no border."),
                    example(
                        "error",
                        div()
                            .p(surface_padding())
                            .panel_surface(cx)
                            .child(card(true, cx))
                            .into_any_element(),
                    ),
                ],
            ))
    }
}

pub fn build(_window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_cx| PanelStory).into()
}
