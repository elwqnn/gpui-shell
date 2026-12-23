//! On-Screen Display (OSD) for volume and brightness changes.
//!
//! Shows a brief overlay with icon, progress bar, and percentage
//! when volume or brightness changes. Auto-dismisses after `motion.hold_ms`.
//!
//! Supports four positions: Top, Bottom, Left, Right.
//! Left/Right use a vertical layout; Top/Bottom use a horizontal layout.

mod config;

pub use config::{OsdConfig, OsdPosition};

use std::sync::LazyLock;

use futures_signals::map_ref;
use futures_signals::signal::SignalExt;
use futures_util::{Stream, StreamExt};
use gpui::{App, Context, Edges, Pixels, Render, Size, Window, prelude::*, px};
use services::{Latest, ManagedService};
use ui::patterns::{BarEdge, OsdIndicator};
use ui::{ActiveTheme, Spacing};

use crate::config::Config;
use crate::dock::config::DockAlign;
use crate::state::AppState;
use crate::status::icons;
use crate::windows::{PanelId, Placement, ShellWindows, SurfaceKind, edge_anchor};

impl OsdPosition {
    fn edge(self) -> BarEdge {
        match self {
            OsdPosition::Top => BarEdge::Top,
            OsdPosition::Bottom => BarEdge::Bottom,
            OsdPosition::Left => BarEdge::Left,
            OsdPosition::Right => BarEdge::Right,
        }
    }

    fn is_vertical(self) -> bool {
        self.edge().is_vertical()
    }

    fn window_size(self) -> Size<Pixels> {
        ui::patterns::osd::window_size(self.is_vertical())
    }

    /// Centred on its edge, a spacing step off it.
    fn placement(self) -> Placement {
        let mut margin = Edges::all(px(0.));
        *self.edge().of(&mut margin) = Spacing::XXXLarge.pixels();
        Placement {
            size: self.window_size(),
            anchor: edge_anchor(self.edge(), Some(DockAlign::Center)),
            margin: Some((margin.top, margin.right, margin.bottom, margin.left)),
            exclusive_zone: None,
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
}

impl OsdView {
    fn new(kind: OsdKind, position: OsdPosition) -> Self {
        Self {
            kind,
            position,
            fit: Default::default(),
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
        // A theme reload that changes the OSD tokens resizes it in place.
        self.fit.request(window, self.position.window_size());

        let (icon, level, muted) = self.icon_and_level();

        OsdIndicator::new(icon, level)
            .vertical(self.position.is_vertical())
            .muted(muted)
    }
}

/// Show or update the OSD with new content, resetting the dismiss timer.
fn show_osd(kind: OsdKind, cx: &mut App) {
    let position = Config::global(cx).osd.position;
    ShellWindows::update_or_open(
        cx,
        SurfaceKind::OSD,
        None,
        |_| position.placement(),
        |osd: &mut OsdView, cx| {
            osd.kind = kind;
            cx.notify();
        },
        move |_, cx| cx.new(|_| OsdView::new(kind, position)),
    );
    schedule_dismiss(cx);
}

/// Show the current volume (`gpuishell --toggle osd-volume`).
pub fn show_volume(cx: &mut App) {
    let audio = AppState::audio(cx).get();
    let (level, muted) = (audio.sink_volume.round(), audio.sink_muted);
    show_osd(OsdKind::Volume { level, muted }, cx);
}

/// Show the current brightness (`gpuishell --toggle osd-brightness`).
pub fn show_brightness(cx: &mut App) {
    let level = AppState::brightness(cx).get().percentage().round();
    show_osd(OsdKind::Brightness { level }, cx);
}

/// Close the OSD window.
fn close_osd(cx: &mut App) {
    ShellWindows::close_singles(cx, SurfaceKind::OSD, &[]);
}

/// The newest show owns the dismiss timer.
static DISMISS: LazyLock<Latest> = LazyLock::new(Latest::new);

/// Schedule the OSD to be dismissed after the timeout, replacing any earlier
/// dismiss.
fn schedule_dismiss(cx: &mut App) {
    let timer = cx.background_executor().timer(ui::motion::hold());
    crate::task::spawn_latest(cx, &DISMISS, timer, |(), cx| close_osd(cx));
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

/// Show the OSD for every change in `values`, a stream of (active, value), but
/// while the control center is open: its sliders show the same level.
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
                cx.update(|cx| {
                    if ShellWindows::active_panel(cx) == Some(PanelId::ControlCenter) {
                        close_osd(cx);
                    } else {
                        show_osd(kind(value), cx);
                    }
                });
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
    use super::{Baseline, OsdKind, OsdView, follow, show_osd};
    use crate::windows::tests::{init, toggle};
    use crate::windows::{PanelId, ShellWindows, SurfaceKind};
    use gpui::TestAppContext;

    #[gpui::test]
    fn the_osd_stays_closed_while_the_control_center_is_open(cx: &mut TestAppContext) {
        init(cx);
        let kind = |level| OsdKind::Brightness { level };
        let osd_open = |cx: &TestAppContext| {
            cx.read(|cx| ShellWindows::single::<OsdView>(cx, SurfaceKind::OSD, None).is_some())
        };
        let change = |cx: &mut TestAppContext| {
            let values = futures_util::stream::iter([(true, 40), (true, 45)]);
            cx.update(|cx| follow(values, kind, cx));
            cx.run_until_parked();
            osd_open(cx)
        };

        assert!(change(cx));
        cx.update(|cx| toggle(PanelId::ControlCenter, false, cx));
        cx.run_until_parked();
        assert!(!change(cx));

        cx.update(|cx| show_osd(kind(45), cx));
        cx.run_until_parked();
        assert!(osd_open(cx), "a toggle shows it");

        cx.update(|cx| toggle(PanelId::Mpris, false, cx));
        cx.run_until_parked();
        assert!(change(cx));
    }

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
