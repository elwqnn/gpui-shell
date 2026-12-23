use gpui::{AnyElement, App, Context, prelude::*};
use services::SysInfoData;
use ui::patterns::cards::{self, CardButton, CardFace, Gauge};
use ui::{IconName, format};

use super::{Card, CardDescriptor};
use crate::state::{AppState, Watched};

pub struct SystemCard(Watched<SysInfoData>);

impl Card for SystemCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "system",
        name: "System",
        icon: IconName::GlyphPie,
        description: "The load of the CPU, the memory and the disk, and the temperature",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        Self(Watched::new(cx, AppState::sysinfo, |this| &mut this.0))
    }

    fn draw(&self, face: CardFace, _: Vec<CardButton>, _: &App) -> AnyElement {
        look(face, &self.0).into_any_element()
    }
}

fn look(face: CardFace, data: &SysInfoData) -> cards::SystemCard {
    let root = data.disks.iter().find(|disk| disk.mount_point == "/");
    let disk = root.or(data.disks.first()).map(|disk| disk.usage_percent);
    let temperature = data.temperature.map(|t| t.max(0) as u32);
    // Zero until the service has read the system, or when it is off.
    let read = |value| (data.memory_total > 0).then_some(value);
    let gauge = |name: &'static str, value: Option<u32>, reading: fn(u32) -> String| Gauge {
        name: name.into(),
        value,
        reading: value.map_or("--".into(), reading).into(),
    };
    cards::SystemCard {
        face,
        gauges: vec![
            gauge("CPU", read(data.cpu_usage), format::percent),
            gauge("MEM", read(data.memory_usage), format::percent),
            gauge("TEMP", temperature, |t| format!("{t}°")),
            gauge("DISK", disk, format::percent),
        ],
    }
}

#[cfg(test)]
mod tests {
    use services::DiskInfo;

    use super::*;

    #[test]
    fn the_disk_is_the_root_or_else_the_first() {
        let readings = |temperature, mounts: &[(&str, u32)]| {
            let disk = |&(mount, usage_percent): &(&str, u32)| DiskInfo {
                mount_point: mount.into(),
                usage_percent,
                total: 0,
                used: 0,
            };
            let data = SysInfoData {
                cpu_usage: 12,
                memory_usage: 48,
                memory_total: 1,
                temperature,
                disks: mounts.iter().map(disk).collect(),
                ..Default::default()
            };
            let gauges = look(CardFace::default(), &data).gauges;
            gauges.into_iter().map(|g| g.reading).collect::<Vec<_>>()
        };
        assert_eq!(
            readings(Some(61), &[("/boot", 9), ("/", 88)]),
            ["12%", "48%", "61°", "88%"]
        );
        assert_eq!(
            readings(None, &[("/home", 30), ("/srv", 40)]),
            ["12%", "48%", "--", "30%"]
        );
        assert_eq!(readings(Some(-4), &[]), ["12%", "48%", "0°", "--"]);
    }

    #[test]
    fn a_service_that_is_off_gives_no_reading() {
        let gauges = look(CardFace::default(), &SysInfoData::default()).gauges;
        assert!(
            gauges
                .iter()
                .all(|g| g.value.is_none() && g.reading == "--")
        );
    }
}
