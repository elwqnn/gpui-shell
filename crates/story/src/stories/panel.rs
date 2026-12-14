//! Panel - the chrome of every panel and popup, and the card inside one.
//!
//! A `Styled` extension, not an element, so a panel keeps its own id, focus
//! handle and scroll handle: `div().id("x").panel_surface(cx)`.

use gpui::{AnyElement, ScrollHandle, div};
use ui::patterns::{PanelSurface, panel_scrollbar, surface_gap, surface_padding};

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

fn content(id: &str, rows: usize) -> impl IntoElement {
    v_flex()
        .gap(surface_gap())
        .child(PanelHeader::new("Bluetooth").child(IconButton::new(
            SharedString::from(format!("{id}-refresh")),
            IconName::Refresh,
        )))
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
                                Label::new("80%").size(TextRole::DataSm).color(Color::Muted),
                            )
                        } else {
                            row
                        }
                    }),
            ),
        )
}

fn fit(id: &str, error: bool, cx: &App) -> AnyElement {
    div()
        .w(px(340.))
        .p(surface_padding())
        .panel_surface(cx)
        .when(error, |this| this.error_tone(cx))
        .child(content(id, 3))
        .into_any_element()
}

fn scroll(id: &str, error: bool, handle: &ScrollHandle, cx: &App) -> AnyElement {
    div()
        .relative()
        .flex()
        .w(px(340.))
        .h(px(320.))
        .p(surface_padding())
        .panel_surface(cx)
        .when(error, |this| this.error_tone(cx))
        .child(
            div()
                .id(SharedString::from(id.to_string()))
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(content(id, DEVICES.len())),
        )
        .child(panel_scrollbar(handle.clone()))
        .into_any_element()
}

fn card(error: bool, cx: &App) -> AnyElement {
    h_flex()
        .w(px(316.))
        .p(surface_padding())
        .gap(surface_gap())
        .panel_card(cx)
        .when(error, |this| this.error_tone(cx))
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

pub struct PanelStory {
    scroll: ScrollHandle,
    scroll_error: ScrollHandle,
}

impl Render for PanelStory {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap(Spacing::XLarge.pixels())
            .child(example_group(
                "shell/panel",
                vec![
                    example(
                        "fit · default, error",
                        h_flex()
                            .gap(Spacing::XXXLarge.pixels())
                            .items_start()
                            .child(fit("fit", false, cx))
                            .child(fit("fit-error", true, cx))
                            .into_any_element(),
                    ),
                    example(
                        "scroll · default, error",
                        h_flex()
                            .gap(Spacing::XXXLarge.pixels())
                            .child(scroll("scroll", false, &self.scroll, cx))
                            .child(scroll("scroll-error", true, &self.scroll_error, cx))
                            .into_any_element(),
                    ),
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
                    ),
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
    cx.new(|_cx| PanelStory {
        scroll: ScrollHandle::new(),
        scroll_error: ScrollHandle::new(),
    })
    .into()
}
