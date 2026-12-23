//! Capture a screen region: save it as a picture, or read its QR codes, its
//! text or a colour. The launcher closes first, and opens again on this module
//! to show what was read or an error.

mod qr;

use std::time::Duration;

use anyhow::{Context as _, ensure};
use gpui::{App, AppContext, Context, Global, Rgba, SharedString};
use services::{LocalSlot, ManagedService, NetworkCommand, NetworkData};
use services::{NotificationSubscriber, ServiceMode, WifiAttemptStatus};
use services::{capture, clipboard};
use tokio::task::AbortHandle;
use tokio::time::{Instant, sleep_until};
use ui::{IconName, format};

use self::qr::{Code, Kind, Wifi};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{Content, Hero, Inspector, Item, Lead, List, Section, action_rows};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphTarget;
/// The compositor fades the closed launcher out, for 800 ms by default on
/// Hyprland; grim must not catch it.
const LAUNCHER_FADE: Duration = Duration::from_secs(1);
const TITLE_CHARS: usize = 120;

impl Module for CaptureModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "capture",
        name: "Capture",
        icon: GLYPH,
        description: "Take a screenshot, scan a QR code, read text or pick a colour",
        prefix: ";cap",
        aliases: &[],
        fallback: false,
        search: None,
        build: |_, cx| Page::new(cx.new(CaptureModule::new)),
        preview: None,
        keys: |c| c.capture.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.capture, |c| &mut c.capture),
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Screenshot,
    ScanQr,
    Text,
    Colour,
}

impl Job {
    const ALL: [Self; 4] = [Self::Screenshot, Self::ScanQr, Self::Text, Self::Colour];

    fn title(self) -> &'static str {
        match self {
            Self::Screenshot => "Screenshot Region",
            Self::ScanQr => "Scan QR Code",
            Self::Text => "Text from Screen",
            Self::Colour => "Pick Colour",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Screenshot => IconName::Camera,
            Self::ScanQr => IconName::Maximize,
            Self::Text => IconName::FileText,
            Self::Colour => IconName::Palette,
        }
    }

    /// Closes the launcher, then runs.
    fn action(self) -> Action {
        Action::new(self.title(), move |_, cx| {
            start(self, LAUNCHER_FADE, cx);
            Outcome::Close
        })
        .icon(self.icon())
    }

    fn item(self) -> Item {
        let (about, toggle) = match self {
            Self::Screenshot => (
                "Save a region in the picture folder and copy it",
                "--toggle screenshot",
            ),
            Self::ScanQr => ("Read the QR codes in a region", "--toggle scan-qr"),
            Self::Text => (
                "Read the text in a region and copy it",
                "--toggle read-text",
            ),
            Self::Colour => ("Copy the colour of a pixel", "--toggle pick-color"),
        };
        let actions = ActionPanel::new().action(self.action());
        Item::new(self.title(), self.title())
            .icon(self.icon())
            .inspector(
                Inspector::new(self.title())
                    .hero(Hero::App(Lead::Icon(self.icon().into())))
                    .subtitle(about)
                    .fact("Key bind", toggle)
                    .related(action_rows(&actions)),
            )
            .actions(actions)
    }
}

/// What the last capture has to say, until the launcher shows it.
enum Report {
    Codes(Vec<Code>),
    Text(Code),
    /// As `#RRGGBB`.
    Colour(String),
    Failed(SharedString),
}

#[derive(Default)]
struct Captures {
    running: Option<(Job, AbortHandle)>,
    report: Option<Report>,
}

impl Global for Captures {}

impl Captures {
    /// End `job`. False when it does not run.
    fn cancel(&mut self, job: Job) -> bool {
        let running = &mut self.running;
        let same = running.take_if(|(running, work)| *running == job && !work.is_finished());
        same.map(|(_, work)| work.abort()).is_some()
    }

    /// `work` takes the place of the capture that runs.
    fn replace(&mut self, job: Job, work: AbortHandle) {
        if let Some((_, previous)) = self.running.replace((job, work)) {
            previous.abort();
        }
    }
}

/// Run `job` from a key bind, or end it when it runs.
pub fn toggle(job: Job, cx: &mut App) {
    if !cx.default_global::<Captures>().cancel(job) {
        start(job, Duration::ZERO, cx);
    }
}

fn start(job: Job, wait: Duration, cx: &mut App) {
    let ready = Instant::now() + wait;
    let notifications = AppState::notification(cx).clone();
    let work = tokio::spawn(run(job, ready, notifications));
    let captures = cx.default_global::<Captures>();
    captures.replace(job, work.abort_handle());
    cx.spawn(async move |cx| {
        // An error here is an abort.
        let Ok(done) = work.await else { return };
        let report = match done {
            Ok(None) => return,
            Ok(Some(report)) => report,
            Err(err) => Report::Failed(format!("{err:#}").into()),
        };
        cx.update(|cx| show(report, cx));
    })
    .detach();
}

/// What the launcher shows. `None` after a screenshot, or when the user
/// cancels. What can be missing is asked for before the user drags.
async fn run(
    job: Job,
    ready: Instant,
    notifications: NotificationSubscriber,
) -> anyhow::Result<Option<Report>> {
    let grab = async |region: Option<String>| {
        let Some(region) = region else {
            return Ok(None);
        };
        sleep_until(ready).await;
        capture::grab(&region).await.map(Some)
    };
    match job {
        Job::Screenshot => {
            let dir = capture::picture_dir()?;
            if let Some(png) = grab(capture::choose_region().await?).await? {
                let path = capture::save_screenshot(png, dir).await?;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let summary = "Screenshot saved".into();
                notifications.post_local(LocalSlot::Screenshot, summary, name.into());
            }
            Ok(None)
        }
        Job::ScanQr => {
            let Some(png) = grab(capture::choose_region().await?).await? else {
                return Ok(None);
            };
            let codes = capture::read_qr(&png).await?;
            ensure!(!codes.is_empty(), "No QR code found");
            let codes = codes.into_iter().map(Code::new).collect();
            Ok(Some(Report::Codes(codes)))
        }
        Job::Text => {
            let languages = capture::text_languages().await?;
            let Some(png) = grab(capture::choose_region().await?).await? else {
                return Ok(None);
            };
            let read = capture::read_text(&png, &languages);
            let text = notifications.while_slow("Reading the text…", read).await?;
            let code = Code::plain(text.context("No text found")?);
            clipboard::copy_text(&code.text).await?;
            Ok(Some(Report::Text(code)))
        }
        Job::Colour => {
            let Some(png) = grab(capture::choose_point().await?).await? else {
                return Ok(None);
            };
            let colour = capture::read_colour(&png)?;
            clipboard::copy_text(&colour).await?;
            Ok(Some(Report::Colour(colour)))
        }
    }
}

fn show(report: Report, cx: &mut App) {
    cx.default_global::<Captures>().report = Some(report);
    crate::launcher::open(CaptureModule::DESCRIPTOR.id, cx);
}

/// `wl-copy --sensitive`, so the clipboard history skips the text.
fn copy_secret(title: &'static str, text: impl Into<SharedString>) -> Action {
    let text = text.into();
    Action::new(title, move |_, cx| {
        let text = text.clone();
        let copy = tokio::spawn(async move { clipboard::copy_sensitive(&text).await });
        cx.spawn(async move |cx| {
            if let Ok(Err(err)) = copy.await {
                let message = format!("Nothing was copied: {err:#}");
                cx.update(|cx| show(Report::Failed(message.into()), cx));
            }
        })
        .detach();
        Outcome::Close
    })
    .icon(IconName::Copy)
}

pub struct CaptureModule {
    report: Option<Report>,
}

impl CaptureModule {
    fn new(cx: &mut Context<Self>) -> Self {
        // The launcher can already be open on this module.
        cx.observe_global::<Captures>(|this, cx| {
            if this.take_report(cx) {
                cx.notify();
            }
        })
        .detach();
        let mut module = Self { report: None };
        module.take_report(cx);
        module
    }

    fn take_report(&mut self, cx: &mut Context<Self>) -> bool {
        // `default_global` would notify this observer again.
        if cx
            .try_global::<Captures>()
            .is_none_or(|captures| captures.report.is_none())
        {
            return false;
        }
        self.report = cx.global_mut::<Captures>().report.take();
        let joins = |code: &Code| matches!(&code.kind, Kind::Wifi(wifi) if wifi.joinable);
        if matches!(&self.report, Some(Report::Codes(codes)) if codes.iter().any(joins)) {
            watch(cx, AppState::network(cx).subscribe(), |_, _, cx| {
                cx.notify()
            });
        }
        true
    }
}

impl LauncherPage for CaptureModule {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let list = List::new().placeholder("Capture the screen…").unit("item");
        let list = match &self.report {
            None => list,
            Some(Report::Failed(message)) => list.item(failed_item(message)),
            Some(Report::Codes(codes)) => {
                let items = codes.iter().enumerate();
                list.section(
                    Section::new("QR codes").items(items.map(|(ix, code)| code_item(ix, code, cx))),
                )
            }
            Some(Report::Text(text)) => {
                list.section(Section::new("Copied text").items([code_item(0, text, cx)]))
            }
            Some(Report::Colour(colour)) => {
                list.section(Section::new("Copied colour").items([colour_item(colour)]))
            }
        };
        list.section(Section::new("Capture").items(Job::ALL.map(Job::item)))
    }
}

fn failed_item(message: &SharedString) -> Item {
    Item::new("failed", message.clone())
        .icon(IconName::CircleAlert)
        .inspector(Inspector::new("Capture").hero(Hero::Text(message.clone())))
}

fn colour_item(colour: &str) -> Item {
    let swatch = Lead::Swatch(Rgba::try_from(colour).unwrap_or_default().into());
    let actions = ActionPanel::new().action(Action::copy(colour.to_string()));
    Item::new("colour", colour.to_string())
        .icon(swatch.clone())
        .inspector(
            Inspector::new(colour.to_string())
                .hero(Hero::App(swatch))
                .related(action_rows(&actions)),
        )
        .actions(actions)
}

fn code_item(ix: usize, code: &Code, cx: &App) -> Item {
    let text = code.text.clone();
    let mut actions = ActionPanel::new();
    let mut inspector = Inspector::new(match &code.kind {
        Kind::Text => "Text",
        Kind::Link(_) => "Link",
        Kind::Wifi(_) => "Wi-Fi network",
        Kind::Otp => "One-time password key",
    })
    .hero(Hero::Text(code.shown.clone()));
    let (title, icon) = match &code.kind {
        Kind::Text => {
            let line = code
                .shown
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty());
            let title = format::truncate(line.unwrap_or_default(), TITLE_CHARS);
            (title.into(), IconName::FileText)
        }
        Kind::Link(host) => {
            inspector = inspector.fact("Host", host.clone());
            actions = actions.action(Action::open(text.clone()).title("Open Link"));
            (SharedString::from(host.clone()), IconName::Link)
        }
        Kind::Wifi(wifi) => {
            inspector = inspector.fact("Network", wifi.shown_name());
            let network = AppState::network(cx);
            if wifi.joinable && network.mode() != ServiceMode::Off {
                if let Some(status) = join_status(&network.get(), &wifi.ssid) {
                    inspector = inspector.fact("Status", status);
                }
                actions = actions.action(join(wifi.clone()));
            }
            if let Some(password) = &wifi.password {
                actions = actions.action(copy_secret("Copy Password", password.clone()));
            }
            (wifi.shown_name().into(), IconName::Wifi)
        }
        Kind::Otp => ("One-time password key".into(), IconName::Lock),
    };
    actions = actions.action(if code.is_secret() {
        copy_secret("Copy Text", text.clone())
    } else {
        Action::copy(text.clone())
    });
    let inspector = inspector
        .fact("Characters", text.chars().count().to_string())
        .related(action_rows(&actions));
    Item::new(format!("code:{ix}"), title)
        .icon(icon)
        .inspector(inspector)
        .actions(actions)
}

fn join(wifi: Wifi) -> Action {
    Action::new("Join Network", move |_, cx| {
        let network = AppState::network(cx);
        if let Some(password) = join_password(&network.get(), &wifi) {
            network.dispatch(NetworkCommand::Connect {
                ssid: wifi.ssid.clone(),
                password,
                hidden: wifi.hidden,
            });
        }
        Outcome::Stay
    })
    .icon(IconName::Wifi)
}

/// The key to join with, `None` when there is nothing to do. A saved network
/// first tries its own key: a wrong QR code must not replace it.
fn join_password(network: &NetworkData, wifi: &Wifi) -> Option<Option<String>> {
    if network.wifi_ssid() == Some(&wifi.ssid) {
        return None;
    }
    let attempt = network.wifi_attempt.as_ref();
    let status = attempt.filter(|a| a.ssid == wifi.ssid).map(|a| &a.status);
    if status == Some(&WifiAttemptStatus::Connecting) {
        return None;
    }
    let known = network
        .wireless_access_points
        .iter()
        .any(|ap| ap.known && ap.ssid == wifi.ssid);
    let rejected = status == Some(&WifiAttemptStatus::NeedsPassword);
    Some(wifi.password.clone().filter(|_| !known || rejected))
}

fn join_status(network: &NetworkData, ssid: &str) -> Option<SharedString> {
    if network.wifi_ssid() == Some(ssid) {
        return Some("Connected".into());
    }
    let attempt = network.wifi_attempt.as_ref().filter(|a| a.ssid == ssid)?;
    Some(match &attempt.status {
        WifiAttemptStatus::Connecting => "Connecting…".into(),
        WifiAttemptStatus::NeedsPassword => "Key not accepted".into(),
        WifiAttemptStatus::Failed(message) => message.clone().into(),
    })
}

#[cfg(test)]
mod tests {
    use services::{AccessPoint, DeviceState, WifiAttempt};

    use super::*;

    #[tokio::test]
    async fn only_the_same_command_ends_a_capture() {
        let mut captures = Captures::default();
        let reading = tokio::spawn(std::future::pending::<()>());
        captures.replace(Job::Text, reading.abort_handle());
        assert!(!captures.cancel(Job::Colour));

        let picking = tokio::spawn(std::future::pending::<()>());
        captures.replace(Job::Colour, picking.abort_handle());
        tokio::task::yield_now().await;
        assert!(reading.is_finished() && !picking.is_finished());
        assert!(!captures.cancel(Job::Text));
        assert!(captures.cancel(Job::Colour));
        tokio::task::yield_now().await;
        assert!(picking.is_finished());
        assert!(!captures.cancel(Job::Colour));
    }

    #[test]
    fn a_saved_key_is_replaced_only_after_it_fails() {
        let wifi = Wifi {
            ssid: "Home".into(),
            password: Some("from the code".into()),
            hidden: false,
            joinable: true,
        };
        let mut network = NetworkData::default();
        let key = Some(wifi.password.clone());
        assert_eq!(join_password(&network, &wifi), key);

        let root = zbus::zvariant::ObjectPath::from_static_str_unchecked("/");
        network.wireless_access_points = vec![AccessPoint {
            ssid: "Home".into(),
            strength: 80,
            state: DeviceState::Disconnected,
            public: false,
            working: false,
            known: true,
            path: root.clone(),
            device_path: root,
        }];
        assert_eq!(join_password(&network, &wifi), Some(None));

        let attempt = |status| {
            Some(WifiAttempt {
                ssid: "Home".into(),
                status,
            })
        };
        network.wifi_attempt = attempt(WifiAttemptStatus::Connecting);
        assert_eq!(join_password(&network, &wifi), None);
        network.wifi_attempt = attempt(WifiAttemptStatus::NeedsPassword);
        assert_eq!(join_password(&network, &wifi), key);
    }
}
