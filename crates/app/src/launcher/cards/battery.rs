use gpui::{AnyElement, App, Context, prelude::*};
use services::{BatteryLevel, BluetoothData, UPowerData};
use ui::IconName;
use ui::patterns::cards::{self, CardButton, CardFace, Charge};

use super::{Card, CardDescriptor};
use crate::state::{AppState, Watched};
use crate::status::{self, identity};

/// The most devices that the card has room for.
const DEVICES: usize = 2;

pub struct BatteryCard {
    upower: Watched<UPowerData>,
    bluetooth: Watched<BluetoothData>,
}

impl Card for BatteryCard {
    const DESCRIPTOR: CardDescriptor = CardDescriptor {
        id: "battery",
        name: "Battery",
        icon: IconName::BatteryFull,
        description: "The charge, the time left, and the charge of 2 Bluetooth devices",
    };

    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            upower: Watched::new(cx, AppState::upower, |this| &mut this.upower),
            bluetooth: Watched::new(cx, AppState::bluetooth, |this| &mut this.bluetooth),
        }
    }

    fn draw(&self, face: CardFace, _: Vec<CardButton>, _: &App) -> AnyElement {
        look(face, &self.upower, &self.bluetooth).into_any_element()
    }
}

fn look(face: CardFace, upower: &UPowerData, bluetooth: &BluetoothData) -> cards::BatteryCard {
    let devices = bluetooth.connected_devices().filter_map(|device| {
        let percent = device.battery?;
        let level = status::battery(BatteryLevel::from_percent(percent));
        Some((identity::device_icon(device), Charge { percent, level }))
    });
    // The compact card has no room for the charge limit.
    let detail = match face.compact {
        true => status::battery_state(upower),
        false => status::battery_text(upower),
    };
    cards::BatteryCard {
        face,
        charge: upower.battery.as_ref().map(|battery| Charge {
            percent: battery.percentage,
            level: status::battery(battery.level()),
        }),
        detail: detail.unwrap_or_default().into(),
        devices: devices.take(DEVICES).collect(),
    }
}

#[cfg(test)]
mod tests {
    use services::{BatteryData, BluetoothDevice, ChargeLimit};
    use ui::Level;

    use super::*;

    #[test]
    fn two_connected_devices_with_a_charge_show_with_or_without_a_battery() {
        let device = |(ix, &(icon, battery, connected)): (usize, &(&str, _, _))| BluetoothDevice {
            name: String::new(),
            battery,
            path: format!("/org/bluez/hci0/dev_{ix}").try_into().unwrap(),
            connected,
            paired: true,
            icon: Some(icon.into()),
        };
        let devices = [
            ("audio-headset", None, true),
            ("input-keyboard", Some(90), false),
            ("audio-headset", Some(64), true),
            ("input-mouse", Some(18), true),
            ("input-keyboard", Some(50), true),
        ];
        let bluetooth = BluetoothData {
            devices: devices.iter().enumerate().map(device).collect(),
            ..Default::default()
        };
        let charge = |percent, level| Charge { percent, level };
        let expected = [
            (IconName::Headphones, charge(64, Level::Neutral)),
            (IconName::Mouse, charge(18, Level::Warning)),
        ];

        let none = look(CardFace::default(), &UPowerData::default(), &bluetooth);
        assert_eq!((none.charge, &*none.detail), (None, ""));
        assert_eq!(none.devices, expected);

        let upower = UPowerData {
            battery: Some(BatteryData {
                percentage: 9,
                ..Default::default()
            }),
            ..Default::default()
        };
        let low = look(CardFace::default(), &upower, &bluetooth);
        assert_eq!(low.charge, Some(charge(9, Level::Warning)));
        assert_eq!(&*low.detail, "On battery");
        assert_eq!(low.devices, expected);
    }

    #[test]
    fn the_compact_card_leaves_out_the_charge_limit() {
        let upower = UPowerData {
            battery: Some(BatteryData::default()),
            charge_limit: Some(ChargeLimit {
                enabled: true,
                end_threshold: Some(80),
            }),
            ..Default::default()
        };
        let detail = |compact| look(CardFace { compact }, &upower, &Default::default()).detail;
        assert_eq!(&*detail(false), "On battery · limit 80%");
        assert_eq!(&*detail(true), "On battery");
    }
}
