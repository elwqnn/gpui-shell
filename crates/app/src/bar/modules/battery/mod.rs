//! Battery widget that displays battery status using the UPower service.

mod config;
pub use config::BatteryConfig;

use gpui::{AnyElement, Context, Window, div, prelude::*};
use services::{BatteryLevel, UPowerData};
use ui::IconName;
use ui::patterns::Chrome;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::ActiveConfig;
use crate::launcher::modules::config::schema::Field;
use crate::state::{AppState, Watched};
use crate::windows::tooltip_zone;

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "Battery",
            aliases: &[],
            label: "Battery",
            description: "Charge level and charging state.",
            icon: IconName::Battery,
        },
        |cx| boxed(cx, Battery::new),
    )
    .settings(|label| Field::nested("battery", label, |m| &m.battery, |m| &mut m.battery))
}

/// A battery widget that displays the current battery percentage and status.
pub struct Battery {
    data: Watched<UPowerData>,
}

impl Battery {
    /// Create a new battery widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Battery {
            data: Watched::new(cx, AppState::upower, |this| &mut this.data),
        }
    }
}

impl BarWidget for Battery {
    fn render(&mut self, ctx: &BarCtx, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let config = &cx.config().bar.modules.battery;
        match style::battery(ctx, &self.data, config.show_icon, config.show_percentage) {
            Some(block) => block
                .id("battery-widget")
                .relative()
                .children(crate::status::battery_line(&self.data).map(|text| {
                    tooltip_zone(
                        "battery-widget",
                        cx.config().bar.position,
                        (text.into(), None),
                        window,
                        cx,
                    )
                }))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn chrome(&self) -> Chrome {
        let chip = self
            .data
            .battery
            .as_ref()
            .is_some_and(|battery| battery.level() != BatteryLevel::Normal);
        Chrome::BATTERY
            .hidden(self.data.battery.is_none())
            .with_chips(chip, chip)
    }
}
