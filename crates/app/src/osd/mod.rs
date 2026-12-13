//! On-Screen Display (OSD) for volume and brightness changes.
//!
//! Shows a brief overlay with icon, progress bar, and percentage
//! when volume or brightness changes. Auto-dismisses after `motion.hold_ms`.
//!
//! Supports four positions: Top, Bottom, Left, Right.
//! Left/Right use a vertical layout; Top/Bottom use a horizontal layout.

mod config;

pub use config::{OsdConfig, OsdPosition};

use futures_signals::map_ref;
use futures_signals::signal::SignalExt;
use futures_util::{Stream, StreamExt};
use gpui::{
    AnyWindowHandle, App, Bounds, Context, Entity, Pixels, Point, Render, Size, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, layer_shell::*,
    prelude::*, px,
};
use services::ManagedService;
use ui::patterns::OsdIndicator;
use ui::{ActiveTheme, Spacing};

use crate::config::Config;
use crate::icons;
use crate::state::AppState;

impl OsdPosition {
    fn is_vertical(self) -> bool {
        matches!(self, OsdPosition::Left | OsdPosition::Right)
    }

    fn window_size(self) -> Size<Pixels> {
        ui::patterns::osd::window_size(self.is_vertical())
    }

    fn anchor(self) -> Anchor {
        match self {
            OsdPosition::Top => Anchor::TOP,
            OsdPosition::Bottom => Anchor::BOTTOM,
            OsdPosition::Left => Anchor::LEFT,
            OsdPosition::Right => Anchor::RIGHT,
        }
    }

    fn margin(self) -> (Pixels, Pixels, Pixels, Pixels) {
        let (edge, none) = (Spacing::XXXLarge.pixels(), px(0.));
        match self {
            OsdPosition::Top => (edge, none, none, none),
            OsdPosition::Bottom => (none, none, edge, none),
            OsdPosition::Left => (none, none, none, edge),
            OsdPosition::Right => (none, edge, none, none),
        }
    }
}

/// What the OSD is currently displaying.
#[derive(Debug, Clone, Copy, PartialEq)]
enum OsdKind {
    Volume { level: u8, muted: bool },
    Brightness { level: u8 },
}

/// The OSD view rendered inside the layer-shell window.
struct OsdView {
    kind: OsdKind,
    position: OsdPosition,
    fit: crate::windows::WindowFit,
    input_cleared: bool,
}

impl OsdView {
    fn new(kind: OsdKind, position: OsdPosition) -> Self {
        Self {
            kind,
            position,
            fit: Default::default(),
            input_cleared: false,
        }
    }

    fn icon_and_level(&self) -> (ui::IconName, u8, bool) {
        match self.kind {
            OsdKind::Volume { level, muted } => (icons::volume_icon(level, muted), level, muted),
            OsdKind::Brightness { level } => (icons::brightness_icon(level), level, false),
        }
    }
}

impl Render for OsdView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(cx.theme().font_size());
        // Display only: clicks on the strip go to the window below.
        if !self.input_cleared {
            window.set_input_region(Some(&[]));
            self.input_cleared = true;
        }
        // A theme reload that changes the OSD tokens resizes it in place.
        self.fit.request(window, self.position.window_size());

        let (icon, level, muted) = self.icon_and_level();

        OsdIndicator::new(icon, level)
            .vertical(self.position.is_vertical())
            .muted(muted)
    }
}

#[derive(Clone)]
pub(crate) struct OsdWindowState {
    handle: AnyWindowHandle,
    view: Entity<OsdView>,
}

fn window_options(position: OsdPosition) -> WindowOptions {
    let margin = position.margin();

    WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: Point::new(px(0.), px(0.)),
            size: position.window_size(),
        })),
        app_id: Some("gpuishell-osd".to_string()),
        window_background: WindowBackgroundAppearance::Transparent,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: "osd".to_string(),
            layer: Layer::Overlay,
            anchor: position.anchor(),
            exclusive_zone: None,
            margin: Some(margin),
            keyboard_interactivity: KeyboardInteractivity::None,
            ..Default::default()
        }),
        focus: false,
        ..Default::default()
    }
}

/// Show or update the OSD with new content, resetting the dismiss timer.
fn show_osd(kind: OsdKind, cx: &mut App) {
    let position = Config::global(cx).osd.position;

    // If OSD window already exists, update it
    if let Some(state) = crate::windows::ShellWindows::osd(cx) {
        let view = state.view.clone();
        let handle = state.handle;
        let ok = cx
            .update_window(handle, |_, _, cx| {
                view.update(cx, |osd, cx| {
                    osd.kind = kind;
                    cx.notify();
                });
            })
            .is_ok();

        if ok {
            schedule_dismiss(cx);
            return;
        }
        // Window was closed externally, fall through to create new one
    }

    crate::windows::ShellWindows::open_single(
        cx,
        crate::windows::SingleWindow::Osd,
        window_options(position),
        move |window, cx| {
            let view = cx.new(|_| OsdView::new(kind, position));
            let state = OsdWindowState {
                handle: window.window_handle(),
                view: view.clone(),
            };
            crate::windows::ShellWindows::set_osd(cx, Some(state));
            view
        },
    );
    schedule_dismiss(cx);
}

/// Close the OSD window.
fn close_osd(cx: &mut App) {
    if let Some(state) = crate::windows::ShellWindows::osd(cx) {
        crate::windows::ShellWindows::set_osd(cx, None);
        let _ = cx.update_window(state.handle, |_, window, _cx| {
            window.remove_window();
        });
    }
}

/// Generation counter for dismiss scheduling.
static DISMISS_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Schedule the OSD to be dismissed after the timeout.
/// Each call increments the generation so previous timers become stale.
fn schedule_dismiss(cx: &mut App) {
    let generation = DISMISS_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;

    cx.spawn(async move |cx| {
        cx.background_executor().timer(ui::motion::hold()).await;

        // Only dismiss if no newer show_osd call happened
        let current = DISMISS_GENERATION.load(std::sync::atomic::Ordering::SeqCst);
        if generation == current {
            cx.update(close_osd);
        }
    })
    .detach();
}

/// Decides which values the OSD shows. Each transition into Active takes the
/// current value as the baseline, so startup and restarts stay quiet.
struct Baseline<T> {
    last: Option<T>,
}

impl<T: PartialEq + Copy> Baseline<T> {
    fn new() -> Self {
        Self { last: None }
    }

    /// The value to show, if it changed while the service was Active.
    fn observe(&mut self, active: bool, value: T) -> Option<T> {
        if !active {
            self.last = None;
            return None;
        }
        match self.last.replace(value) {
            Some(last) if last != value => Some(value),
            _ => None,
        }
    }
}

/// Show the OSD for every change in `values`, a stream of (active, value).
fn follow<T: PartialEq + Copy + 'static>(
    values: impl Stream<Item = (bool, T)> + 'static,
    kind: fn(T) -> OsdKind,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let mut baseline = Baseline::new();
        let mut values = Box::pin(values);
        while let Some((active, value)) = values.next().await {
            if let Some(value) = baseline.observe(active, value) {
                cx.update(|cx| show_osd(kind(value), cx));
            }
        }
    })
    .detach();
}

/// Initialize OSD listeners for audio and brightness changes.
///
/// Should be called once during app initialization.
pub fn init(cx: &mut App) {
    let audio = AppState::audio(cx);
    let volume = map_ref! {
        let status = audio.status_signal(),
        let data = audio.subscribe() =>
            (status.is_operational(), (data.sink_volume.round(), data.sink_muted))
    }
    .to_stream();
    follow(
        volume,
        |(level, muted)| OsdKind::Volume { level, muted },
        cx,
    );

    let brightness = AppState::brightness(cx);
    let level = map_ref! {
        let status = brightness.status_signal(),
        let data = brightness.subscribe() => (status.is_operational(), data.percentage().round())
    }
    .to_stream();
    follow(level, |level| OsdKind::Brightness { level }, cx);
}

#[cfg(test)]
mod tests {
    use super::Baseline;

    #[test]
    fn startup_is_quiet() {
        let mut baseline = Baseline::new();
        assert_eq!(baseline.observe(false, (0, false)), None);
        assert_eq!(baseline.observe(true, (40, false)), None);
    }

    #[test]
    fn a_change_after_the_baseline_shows() {
        let mut baseline = Baseline::new();
        baseline.observe(true, (40, false));
        assert_eq!(baseline.observe(true, (45, false)), Some((45, false)));
        assert_eq!(baseline.observe(true, (45, false)), None);
    }

    #[test]
    fn a_restart_is_quiet() {
        let mut baseline = Baseline::new();
        baseline.observe(true, (40, false));
        assert_eq!(baseline.observe(false, (40, false)), None);
        assert_eq!(baseline.observe(false, (55, false)), None);
        assert_eq!(baseline.observe(true, (55, false)), None);
    }

    #[test]
    fn a_mute_toggle_shows() {
        let mut baseline = Baseline::new();
        baseline.observe(true, (40, false));
        assert_eq!(baseline.observe(true, (40, true)), Some((40, true)));
    }

    #[test]
    fn a_recovery_is_quiet() {
        let mut baseline = Baseline::new();
        baseline.observe(true, 30);
        assert_eq!(baseline.observe(false, 30), None);
        assert_eq!(baseline.observe(true, 70), None);
        assert_eq!(baseline.observe(true, 75), Some(75));
    }
}
