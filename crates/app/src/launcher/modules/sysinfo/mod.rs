use gpui::{App, AppContext, Context};
use services::{SysInfoData, SysInfoSample};
use ui::{IconName, format};

use crate::launcher::action::{Action, ActionPanel};
use crate::launcher::content::{
    Content, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, ModuleMeta, Page};
use crate::state::{AppState, Watched, watch};

const GLYPH: IconName = IconName::GlyphPie;

impl Module for SysInfoModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "sysinfo",
        name: "System Info",
        icon: GLYPH,
        description: "CPU, memory, temperature, network and disks at a glance",
        prefix: ";sys",
        aliases: &[],
        fallback: false,
        search: None,
        build: |_, cx| Page::new(cx.new(SysInfoModule::new)),
        preview: Some(preview),
        keys: |c| c.sysinfo.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.sysinfo, |c| &mut c.sysinfo),
    };
}

fn preview(meta: &ModuleMeta, cx: &App) -> Inspector {
    let sysinfo = AppState::sysinfo(cx);
    let data = sysinfo.get();
    let (metrics, _) = metrics(&data, &sysinfo.history());
    let mut inspector = meta
        .inspector()
        .fact("CPU", format::percent(data.cpu_usage))
        .fact("Memory", format::percent(data.memory_usage));
    if let Some(cpu) = metrics.into_iter().next() {
        inspector = inspector.hero(hero(&cpu));
    }
    inspector
}

pub struct SysInfoModule {
    data: Watched<SysInfoData>,
    history: Vec<SysInfoSample>,
}

impl SysInfoModule {
    fn new(cx: &mut Context<Self>) -> Self {
        let subscriber = AppState::sysinfo(cx).clone();
        watch(cx, subscriber.history_signal(), |this, history, cx| {
            this.history = history;
            cx.notify();
        });
        Self {
            data: Watched::new(cx, AppState::sysinfo, |this| &mut this.data),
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
    /// Formats a value of `history` (peak, average).
    format: fn(f32) -> String,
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
        reading: format::percent(value),
        history,
        format: format::percent::<f32>,
        facts: Vec::new(),
    }
}

/// 60 s at the 5 s poll.
const SAMPLES: usize = 12;

fn metrics(data: &SysInfoData, samples: &[SysInfoSample]) -> (Vec<Metric>, Vec<Metric>) {
    let samples = &samples[samples.len().saturating_sub(SAMPLES)..];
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
    cpu.facts.push(("Load", format::percent(data.cpu_usage)));
    cpu.facts.push(("Package", temperature.clone()));

    let mut memory = percent(
        "memory",
        "Memory",
        "Memory in use",
        data.memory_usage,
        series(samples, |s| s.memory_usage as f32),
    );
    memory.facts.push(("Used", format::bytes(data.memory_used)));
    memory
        .facts
        .push(("Total", format::bytes(data.memory_total)));

    let mut swap = percent(
        "swap",
        "Swap",
        "Swap memory in use",
        data.swap_usage,
        series(samples, |s| s.swap_usage as f32),
    );
    swap.facts.push(("Used", format::percent(data.swap_usage)));

    let temperature_metric = Metric {
        id: "temperature",
        title: "Temperature".into(),
        subtitle: "CPU package",
        level: data.temperature.map(|t| t as f32 / 100.),
        reading: temperature.clone(),
        history: series(samples, |s| s.temperature.unwrap_or(0) as f32),
        format: |v| format!("{v:.0} °C"),
        facts: vec![("Package", temperature)],
    };

    let net = &data.network;
    let network = Metric {
        id: "network",
        title: "Network".into(),
        subtitle: "Download and upload",
        level: None,
        reading: format!(
            "{} / {}",
            format::rate(net.download_speed),
            format::rate(net.upload_speed)
        ),
        history: series(samples, |s| (s.download + s.upload) as f32),
        format: format::rate::<f32>,
        facts: vec![
            ("Down", format::rate(net.download_speed)),
            ("Up", format::rate(net.upload_speed)),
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
            reading: format::percent(disk.usage_percent),
            history: Vec::new(),
            format: format::percent::<f32>,
            facts: vec![
                ("Used", format::bytes(disk.used)),
                ("Total", format::bytes(disk.total)),
                ("Usage", format::percent(disk.usage_percent)),
            ],
        })
        .collect();

    (vec![cpu, memory, swap, temperature_metric, network], disks)
}

fn hero(metric: &Metric) -> Hero {
    let (peak, average) = peak_and_average(&metric.history);
    let summary = if metric.history.is_empty() {
        "no history".to_string()
    } else {
        format!(
            "peak {} · avg {}",
            (metric.format)(peak),
            (metric.format)(average)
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

fn item(actions: ActionPanel, metric: Metric) -> Item {
    let (peak, average) = peak_and_average(&metric.history);
    let mut facts = metric.facts.clone();
    if !metric.history.is_empty() {
        facts.push(("Peak 60 s", (metric.format)(peak)));
        facts.push(("Average 60 s", (metric.format)(average)));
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
        inspector = inspector.related(action_rows(&actions));
    }
    let mut meta = Meta::text(metric.reading.clone());
    if let Some(level) = metric.level {
        meta = meta.meter(level);
    }
    Item::new(format!("{}:{}", metric.id, metric.title), metric.title)
        .icon(Lead::glyph(GLYPH))
        .meta(meta)
        .actions(actions)
        .inspector(inspector)
}

impl LauncherPage for SysInfoModule {
    fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
        // Copy IP is the network's own action; the other metrics have none.
        let mut network = ActionPanel::new();
        if let Some(ip) = &self.data.network.ip {
            network = network.action(Action::copy(ip.clone()).title("Copy IP"));
        }
        let row = |m: Metric| {
            let actions = if m.id == "network" {
                network.clone()
            } else {
                ActionPanel::new()
            };
            item(actions, m)
        };
        let (metrics, disks) = metrics(&self.data, &self.history);
        List::new()
            .placeholder("Filter metrics…")
            .unit("metric")
            .section(Section::new("Metrics").items(metrics.into_iter().map(row)))
            .section(Section::new("Disks").items(disks.into_iter().map(row)))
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

    #[test]
    fn the_network_graph_adds_both_directions_of_the_last_minute() {
        let samples: Vec<_> = (0..21)
            .map(|download| SysInfoSample {
                download,
                upload: 100,
                ..Default::default()
            })
            .collect();
        let (metrics, _) = metrics(&SysInfoData::default(), &samples);
        let network = metrics.iter().find(|m| m.id == "network").unwrap();
        let expected: Vec<f32> = (109..=120).map(|sum| sum as f32).collect();
        assert_eq!(network.history, expected);
    }
}
