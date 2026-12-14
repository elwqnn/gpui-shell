//! Services module - inspect and control the shell's background services.

use std::time::{Duration, Instant};

use gpui::{App, AppContext, Context};
use services::{ServiceMode, ServiceStatus};
use ui::{Color, IconName, format};

use crate::config::State;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Fact, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, ModuleMeta, Page};
use crate::state::{SERVICES, watch};
use crate::status::{self, Status};

const GLYPH: IconName = IconName::GlyphDots;

const RSS_INTERVAL: Duration = Duration::from_secs(1);

impl Module for ServicesModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "services",
        name: "Services",
        icon: GLYPH,
        description: "Inspect, restart and configure services",
        prefix: ";svc",
        aliases: &[";s"],
        fallback: false,
        search: None,
        build: |_, cx| Page::new(cx.new(ServicesModule::new)),
        preview: Some(preview),
        keys: |c| c.services.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.services, |c| &mut c.services),
    };
}

fn preview(meta: &ModuleMeta, cx: &App) -> Inspector {
    let services = snapshot(cx);
    let running = services
        .iter()
        .filter(|service| service.status.is_operational())
        .count();
    let off = services
        .iter()
        .filter(|service| service.mode == ServiceMode::Off)
        .count();
    meta.inspector()
        .fact("Running", format!("{running}/{}", services.len()))
        .fact("Off", off.to_string())
}

/// Snapshot of one service.
#[derive(Clone)]
struct ServiceInfo {
    id: &'static str,
    name: &'static str,
    status: ServiceStatus,
    mode: ServiceMode,
    memory: u64,
    controllable: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ServiceAction {
    Start,
    Stop,
    Restart,
    SetMode(ServiceMode),
}

impl ServiceAction {
    fn label(&self) -> &'static str {
        match self {
            ServiceAction::Start => "Start service",
            ServiceAction::Stop => "Stop service",
            ServiceAction::Restart => "Restart service",
            ServiceAction::SetMode(mode) => mode.label(),
        }
    }

    fn description(&self, name: &str) -> String {
        match self {
            ServiceAction::Start => format!("Bring {name} up now"),
            ServiceAction::Stop => format!("Tear down the background work of {name}"),
            ServiceAction::Restart => {
                format!("Stop the current run of {name} and start a fresh one")
            }
            ServiceAction::SetMode(ServiceMode::Eager) => "Start with the shell".into(),
            ServiceAction::SetMode(ServiceMode::Lazy) => "Start on first use".into(),
            ServiceAction::SetMode(ServiceMode::Off) => "Never start".into(),
        }
    }

    fn icon(&self) -> IconName {
        match self {
            ServiceAction::Start => IconName::Play,
            ServiceAction::Stop => IconName::Square,
            ServiceAction::Restart => IconName::Refresh,
            ServiceAction::SetMode(_) => IconName::Settings,
        }
    }

    fn for_service(service: &ServiceInfo) -> Vec<ServiceAction> {
        if !service.controllable {
            return Vec::new();
        }
        if service.status.is_operational() {
            vec![ServiceAction::Restart, ServiceAction::Stop]
        } else {
            vec![ServiceAction::Start]
        }
    }

    fn run(self, id: &str, cx: &mut App) {
        let Some(service) = SERVICES.iter().find(|d| d.id == id).map(|d| d.get(cx)) else {
            return;
        };
        match self {
            ServiceAction::Start => service.start(),
            ServiceAction::Stop => service.stop(),
            ServiceAction::Restart => service.restart(),
            ServiceAction::SetMode(mode) => {
                service.lifecycle().set_mode(mode);
                // Turning a running service off stops it now; the other modes
                // only decide what happens at the next startup.
                if mode == ServiceMode::Off {
                    service.stop();
                }
                State::set_service_mode(id, mode, cx);
            }
        }
    }
}

fn snapshot(cx: &App) -> Vec<ServiceInfo> {
    SERVICES
        .iter()
        .map(|d| {
            let service = d.get(cx);
            ServiceInfo {
                id: d.id,
                name: service.name(),
                status: service.status(),
                mode: service.mode(),
                memory: service.memory_bytes() as u64,
                controllable: service.controllable(),
            }
        })
        .collect()
}

/// Redraw the page whenever any service changes status.
fn watch_statuses<V: 'static>(cx: &mut Context<V>) {
    let signals: Vec<_> = SERVICES.iter().map(|d| d.get(cx).status_signal()).collect();
    for signal in signals {
        watch(cx, signal, |_, _, cx| cx.notify());
    }
}

/// A service action that runs on page `V` and redraws it, since a mode
/// change fires no status signal.
fn service_action<V: 'static>(
    action: ServiceAction,
    id: &'static str,
    title: &str,
    cx: &Context<V>,
) -> Action {
    Action::listener(title.to_string(), cx, move |_, _, cx| {
        action.run(id, cx);
        cx.notify();
        Outcome::Stay
    })
    .icon(action.icon())
}

fn status_hero(service: &ServiceInfo) -> Hero {
    Hero::Status {
        glyph: GLYPH,
        color: status::dot(service.status.level()),
        label: service.status.label(),
        lines: vec![
            format!("{} retained", format::bytes(service.memory)).into(),
            format!("start mode {}", service.mode.label()).into(),
        ],
    }
}

pub struct ServicesModule {
    rss: Option<u64>,
    rss_at: Option<Instant>,
    /// Set while a read is scheduled, so a rebuild does not start another.
    rss_pending: bool,
}

impl ServicesModule {
    fn new(cx: &mut Context<Self>) -> Self {
        watch_statuses(cx);
        Self {
            rss: None,
            rss_at: None,
            rss_pending: false,
        }
    }

    /// Reads RSS one interval after the last read. Called from `content`, so
    /// the refresh runs only while this page is shown: each read notifies,
    /// which rebuilds the page, which schedules the next.
    fn read_rss(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.rss_pending, true) {
            return;
        }
        let delay = self.rss_at.map_or(Duration::ZERO, |at| {
            RSS_INTERVAL.saturating_sub(at.elapsed())
        });
        let timer = cx.background_executor().timer(delay);
        Content::load_once(
            cx,
            async move {
                timer.await;
                process_rss_bytes()
            },
            |this, rss, cx| {
                this.rss = rss;
                this.rss_at = Some(Instant::now());
                this.rss_pending = false;
                cx.notify();
            },
        );
    }

    fn item(&self, service: &ServiceInfo, retained: u64, cx: &Context<Self>) -> Item {
        let (id, name) = (service.id, service.name);
        let mut actions = ActionPanel::new().action(
            Action::push("Manage", move |cx| ServicePage::new(id, name, cx))
                .icon(IconName::Settings)
                .shortcut("ctrl-o"),
        );
        for action in ServiceAction::for_service(service) {
            let shortcut = match action {
                ServiceAction::Restart => "ctrl-r",
                _ => "ctrl-s",
            };
            actions =
                actions.action(service_action(action, id, action.label(), cx).shortcut(shortcut));
        }
        if let Some(error) = service.status.error_message() {
            actions = actions.action(Action::copy(error.to_string()).title("Copy Error"));
        }

        let mut inspector = Inspector::new(name)
            .hero(status_hero(service))
            .tag(service.status.label(), service.status.level())
            .facts([
                Fact::new("Status", service.status.label())
                    .dot(status::dot(service.status.level())),
                Fact::new("Start mode", service.mode.label()),
                Fact::new("Retained", format::bytes(service.memory)),
                Fact::new("Controllable", format::yes_no(service.controllable)),
                Fact::new("All retained", format::bytes(retained)),
                Fact::new(
                    "Resident",
                    self.rss.map_or("unknown".to_string(), format::bytes),
                ),
            ])
            .related(action_rows(&actions));
        if let Some(error) = service.status.error_message() {
            inspector = inspector.subtitle(error.to_string());
        }

        Item::new(name, name)
            .icon(Lead::glyph(GLYPH))
            .keywords(format!(
                "{} {}",
                service.status.label(),
                service.mode.label()
            ))
            .meta(Meta::text(service.mode.label()).dot(status::dot(service.status.level())))
            .inspector(inspector)
            .actions(actions)
    }
}

impl LauncherPage for ServicesModule {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        self.read_rss(cx);
        let services = snapshot(cx);
        let running = services
            .iter()
            .filter(|service| service.status.is_operational())
            .count();
        let retained: u64 = services.iter().map(|service| service.memory).sum();
        List::new()
            .placeholder("Filter services…")
            .unit("service")
            .section(
                Section::new("Services")
                    .count(format!("{running}/{} running", services.len()))
                    .items(
                        services
                            .iter()
                            .map(|service| self.item(service, retained, cx)),
                    ),
            )
    }
}

pub struct ServicePage {
    id: &'static str,
    name: &'static str,
}

impl ServicePage {
    fn new(id: &'static str, name: &'static str, cx: &mut Context<Self>) -> Self {
        watch_statuses(cx);
        Self { id, name }
    }

    fn info(&self, cx: &App) -> Option<ServiceInfo> {
        snapshot(cx)
            .into_iter()
            .find(|service| service.id == self.id)
    }

    fn row(&self, service: &ServiceInfo, action: ServiceAction, cx: &Context<Self>) -> Item {
        let current = action == ServiceAction::SetMode(service.mode);
        let lead = match action {
            ServiceAction::SetMode(_) if current => {
                Lead::Glyph(IconName::GlyphCircle, Some(Color::Accent))
            }
            ServiceAction::SetMode(_) => Lead::glyph(IconName::GlyphRing),
            _ => Lead::from(action.icon()),
        };
        let mut item = Item::new(action.label(), action.label())
            .icon(lead)
            .action(service_action(action, self.id, "Run", cx))
            .inspector(
                Inspector::new(match action {
                    ServiceAction::SetMode(mode) => format!("Start mode {}", mode.label()),
                    _ => action.label().to_string(),
                })
                .hero(status_hero(service))
                .subtitle(action.description(self.name))
                .facts([
                    Fact::new("Service", self.name),
                    Fact::new("Status", service.status.label())
                        .dot(status::dot(service.status.level())),
                    Fact::new("Start mode", service.mode.label()),
                    Fact::new("Retained", format::bytes(service.memory)),
                ]),
            );
        if let ServiceAction::SetMode(_) = action {
            item = item.subtitle(action.description(self.name));
        }
        if current {
            item = item.meta(Meta::text("current").accent());
        }
        item
    }
}

impl LauncherPage for ServicePage {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let list = List::new()
            .placeholder("Search actions…")
            .unit("action")
            .empty(
                EmptyView::new("Nothing to control")
                    .description("This service runs with the shell and can't be stopped"),
            );
        let Some(service) = self.info(cx) else {
            return list;
        };
        if !service.controllable {
            return list;
        }
        let actions = ServiceAction::for_service(&service)
            .into_iter()
            .map(|action| self.row(&service, action, cx));
        let modes = ServiceMode::ALL
            .into_iter()
            .map(|mode| self.row(&service, ServiceAction::SetMode(mode), cx));
        list.section(Section::new("Actions").items(actions))
            .section(Section::new("Start mode").items(modes))
    }
}

/// Resident set size of the whole shell process.
///
/// Services share one heap, so this is the only true memory figure available;
/// per-service numbers are the state each one retains.
fn process_rss_bytes() -> Option<u64> {
    // ponytail: 4 KiB pages, true for every Linux target this shell runs on.
    // Read `sysconf(_SC_PAGESIZE)` if that ever stops holding.
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let resident: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(resident * 4096)
}
