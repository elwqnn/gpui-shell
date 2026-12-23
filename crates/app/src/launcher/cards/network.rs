use gpui::{AnyElement, App, Context, prelude::*};
use services::{NetworkData, SysInfoData, SysInfoSample};
use ui::IconName;
use ui::patterns::cards::{self, CardButton, CardFace, Rates};

use super::{Card, CardDescriptor};
use crate::state::{AppState, Watched, watch};
use crate::status::connection;

pub struct NetworkCard {
    network: Watched<NetworkData>,
    sysinfo: Watched<SysInfoData>,
    history: Vec<SysInfoSample>,
}

impl Card for NetworkCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "network",
        name: "Network",
        icon: IconName::GlyphRings,
        description: "The name of the link, and its download and upload rates",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        let sysinfo = AppState::sysinfo(cx).clone();
        watch(cx, sysinfo.history_signal(), |this, history, cx| {
            this.history = history;
            cx.notify();
        });
        Self {
            network: Watched::new(cx, AppState::network, |this| &mut this.network),
            sysinfo: Watched::new(cx, AppState::sysinfo, |this| &mut this.sysinfo),
            history: sysinfo.history(),
        }
    }

    fn draw(&self, face: CardFace, _: Vec<CardButton>, _: &App) -> AnyElement {
        let now = &self.sysinfo.network;
        let sample = |sample: &SysInfoSample| Rates {
            down: sample.download,
            up: sample.upload,
        };
        let card = cards::NetworkCard {
            face,
            link: connection::link(&self.network),
            now: Rates {
                down: now.download_speed,
                up: now.upload_speed,
            },
            samples: self.history.iter().map(sample).collect(),
        };
        card.into_any_element()
    }
}
