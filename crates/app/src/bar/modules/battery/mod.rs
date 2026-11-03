//! Battery widget that displays battery status using the UPower service.

mod config;
pub use config::BatteryConfig;

use gpui::{AnyElement, Context, Window, div, prelude::*};
use services::UPowerData;
use ui::IconName;
use ui::patterns::IslandEnds;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, BarWidgetShell, boxed, style};
use crate::config::ActiveConfig;
use crate::state::AppState;
use crate::state::watch;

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
}

/// A battery widget that displays the current battery percentage and status.
pub struct Battery {
    data: UPowerData,
}

impl Battery {
    /// Create a new battery widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let subscriber = AppState::upower(cx).clone();
        let initial_data = subscriber.get();

        watch(cx, subscriber.subscribe(), |this, data, cx| {
            this.data = data;
            cx.notify();
        });

        Battery { data: initial_data }
    }

    fn render(&self, ctx: &BarCtx, config: &BatteryConfig) -> AnyElement {
        match style::battery(ctx, &self.data, config.show_icon, config.show_percentage) {
            Some(block) => block.id("battery-widget").into_any_element(),
            None => div().into_any_element(),
        }
    }
}

impl BarWidget for Battery {
    fn shell(&self) -> BarWidgetShell {
        if self.data.battery.is_some() {
            BarWidgetShell::Standard
        } else {
            BarWidgetShell::Hidden
        }
    }

    fn ends(&self) -> IslandEnds {
        let chip = self
            .data
            .battery
            .as_ref()
            .is_some_and(|battery| battery.is_low());
        IslandEnds::STATUS.with_chips(chip, chip)
    }

    fn render_vertical(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, &cx.config().bar.modules.battery)
    }

    fn render_horizontal(
        &mut self,
        ctx: &BarCtx,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render(ctx, &cx.config().bar.modules.battery)
    }
}
