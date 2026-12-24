//! Application-wide runtime state stored as a GPUI global.

use std::fmt::Debug;
use std::ops::Deref;
use std::rc::Rc;
use std::time::Instant;

use futures_signals::signal::{Signal, SignalExt};
use futures_util::StreamExt;
use gpui::{App, Context, DisplayId, Global, Task, Window};
use services::{
    ManagedService, NotificationCommand, NotificationSubscriber, ServiceCore, ServiceMode,
};
use ui::Handler;

use crate::config::State;

/// Maps each bar window to the display it was explicitly opened on.
///
/// We can't correlate a window to a compositor monitor by position: gpui's
/// `Display::bounds()` doesn't reflect real global monitor placement in this
/// fork (every display reports origin (0, 0) regardless of its actual
/// position), and `Window::display()` is separately unreliable for
/// layer-shell windows (gpui_linux derives it from `primary_output_scale()`,
/// which just picks whichever output has the highest scale factor). We also
/// can't assume `cx.displays()` and the compositor's own monitor list
/// enumerate outputs in the same order - on at least one real dual-monitor
/// setup they didn't, which silently swapped which bar controlled which
/// monitor. So instead we record the specific `DisplayId` each window was
/// opened with, and match it against a compositor monitor by name via
/// `PlatformDisplay::uuid()` (see the `bar` and `dock` modules'
/// monitor-matching code), which gpui_linux derives deterministically from
/// the Wayland output's name.
/// Look up the display a bar window was opened on.
pub fn display_id_for_window(window: &Window, cx: &App) -> Option<DisplayId> {
    crate::windows::ShellWindows::display_for_window(cx, window)
}

/// Find the compositor monitor backing a gpui display.
///
/// `gpui_linux`'s `PlatformDisplay::uuid()` is a deterministic hash of the
/// Wayland output's name (`Uuid::new_v5(NAMESPACE_DNS, name)`), so hashing
/// each compositor monitor name the same way identifies the pair without
/// relying on enumeration order - which `cx.displays()` and the
/// compositor's own list do not share (see [`display_id_for_window`]).
pub(crate) fn monitor_for_display<'a>(
    display_id: Option<DisplayId>,
    state: &'a services::CompositorState,
    cx: &App,
) -> Option<&'a services::Monitor> {
    let display_uuid = cx.find_display(display_id?)?.uuid().ok()?;
    state.monitors.iter().find(|monitor| {
        uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_DNS, monitor.name.as_bytes()) == display_uuid
    })
}

/// Logical (scale-corrected) size of the monitor backing a gpui display.
///
/// Prefer this over `PlatformDisplay::bounds()` for anything that has to
/// match the real screen extent. gpui derives its display bounds from the
/// integer `wl_output.scale`, and Wayland's core output protocol carries no
/// fractional scale - a screen running at 1.5 advertises 2, so gpui reports
/// two thirds of the true logical size.
///
/// Returns `None` when the compositor backend does not publish monitor
/// geometry (the Niri backend leaves it at zero), leaving the caller to
/// fall back to gpui's own bounds.
pub(crate) fn logical_display_size(
    display_id: Option<DisplayId>,
    cx: &App,
) -> Option<gpui::Size<gpui::Pixels>> {
    let state = cx.try_global::<AppState>()?.services.compositor.get();
    let monitor = monitor_for_display(display_id, &state, cx)?;
    if monitor.scale <= 0.0 || monitor.width == 0 || monitor.height == 0 {
        return None;
    }
    Some(gpui::size(
        gpui::px(monitor.width as f32 / monitor.scale),
        gpui::px(monitor.height as f32 / monitor.scale),
    ))
}

/// [`logical_display_size`] of `display_id` or the primary display, falling
/// back to gpui's bounds and then 1080p.
pub(crate) fn display_extent(display_id: Option<DisplayId>, cx: &App) -> gpui::Size<gpui::Pixels> {
    let display_id = display_id.or_else(|| cx.primary_display().map(|display| display.id()));
    logical_display_size(display_id, cx)
        .or_else(|| {
            display_id
                .and_then(|id| cx.find_display(id))
                .map(|display| display.bounds().size)
        })
        .unwrap_or_else(|| gpui::size(gpui::px(1920.), gpui::px(1080.)))
}

/// The most an exclusive zone on a `vertical` edge may take: half the display across.
pub(crate) fn max_zone(display_id: Option<DisplayId>, vertical: bool, cx: &App) -> gpui::Pixels {
    let extent = display_extent(display_id, cx);
    (if vertical {
        extent.width
    } else {
        extent.height
    }) * 0.5
}

/// A service the shell can inspect and control.
pub(crate) struct ServiceDescriptor {
    /// Its key under `[services]`.
    pub id: &'static str,
    service: fn(&Services) -> &dyn ManagedService,
}

impl ServiceDescriptor {
    pub(crate) fn get<'a>(&self, cx: &'a App) -> &'a dyn ManagedService {
        (self.service)(AppState::services(cx))
    }
}

/// One entry per managed service: its `Services` field and `AppState`
/// accessor, its type in `services`, and its `[services]` key. `;svc` lists
/// them in this order. Applications is not managed, and the compositor
/// connects first, async, and never stops, so both are written out.
macro_rules! services {
    ($($field:ident: $ty:ident = $id:literal,)*) => {
        /// Every system integration, built once at startup.
        #[derive(Clone)]
        pub(crate) struct Services {
            pub applications: services::ApplicationsService,
            pub compositor: services::CompositorSubscriber,
            $(pub $field: services::$ty,)*
        }

        /// Every managed service.
        pub(crate) static SERVICES: &[ServiceDescriptor] = &[
            $(ServiceDescriptor { id: $id, service: |s| &s.$field },)*
            ServiceDescriptor { id: "compositor", service: |s| &s.compositor },
        ];

        /// Build every service. Only the compositor connects here - the rest
        /// are inert until [`AppState::start_services`] applies the modes.
        pub(crate) async fn init_services() -> anyhow::Result<Services> {
            let started = Instant::now();
            let compositor = services::CompositorSubscriber::new().await?;
            tracing::info!("Connected to the compositor in {:?}", started.elapsed());
            Ok(Services {
                applications: services::ApplicationsService::new(),
                compositor,
                $($field: services::$ty::new(),)*
            })
        }

        /// The display names, compositor aside: it cannot be built here.
        #[cfg(test)]
        pub(crate) fn service_names() -> Vec<&'static str> {
            vec![$(services::$ty::new().name(),)*]
        }

        impl AppState {
            $(
                pub fn $field(cx: &App) -> &services::$ty {
                    started(&Self::services(cx).$field)
                }
            )*
        }
    };
}

services! {
    audio: AudioSubscriber = "audio",
    network: NetworkSubscriber = "network",
    bluetooth: BluetoothSubscriber = "bluetooth",
    upower: UPowerSubscriber = "upower",
    mpris: MprisSubscriber = "mpris",
    notification: NotificationSubscriber = "notifications",
    tray: TraySubscriber = "tray",
    sysinfo: SysInfoSubscriber = "sysinfo",
    privacy: PrivacySubscriber = "privacy",
    wallpaper: WallpaperSubscriber = "wallpaper",
    brightness: BrightnessSubscriber = "brightness",
    clipboard: ClipboardSubscriber = "clipboard",
    session: SessionSubscriber = "session",
    widgets: WidgetsSubscriber = "widgets",
}

/// Watch a signal and apply distinct consecutive updates to component state.
pub(crate) fn watch<C, S, T, F>(cx: &mut Context<C>, signal: S, on_update: F)
where
    C: 'static,
    S: Signal<Item = T> + Unpin + 'static,
    T: Clone + PartialEq + 'static,
    F: Fn(&mut C, T, &mut Context<C>) + 'static,
{
    watch_task(cx, signal, on_update).detach();
}

/// [`watch`] that stops when the returned task is dropped.
pub(crate) fn watch_task<C, S, T, F>(cx: &mut Context<C>, signal: S, on_update: F) -> Task<()>
where
    C: 'static,
    S: Signal<Item = T> + Unpin + 'static,
    T: Clone + PartialEq + 'static,
    F: Fn(&mut C, T, &mut Context<C>) + 'static,
{
    cx.spawn(async move |this, cx| {
        let mut stream = signal.to_stream();
        let mut previous = None;
        while let Some(data) = stream.next().await {
            if previous.as_ref() == Some(&data) {
                continue;
            }
            previous = Some(data.clone());
            let update = &on_update;
            if this
                .update(cx, move |this, cx| {
                    update(this, data, cx);
                })
                .is_err()
            {
                break;
            }
        }
    })
}

/// A view's copy of a service's state, stored on each change before the view redraws.
pub(crate) struct Watched<T>(T);

impl<T: Clone + PartialEq + 'static> Watched<T> {
    /// Snapshot of `service`, kept current in the field `field` points at,
    /// e.g. `Watched::new(cx, AppState::upower, |this| &mut this.upower)`.
    pub(crate) fn new<V: 'static, S, C>(
        cx: &mut Context<V>,
        service: impl FnOnce(&App) -> &S,
        field: fn(&mut V) -> &mut Self,
    ) -> Self
    where
        S: Deref<Target = ServiceCore<T, C>>,
    {
        Self::new_with(cx, service, field, |_, _, _| {})
    }

    /// [`Self::new`] that also runs `changed` with the previous value after each store.
    pub(crate) fn new_with<V: 'static, S, C>(
        cx: &mut Context<V>,
        service: impl FnOnce(&App) -> &S,
        field: fn(&mut V) -> &mut Self,
        changed: impl Fn(&mut V, &T, &mut Context<V>) + 'static,
    ) -> Self
    where
        S: Deref<Target = ServiceCore<T, C>>,
    {
        let service = service(cx);
        let value = service.get();
        watch(cx, service.subscribe(), move |this, data, cx| {
            let previous = std::mem::replace(&mut field(this).0, data);
            changed(this, &previous, cx);
            cx.notify();
        });
        Self(value)
    }
}

impl<T> Deref for Watched<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

/// A click handler that dispatches `command`.
pub(crate) trait Command<C> {
    fn command(&self, command: C) -> Handler;
}

impl<D, C> Command<C> for ServiceCore<D, C>
where
    D: Clone + 'static,
    C: Clone + Debug + Send + Sync + 'static,
{
    fn command(&self, command: C) -> Handler {
        let core = self.clone();
        Rc::new(move |_, _| core.dispatch(command.clone()))
    }
}

/// Its own `dispatch` applies state-only commands without the queue.
impl Command<NotificationCommand> for NotificationSubscriber {
    fn command(&self, command: NotificationCommand) -> Handler {
        let subscriber = self.clone();
        Rc::new(move |_, _| subscriber.dispatch(command.clone()))
    }
}

/// Global runtime state shared across views/widgets.
#[derive(Clone)]
pub struct AppState {
    services: Services,
}

impl Global for AppState {}

impl AppState {
    /// Initialize the global app state and bring services up.
    pub(crate) fn init(services: Services, cx: &mut App) {
        let stay_awake = services.session.stay_awake().clone();
        stay_awake.set(State::keep_awake(cx));
        cx.set_global(Self { services });
        Self::start_services(cx);
        if stay_awake.get() {
            // The access starts a lazy service.
            Self::session(cx);
        }
        cx.spawn(async move |cx| {
            let mut changes = stay_awake.signal().to_stream();
            while let Some(on) = changes.next().await {
                cx.update(|cx| State::set_keep_awake(on, cx));
            }
        })
        .detach();
    }

    /// Apply the configured startup mode to every service, starting the
    /// eager ones. Lazy services start on first access, `off` ones never do.
    fn start_services(cx: &App) {
        for descriptor in SERVICES {
            let service = descriptor.get(cx);
            if !service.controllable() {
                continue;
            }

            let mode = State::service_mode(descriptor.id, cx);
            service.lifecycle().set_mode(mode);
            if mode == ServiceMode::Eager {
                service.start();
            }
        }
    }

    /// Get the global app state.
    #[inline(always)]
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    #[inline(always)]
    fn services(cx: &App) -> &Services {
        &Self::global(cx).services
    }

    #[inline(always)]
    pub fn applications(cx: &App) -> &services::ApplicationsService {
        &Self::services(cx).applications
    }

    #[inline(always)]
    pub fn compositor(cx: &App) -> &services::CompositorSubscriber {
        &Self::services(cx).compositor
    }
}

/// A lazy service starts on its first access.
fn started<S: ManagedService>(service: &S) -> &S {
    service.ensure_started();
    service
}

/// Start `target`; an app goes to the Recent apps, wherever it was launched from.
pub(crate) fn launch(target: services::Target, cx: &mut App) {
    match AppState::applications(cx).launch(&target) {
        Ok(Some(id)) => State::record_launch(&id, cx),
        Ok(None) => {}
        Err(err) => tracing::warn!("Failed to launch {target:?}: {err}"),
    }
}

/// Focus `window` when there is one, else launch `app`.
pub(crate) fn focus_or_launch(
    window: Option<&services::Window>,
    app: Option<services::Target>,
    cx: &mut App,
) {
    match (window, app) {
        (Some(window), _) => AppState::compositor(cx)
            .dispatch(services::CompositorCommand::FocusWindow(window.id.clone())),
        (None, Some(app)) => launch(app, cx),
        (None, None) => {}
    }
}
