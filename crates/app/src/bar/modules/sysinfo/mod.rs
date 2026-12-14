//! SysInfo widget showing CPU and memory usage in the bar.
//!
//! Clicking the widget opens the launcher's system info module.

use gpui::{AnyElement, Context, Window, prelude::*};
use services::SysInfoData;
use ui::patterns::Chrome;
use ui::patterns::bar::parts;
use ui::{IconName, Level, Thresholds};

mod config;
pub use config::SysInfoConfig;

use super::{BarCtx, BarWidget, BarWidgetDescriptor, BarWidgetMeta, boxed, style};
use crate::config::ActiveConfig;
use crate::launcher;
use crate::launcher::modules::config::schema::Field;
use crate::launcher::modules::sysinfo::SysInfoModule;
use crate::launcher::page::Module;
use crate::state::{AppState, Watched};

pub const fn descriptor() -> BarWidgetDescriptor {
    BarWidgetDescriptor::new(
        BarWidgetMeta {
            name: "SysInfo",
            aliases: &[],
            label: "System info",
            description: "CPU, memory and temperature readouts.",
            icon: IconName::Cpu,
        },
        |cx| boxed(cx, SysInfo::new),
    )
    .settings(|label| Field::nested("sysinfo", label, |m| &m.sysinfo, |m| &mut m.sysinfo))
}

/// SysInfo widget showing CPU and memory usage in the bar.
pub struct SysInfo {
    data: Watched<SysInfoData>,
}

struct SysInfoStat {
    icon: IconName,
    text: String,
    level: Level,
}

impl SysInfo {
    /// Create a new SysInfo widget.
    pub fn new(cx: &mut Context<Self>) -> Self {
        SysInfo {
            data: Watched::new(cx, AppState::sysinfo, |this| &mut this.data),
        }
    }

    fn stats(&self, ctx: &BarCtx, config: &SysInfoConfig) -> Vec<SysInfoStat> {
        let mut stats = Vec::new();

        let usage = |usage: u32| Level::from_ratio(usage as f32, &Thresholds::USAGE);
        // Past the error threshold the icon swaps too, not only the colour.
        let hot = |level: Level, hot: IconName, idle: IconName| {
            if level == Level::Error { hot } else { idle }
        };

        if config.show_cpu {
            let cpu_usage = self.data.cpu_usage;
            let level = usage(cpu_usage);
            stats.push(SysInfoStat {
                icon: hot(level, IconName::Flame, IconName::Cpu),
                text: style::compact_percent(ctx, cpu_usage),
                level,
            });
        }

        if config.show_memory {
            let memory_usage = self.data.memory_usage;
            let level = usage(memory_usage);
            stats.push(SysInfoStat {
                icon: hot(level, IconName::ArrowDownUp, IconName::MemoryStick),
                text: style::compact_percent(ctx, memory_usage),
                level,
            });
        }

        if config.show_temp
            && let Some(temp) = self.data.temperature
        {
            let level = Level::from_ratio(temp as f32, &Thresholds::TEMPERATURE);
            stats.push(SysInfoStat {
                // A warm reading already earns the flame.
                icon: if level == Level::Neutral {
                    IconName::Thermometer
                } else {
                    IconName::Flame
                },
                text: if ctx.vertical {
                    temp.to_string()
                } else {
                    format!("{temp}°C")
                },
                level,
            });
        }

        stats
    }
}

impl BarWidget for SysInfo {
    fn render(&mut self, ctx: &BarCtx, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let stats = self.stats(ctx, &cx.config().bar.modules.sysinfo);

        style::button(
            "sysinfo-widget",
            cx.listener(|_, _, _, cx| {
                launcher::open(SysInfoModule::DESCRIPTOR.id, cx);
            }),
        )
        .child(
            parts::stats(ctx).children(
                stats
                    .into_iter()
                    .map(|stat| parts::stat(ctx, stat.icon, stat.text, stat.level)),
            ),
        )
        .into_any_element()
    }

    fn chrome(&self) -> Chrome {
        Chrome::STATS
    }
}
