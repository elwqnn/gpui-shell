//! On-Screen Display (OSD) for volume and brightness changes.
//!
//! Shows a brief overlay with icon, progress bar, and percentage
//! when volume or brightness changes. Auto-dismisses after `motion.hold_ms`.
//!
//! Supports four positions: Top, Bottom, Left, Right.
//! Left/Right use a vertical layout; Top/Bottom use a horizontal layout.

mod config;

pub use config::{OsdConfig, OsdPosition};

use futures_signals::signal::SignalExt;
use gpui::{
    AnyWindowHandle, App, Bounds, Context, Entity, Pixels, Point, Render, Size, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, layer_shell::*,
    prelude::*, px,
};
use ui::patterns::OsdIndicator;
use ui::{ActiveTheme, Spacing, dimension};

use crate::config::Config;
use crate::icons;
use crate::state::AppState;

impl OsdPosition {
    fn is_vertical(self) -> bool {
        matches!(self, OsdPosition::Left | OsdPosition::Right)
    }

    fn window_size(self) -> Size<Pixels> {
        let long = dimension(|s| s.osd_length).max(px(1.));
        let short = dimension(|s| s.osd_breadth).max(px(1.));
        if self.is_vertical() {
            Size::new(short, long)
        } else {
            Size::new(long, short)
        }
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

        // The inset all round is what the window's long/short extent leaves
        // the pill.
        div().size_full().p(Spacing::Medium.pixels()).child(
            OsdIndicator::new(icon, level)
                .vertical(self.position.is_vertical())
                .muted(muted)
                .background(cx.theme().surface(cx.theme().tokens().surface.osd)),
        )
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

    // Create new OSD window
    let result = cx.open_window(window_options(position), move |_, cx| {
        cx.new(|_| OsdView::new(kind, position))
    });

    if let Ok(handle) = result {
        let view = handle.update(cx, |_, _, cx| cx.entity().clone()).unwrap();
        crate::windows::ShellWindows::set_osd(
            cx,
            Some(OsdWindowState {
                handle: handle.into(),
                view,
            }),
        );
        schedule_dismiss(cx);
    }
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

/// Initialize OSD listeners for audio and brightness changes.
///
/// Should be called once during app initialization.
pub fn init(cx: &mut App) {
    let audio_service = AppState::audio(cx).clone();
    let brightness_service = AppState::brightness(cx).clone();
    // Track initial values to only show OSD on changes (not on startup)
    let initial_audio = audio_service.get();
    let initial_brightness = brightness_service.get();

    // Audio listener
    cx.spawn({
        let mut signal = audio_service.subscribe().to_stream();
        let audio = audio_service.clone();
        let mut prev_volume = initial_audio.sink_volume;
        let mut prev_muted = initial_audio.sink_muted;

        async move |cx| {
            use futures_util::StreamExt;
            signal.next().await;

            while signal.next().await.is_some() {
                let data = audio.get();
                if data.sink_volume != prev_volume || data.sink_muted != prev_muted {
                    prev_volume = data.sink_volume;
                    prev_muted = data.sink_muted;
                    let kind = OsdKind::Volume {
                        level: data.sink_volume,
                        muted: data.sink_muted,
                    };
                    cx.update(|cx| show_osd(kind, cx));
                }
            }
        }
    })
    .detach();

    // Brightness listener
    cx.spawn({
        let mut signal = brightness_service.subscribe().to_stream();
        let brightness = brightness_service.clone();
        let mut prev_percent = initial_brightness.percentage();

        async move |cx| {
            use futures_util::StreamExt;
            signal.next().await;

            while signal.next().await.is_some() {
                let data = brightness.get();
                let percent = data.percentage();
                if percent != prev_percent {
                    prev_percent = percent;
                    let kind = OsdKind::Brightness { level: percent };
                    cx.update(|cx| show_osd(kind, cx));
                }
            }
        }
    })
    .detach();
}
