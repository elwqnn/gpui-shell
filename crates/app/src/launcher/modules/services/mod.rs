//! Services module - inspect and control the shell's background services.

pub mod config;

use std::time::Duration;

use gpui::{App, AppContext, Context};
use services::{ServiceMode, ServiceStatus};
use ui::{ChipStyle, Color, IconName};

use self::config::ServicesConfig;
use crate::config::State;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Fact, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphDots;

const RSS_INTERVAL: Duration = Duration::from_secs(1);

pub fn descriptor(config: &ServicesConfig) -> ModuleDescriptor {
    ModuleDescriptor::new(
        ModuleMeta {
            id: "services",
            prefix: config.prefix.clone().into(),
            aliases: config.aliases.clone(),
            name: "Services",
            icon: GLYPH,
            description: "Inspect, restart and configure services",
        },
        ServicesModule::new,
    )
    .preview(preview)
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
    name: &'static str,
    status: ServiceStatus,
    mode: ServiceMode,
    memory: usize,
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

    fn run(self, name: &str, cx: &mut App) {
        let Some(service) = AppState::managed_services(cx)
            .into_iter()
            .find(|service| service.name() == name)
        else {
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
                State::set_service_mode(name, mode, cx);
            }
        }
    }
}

fn snapshot(cx: &App) -> Vec<ServiceInfo> {
    AppState::managed_services(cx)
        .into_iter()
        .map(|service| ServiceInfo {
            name: service.name(),
            status: service.status(),
            mode: service.mode(),
            memory: service.memory_bytes(),
            controllable: service.controllable(),
        })
        .collect()
}

/// Redraw the page whenever any service changes status.
fn watch_statuses<V: 'static>(cx: &mut Context<V>) {
    let signals: Vec<_> = AppState::managed_services(cx)
        .into_iter()
        .map(|service| service.status_signal())
        .collect();
    for signal in signals {
        watch(cx, signal, |_, _, cx| cx.notify());
    }
}

/// A service action that runs on page `V` and redraws it, since a mode
/// change fires no status signal.
fn service_action<V: 'static>(
    action: ServiceAction,
    name: &'static str,
    title: &str,
    cx: &Context<V>,
) -> Action {
    Action::listener(title.to_string(), cx, move |_, _, cx| {
        action.run(name, cx);
        cx.notify();
        Outcome::Stay
    })
    .icon(action.icon())
}

fn status_color(status: &ServiceStatus) -> Color {
    match status {
        ServiceStatus::Active => Color::Success,
        ServiceStatus::Initializing => Color::Accent,
        ServiceStatus::Error(_) => Color::Error,
        ServiceStatus::Stopped | ServiceStatus::Unavailable => Color::Disabled,
    }
}

fn status_tag(status: &ServiceStatus) -> ChipStyle {
    match status {
        ServiceStatus::Active => ChipStyle::Success,
        ServiceStatus::Initializing => ChipStyle::Accent,
        ServiceStatus::Error(_) => ChipStyle::Error,
        ServiceStatus::Stopped | ServiceStatus::Unavailable => ChipStyle::Default,
    }
}

fn status_hero(service: &ServiceInfo) -> Hero {
    Hero::Status {
        glyph: GLYPH,
        color: status_color(&service.status),
        label: service.status.label().into(),
        lines: vec![
            format!("{} retained", format_bytes(service.memory)).into(),
            format!("start mode {}", service.mode.label()).into(),
        ],
    }
}

pub struct ServicesModule {
    rss: Option<usize>,
}

impl ServicesModule {
    fn new(cx: &mut Context<Self>) -> Self {
        watch_statuses(cx);
        cx.spawn(async move |this, cx| {
            loop {
                let rss = cx.background_spawn(async { process_rss_bytes() }).await;
                let alive = this.update(cx, |this, cx| {
                    this.rss = rss;
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
                cx.background_executor().timer(RSS_INTERVAL).await;
            }
        })
        .detach();
        Self { rss: None }
    }

    fn item(&self, service: &ServiceInfo, retained: usize, cx: &Context<Self>) -> Item {
        let name = service.name;
        let mut actions = ActionPanel::new().action(
            Action::push("Manage", move |cx| ServicePage::new(name, cx))
                .icon(IconName::Settings)
                .shortcut("ctrl-o"),
        );
        for action in ServiceAction::for_service(service) {
            let shortcut = match action {
                ServiceAction::Restart => "ctrl-r",
                _ => "ctrl-s",
            };
            actions =
                actions.action(service_action(action, name, action.label(), cx).shortcut(shortcut));
        }
        if let Some(error) = service.status.error_message() {
            actions = actions.action(Action::copy(error.to_string()).title("Copy Error"));
        }

        let mut inspector = Inspector::new(name)
            .hero(status_hero(service))
            .tag(service.status.label(), status_tag(&service.status))
            .facts([
                Fact::new("Status", service.status.label()).dot(status_color(&service.status)),
                Fact::new("Start mode", service.mode.label()),
                Fact::new("Retained", format_bytes(service.memory)),
                Fact::new(
                    "Controllable",
                    if service.controllable { "yes" } else { "no" },
                ),
                Fact::new("All retained", format_bytes(retained)),
                Fact::new(
                    "Resident",
                    self.rss.map_or("unknown".to_string(), format_bytes),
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
            .meta(Meta::text(service.mode.label()).dot(status_color(&service.status)))
            .inspector(inspector)
            .actions(actions)
    }
}

impl LauncherPage for ServicesModule {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let services = snapshot(cx);
        let running = services
            .iter()
            .filter(|service| service.status.is_operational())
            .count();
        let retained: usize = services.iter().map(|service| service.memory).sum();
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
    name: &'static str,
}

impl ServicePage {
    fn new(name: &'static str, cx: &mut Context<Self>) -> Self {
        watch_statuses(cx);
        Self { name }
    }

    fn info(&self, cx: &App) -> Option<ServiceInfo> {
        snapshot(cx)
            .into_iter()
            .find(|service| service.name == self.name)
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
            .action(service_action(action, self.name, "Run", cx))
            .inspector(
                Inspector::new(match action {
                    ServiceAction::SetMode(mode) => format!("Start mode {}", mode.label()),
                    _ => action.label().to_string(),
                })
                .hero(status_hero(service))
                .subtitle(action.description(self.name))
                .facts([
                    Fact::new("Service", self.name),
                    Fact::new("Status", service.status.label()).dot(status_color(&service.status)),
                    Fact::new("Start mode", service.mode.label()),
                    Fact::new("Retained", format_bytes(service.memory)),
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

fn format_bytes(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    let bytes = bytes as f64;

    if bytes >= KB * KB {
        format!("{:.1} MB", bytes / (KB * KB))
    } else if bytes >= KB {
        format!("{:.1} KB", bytes / KB)
    } else {
        format!("{bytes:.0} B")
    }
}

/// Resident set size of the whole shell process.
///
/// Services share one heap, so this is the only true memory figure available;
/// per-service numbers are the state each one retains.
fn process_rss_bytes() -> Option<usize> {
    // ponytail: 4 KiB pages, true for every Linux target this shell runs on.
    // Read `sysconf(_SC_PAGESIZE)` if that ever stops holding.
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let resident: usize = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(resident * 4096)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_formatted_by_magnitude() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.0 MB");
    }
}
