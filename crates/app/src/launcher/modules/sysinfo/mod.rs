pub mod config;

use gpui::{App, Context};
use services::{SysInfoData, SysInfoSample};
use ui::IconName;

use self::config::SysInfoConfig;
use crate::launcher::action::{Action, ActionPanel};
use crate::launcher::content::{
    Content, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphPie;

pub fn descriptor(config: &SysInfoConfig) -> ModuleDescriptor {
    ModuleDescriptor::new(
        ModuleMeta {
            id: "sysinfo",
            prefix: config.prefix.clone().into(),
            name: "System Info",
            icon: GLYPH,
            description: "CPU, memory, temperature, network and disks at a glance",
        },
        SysInfoModule::new,
    )
    .preview(preview)
}

fn preview(meta: &ModuleMeta, cx: &App) -> Inspector {
    let sysinfo = AppState::sysinfo(cx);
    let data = sysinfo.get();
    let (metrics, _) = metrics(&data, &sysinfo.history());
    let mut inspector = meta
        .inspector()
        .fact("CPU", format!("{} %", data.cpu_usage))
        .fact("Memory", format!("{} %", data.memory_usage));
    if let Some(cpu) = metrics.into_iter().next() {
        inspector = inspector.hero(hero(&cpu));
    }
    inspector
}

pub struct SysInfoModule {
    data: SysInfoData,
    history: Vec<SysInfoSample>,
}

impl SysInfoModule {
    fn new(cx: &mut Context<Self>) -> Self {
        let subscriber = AppState::sysinfo(cx).clone();
        watch(cx, subscriber.subscribe(), |this, data, cx| {
            this.data = data;
            cx.notify();
        });
        watch(cx, subscriber.history_signal(), |this, history, cx| {
            this.history = history;
            cx.notify();
        });
        Self {
            data: subscriber.get(),
            history: subscriber.history(),
        }
    }
}

struct Metric {
    id: &'static str,
    title: String,
    subtitle: &'static str,
    level: Option<f32>,
    reading: String,
    history: Vec<f32>,
    unit: &'static str,
    facts: Vec<(&'static str, String)>,
}

fn series(history: &[SysInfoSample], value: impl Fn(&SysInfoSample) -> f32) -> Vec<f32> {
    history.iter().map(value).collect()
}

fn peak_and_average(history: &[f32]) -> (f32, f32) {
    if history.is_empty() {
        return (0., 0.);
    }
    let peak = history.iter().copied().fold(0f32, f32::max);
    let average = history.iter().sum::<f32>() / history.len() as f32;
    (peak, average)
}

fn percent(
    id: &'static str,
    title: &str,
    subtitle: &'static str,
    value: u32,
    history: Vec<f32>,
) -> Metric {
    Metric {
        id,
        title: title.to_string(),
        subtitle,
        level: Some(value as f32 / 100.),
        reading: format!("{value} %"),
        history,
        unit: "%",
        facts: Vec::new(),
    }
}

fn metrics(data: &SysInfoData, samples: &[SysInfoSample]) -> (Vec<Metric>, Vec<Metric>) {
    let temperature = data
        .temperature
        .map_or("n/a".to_string(), |t| format!("{t} °C"));
    let mut cpu = percent(
        "cpu",
        "CPU",
        "Processor load",
        data.cpu_usage,
        series(samples, |s| s.cpu_usage as f32),
    );
    cpu.facts.push(("Load", format!("{} %", data.cpu_usage)));
    cpu.facts.push(("Package", temperature.clone()));

    let mut memory = percent(
        "memory",
        "Memory",
        "Memory in use",
        data.memory_usage,
        series(samples, |s| s.memory_usage as f32),
    );
    memory
        .facts
        .push(("Used", format!("{:.1} GB", data.memory_used_gb)));
    memory
        .facts
        .push(("Total", format!("{:.1} GB", data.memory_total_gb)));

    let mut swap = percent(
        "swap",
        "Swap",
        "Swap memory in use",
        data.swap_usage,
        series(samples, |s| s.swap_usage as f32),
    );
    swap.facts.push(("Used", format!("{} %", data.swap_usage)));

    let temperature_metric = Metric {
        id: "temperature",
        title: "Temperature".into(),
        subtitle: "CPU package",
        level: data.temperature.map(|t| t as f32 / 100.),
        reading: temperature.clone(),
        history: series(samples, |s| s.temperature.unwrap_or(0) as f32),
        unit: "°C",
        facts: vec![("Package", temperature)],
    };

    let net = &data.network;
    let network = Metric {
        id: "network",
        title: "Network".into(),
        subtitle: "Download and upload",
        level: None,
        reading: format!("{} / {} KB/s", net.download_speed, net.upload_speed),
        history: series(samples, |s| s.network as f32),
        unit: "KB/s",
        facts: vec![
            ("Down", net.download_str()),
            ("Up", net.upload_str()),
            ("IP", net.ip.clone().unwrap_or_else(|| "none".into())),
        ],
    };

    let disks = data
        .disks
        .iter()
        .map(|disk| Metric {
            id: "disk",
            title: disk.mount_point.clone(),
            subtitle: "Disk usage",
            level: Some(disk.usage_percent as f32 / 100.),
            reading: format!("{} %", disk.usage_percent),
            history: Vec::new(),
            unit: "%",
            facts: vec![
                ("Used", format!("{:.1} GB", disk.used_gb)),
                ("Total", format!("{:.1} GB", disk.total_gb)),
                ("Usage", format!("{} %", disk.usage_percent)),
            ],
        })
        .collect();

    (vec![cpu, memory, swap, temperature_metric, network], disks)
}

fn round(value: f32, unit: &str) -> String {
    format!("{value:.0} {unit}")
}

fn hero(metric: &Metric) -> Hero {
    let (peak, average) = peak_and_average(&metric.history);
    let summary = if metric.history.is_empty() {
        "no history".to_string()
    } else {
        format!(
            "peak {} · avg {}",
            round(peak, metric.unit),
            round(average, metric.unit)
        )
    };
    Hero::Metric {
        level: metric.level.unwrap_or(0.),
        reading: metric.reading.clone().into(),
        summary: summary.into(),
        history: metric
            .history
            .iter()
            .map(|value| if peak > 0. { value / peak } else { 0. })
            .collect(),
    }
}

fn item(metric: Metric, actions: &ActionPanel) -> Item {
    let (peak, average) = peak_and_average(&metric.history);
    let mut facts = metric.facts.clone();
    if !metric.history.is_empty() {
        facts.push(("Peak 60 s", round(peak, metric.unit)));
        facts.push(("Average 60 s", round(average, metric.unit)));
    }
    let mut inspector = Inspector::new(metric.title.clone())
        .hero(hero(&metric))
        .subtitle(metric.subtitle)
        .facts(
            facts
                .into_iter()
                .map(|(label, value)| crate::launcher::content::Fact::new(label, value)),
        );
    if !actions.is_empty() {
        inspector = inspector.related(action_rows(actions));
    }
    let mut meta = Meta::text(metric.reading.clone());
    if let Some(level) = metric.level {
        meta = meta.meter(level);
    }
    Item::new(format!("{}:{}", metric.id, metric.title), metric.title)
        .icon(Lead::glyph(GLYPH))
        .meta(meta)
        .actions(actions.clone())
        .inspector(inspector)
}

impl LauncherPage for SysInfoModule {
    fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
        let mut actions = ActionPanel::new();
        if let Some(ip) = &self.data.network.ip {
            actions = actions.action(Action::copy(ip.clone()).title("Copy IP"));
        }
        let (metrics, disks) = metrics(&self.data, &self.history);
        List::new()
            .placeholder("Filter metrics…")
            .unit("metric")
            .actions(actions.clone())
            .section(Section::new("Metrics").items(metrics.into_iter().map(|m| item(m, &actions))))
            .section(Section::new("Disks").items(disks.into_iter().map(|m| item(m, &actions))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_and_average_of_the_history() {
        assert_eq!(peak_and_average(&[]), (0., 0.));
        assert_eq!(peak_and_average(&[2., 4., 6.]), (6., 4.));
    }
}
