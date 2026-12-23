//! What the shell can do to the system, reachable by its name.

use gpui::{App, AppContext, Context};
use services::{
    AudioCommand, AudioData, BluetoothCommand, BluetoothData, BluetoothState, ManagedService,
    NetworkCommand, NetworkData, NotificationCommand, NotificationData, ServiceMode,
    SessionCommand, SessionData, SessionSwitch,
};
use strum::IntoEnumIterator;
use ui::IconName;
use ui::patterns::control_center::PowerAction;

use crate::config::ActiveConfig;
use crate::control_center::{PowerActionsConfig, power_command, run_power_command};
use crate::ipc::Toggle;
use crate::launcher::action::{Action, Outcome};
use crate::launcher::after_close;
use crate::launcher::content::{Content, Item, List, Meta, Section};
use crate::launcher::matcher::USED_BONUS;
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page, Search};
use crate::state::{AppState, Watched};
use crate::status::connection::{Bluetooth, Wifi};
use crate::status::{Status, icons, session_switch};

impl Module for CommandsModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "commands",
        name: "Commands",
        icon: IconName::GlyphSquircle,
        description: "Switch the system controls and the session",
        prefix: ";cmd",
        aliases: &[],
        fallback: false,
        search: Some(Search {
            position: 0,
            rows: 5,
        }),
        build: |_, cx| Page::new(cx.new(CommandsModule::new)),
        preview: None,
        keys: |c| c.commands.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.commands, |c| &mut c.commands),
    };
}

pub struct CommandsModule {
    network: Watched<NetworkData>,
    bluetooth: Watched<BluetoothData>,
    audio: Watched<AudioData>,
    notifications: Watched<NotificationData>,
    session: Watched<SessionData>,
}

impl CommandsModule {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            network: Watched::new(cx, AppState::network, |this| &mut this.network),
            bluetooth: Watched::new(cx, AppState::bluetooth, |this| &mut this.bluetooth),
            audio: Watched::new(cx, AppState::audio, |this| &mut this.audio),
            notifications: Watched::new(cx, AppState::notification, |this| &mut this.notifications),
            session: Watched::new(cx, AppState::session, |this| &mut this.session),
        }
    }

    fn section(&self, cx: &App) -> Section {
        let runs = |service: &dyn ManagedService| service.mode() != ServiceMode::Off;
        let network = runs(AppState::network(cx)).then(|| wifi(&self.network));
        let adapter = self.bluetooth.state != BluetoothState::Unavailable;
        let bluetooth =
            (adapter && runs(AppState::bluetooth(cx))).then(|| bluetooth(&self.bluetooth));
        let audio = runs(AppState::audio(cx)).then(|| mute(&self.audio));
        let session = runs(AppState::session(cx)).then(|| {
            [
                night_light(&self.session.night_light),
                keep_awake(&self.session.keep_awake),
            ]
        });
        let notifications = runs(AppState::notification(cx))
            .then(|| [dnd(&self.notifications), notification_center()]);
        Section::new("Commands")
            .items(network)
            .items(bluetooth)
            .items(audio)
            .items(session.into_iter().flatten())
            .items(notifications.into_iter().flatten())
            .items([control_center()])
            .items(power(&cx.config().control_center.power_actions))
    }
}

/// A command typed by its name wins over a used app that matches as well.
fn item(id: &'static str, title: &'static str, icon: IconName) -> Item {
    Item::new(id, title).icon(icon).bonus(USED_BONUS + 1)
}

fn switch(on: bool) -> &'static str {
    if on { "Turn Off" } else { "Turn On" }
}

fn on_off(on: bool) -> Meta {
    Meta::text(if on { "On" } else { "Off" })
}

fn wifi(network: &NetworkData) -> Item {
    let (status, on) = (Wifi::new(network), network.wifi_enabled);
    item("wifi", "WiFi", status.icon())
        .keywords("wi-fi wireless network")
        .meta(status.meta())
        .action(Action::new(switch(on), move |_, cx| {
            AppState::network(cx).dispatch(NetworkCommand::SetWifiEnabled(!on));
            Outcome::Stay
        }))
}

fn bluetooth(bluetooth: &BluetoothData) -> Item {
    let status = Bluetooth::new(bluetooth);
    let on = bluetooth.state == BluetoothState::Active;
    item("bluetooth", "Bluetooth", status.icon())
        .meta(status.meta())
        .action(Action::new(switch(on), move |_, cx| {
            AppState::bluetooth(cx).dispatch(BluetoothCommand::SetPowered(!on));
            Outcome::Stay
        }))
}

fn mute(audio: &AudioData) -> Item {
    let muted = audio.sink_muted;
    let icon = icons::volume_icon(audio.sink_volume.round(), muted);
    let verb = if muted { "Unmute" } else { "Mute" };
    item("mute", "Mute", icon)
        .keywords("sound volume audio")
        .meta(on_off(muted))
        .action(Action::new(verb, |_, cx| {
            AppState::audio(cx).dispatch(AudioCommand::ToggleSinkMute);
            Outcome::Stay
        }))
}

fn night_light(state: &SessionSwitch) -> Item {
    let on = state.on;
    item("night-light", "Night Light", IconName::SunDim)
        .keywords("blue light filter warm screen")
        .meta(Meta::text(session_switch(state)))
        .action(Action::new(switch(on), move |_, cx| {
            let kelvin = cx.config().control_center.night_light_temperature;
            let wanted = (!on).then_some(kelvin);
            AppState::session(cx).dispatch(SessionCommand::SetNightLight(wanted));
            Outcome::Stay
        }))
}

fn keep_awake(state: &SessionSwitch) -> Item {
    let on = state.on;
    item("keep-awake", "Keep Awake", IconName::Eye)
        .keywords("caffeine idle inhibitor")
        .meta(Meta::text(session_switch(state)))
        .action(Action::new(switch(on), move |_, cx| {
            AppState::session(cx).dispatch(SessionCommand::SetKeepAwake(!on));
            Outcome::Stay
        }))
}

fn dnd(notifications: &NotificationData) -> Item {
    let on = notifications.dnd;
    item("dnd", "Do Not Disturb", IconName::BellOff)
        .meta(on_off(on))
        .action(Action::new(switch(on), move |_, cx| {
            AppState::notification(cx).dispatch(NotificationCommand::SetDnd(!on));
            Outcome::Stay
        }))
}

fn control_center() -> Item {
    item("control-center", "Control Center", IconName::Settings).action(open(Toggle::ControlCenter))
}

fn notification_center() -> Item {
    item("notification-center", "Notification Center", IconName::Bell)
        .action(open(Toggle::NotificationCenter))
}

fn open(panel: Toggle) -> Action {
    Action::new("Open", move |_, cx| {
        after_close(cx, move |cx| panel.run(cx));
        Outcome::Close
    })
    .icon(IconName::ArrowRight)
}

/// One row for each action of the Power card that has a command.
fn power(commands: &PowerActionsConfig) -> impl Iterator<Item = Item> {
    PowerAction::iter().filter_map(|power| {
        let command = power_command(commands, power).trim().to_string();
        if command.is_empty() {
            return None;
        }
        let (id, icon, label) = power.row();
        let mut action = Action::new(label, move |_, _| {
            run_power_command(&command);
            Outcome::Close
        })
        .icon(icon);
        if power.confirms() {
            action = action.confirm();
        }
        let keywords = match power {
            PowerAction::Lock => "screen",
            PowerAction::Sleep => "suspend",
            PowerAction::LogOut => "logout sign out",
            PowerAction::Reboot => "restart",
            PowerAction::PowerOff => "shutdown shut down",
        };
        Some(item(id, label, icon).keywords(keywords).action(action))
    })
}

impl LauncherPage for CommandsModule {
    fn search(&mut self, _query: &str, cx: &mut Context<Self>) -> Option<Section> {
        Some(self.section(cx))
    }

    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        List::new()
            .placeholder("Run a command…")
            .unit("command")
            .section(self.section(cx))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, VisualTestContext};

    use super::*;
    use crate::config::{Config, ConfigSignals};
    use crate::launcher::matcher::Ranker;
    use crate::launcher::tests::{add_module, open};

    #[test]
    fn a_command_wins_over_a_used_app_by_its_name() {
        let commands = [
            wifi(&NetworkData::default()),
            bluetooth(&BluetoothData::default()),
            mute(&AudioData::default()),
            night_light(&SessionSwitch::default()),
            keep_awake(&SessionSwitch::default()),
            dnd(&NotificationData::default()),
            notification_center(),
            control_center(),
        ];
        let session = PowerActionsConfig::default();
        let commands = commands.into_iter().chain(power(&session));
        let app = |title: &'static str| Item::new(title, title).bonus(USED_BONUS);
        let apps = [
            app("Bluetooth Manager").keywords("bluetooth"),
            app("Clocks").keywords("wi-fi lock shutdown"),
            app("Blockbench"),
            app("Wireshark").subtitle("Network analyzer for wi-fi"),
            app("Shutter"),
        ];
        let sections = [
            Section::new("Applications").items(apps),
            Section::new("Commands").items(commands),
        ];
        let mut ranker = Ranker::default();
        for (query, found) in [
            ("wifi", "WiFi"),
            ("wi-fi", "WiFi"),
            ("bluetooth", "Bluetooth"),
            ("lock", "Lock"),
            ("shutdown", "Power off"),
            ("restart", "Reboot"),
            ("mute", "Mute"),
            ("dnd", "Do Not Disturb"),
            ("night", "Night Light"),
            ("awake", "Keep Awake"),
        ] {
            let ranked = ranker.rank_sections(query, &sections, true, true);
            let (section, rows) = &ranked[0];
            let first = &sections[*section].items[rows[0].index];
            assert_eq!(first.title, found, "{query}");
        }
    }

    #[test]
    fn a_session_switch_shows_its_state_and_the_next_action() {
        let row = |on, error: Option<&str>| {
            let state = SessionSwitch {
                on,
                error: error.map(Into::into),
            };
            [night_light(&state), keep_awake(&state)].map(|item| {
                let verb = item.actions.get(0).unwrap().title.to_string();
                (item.meta.text.unwrap().to_string(), verb)
            })
        };
        let rows = |state: &str, verb: &str| [(); 2].map(|_| (state.to_string(), verb.to_string()));
        assert_eq!(row(true, None), rows("On", "Turn Off"));
        assert_eq!(row(false, None), rows("Off", "Turn On"));
        assert_eq!(
            row(false, Some("Needs hyprsunset")),
            rows("Needs hyprsunset", "Turn On")
        );
    }

    struct Session;

    impl LauncherPage for Session {
        fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
            List::new()
        }

        fn search(&mut self, _query: &str, cx: &mut Context<Self>) -> Option<Section> {
            let commands = &cx.config().control_center.power_actions;
            Some(Section::new("Commands").items(power(commands)))
        }
    }

    #[gpui::test]
    fn a_changed_power_command_reaches_the_search(cx: &mut TestAppContext) {
        let (launcher, _, cx) = open(cx);
        launcher.update(cx, |this, _| {
            add_module(this, "Session", |_, cx| Page::new(cx.new(|_| Session)));
        });
        let rows = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            launcher.update(cx, |this, cx| {
                this.group("session", "", cx).unwrap().items.len()
            })
        };
        assert_eq!(rows(cx), 5);
        cx.update(|_, cx| {
            let config = cx.global_mut::<Config>();
            config.control_center.power_actions.reboot = String::new();
        });
        assert_eq!(rows(cx), 5);
        cx.update(|_, cx| ConfigSignals::publish(cx));
        assert_eq!(rows(cx), 4);
    }

    #[test]
    fn each_power_action_with_a_command_has_a_row() {
        let mut commands = PowerActionsConfig::default();
        let confirms = |commands: &PowerActionsConfig| -> Vec<(String, bool)> {
            power(commands)
                .map(|item| (item.title.to_string(), item.actions.get(0).unwrap().confirm))
                .collect()
        };
        let expected: Vec<(String, bool)> = PowerAction::iter()
            .map(|power| (power.row().2.to_string(), power.confirms()))
            .collect();
        assert_eq!(confirms(&commands), expected);

        commands.sleep = "  ".into();
        let mut rows = confirms(&commands).into_iter().map(|(title, _)| title);
        assert!(rows.all(|title| title != "Sleep"));
        assert_eq!(power(&commands).count(), expected.len() - 1);
    }
}
