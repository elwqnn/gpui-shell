//! The screen recording that runs. It has a global of its own, so the clock of
//! the bar does not follow the other captures.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{App, Context, Global, Render, SharedString, Window, div, prelude::*, px, size};
use services::capture::{self, Area};
use services::{Latest, LocalSlot};
use tokio::sync::oneshot;
use ui::format;

use super::{Captures, Report, file_name, show};
use crate::state::AppState;
use crate::task::{every, spawn_latest};
use crate::windows::{Placement, ShellWindows, SurfaceKind};

#[derive(Default)]
pub struct Recorder {
    running: Option<Recording>,
    latest: Latest,
}

impl Global for Recorder {}

/// Stops when it drops.
struct Recording {
    since: Instant,
    stop: oneshot::Sender<()>,
}

impl Recorder {
    /// Resolves when the new recording has to stop.
    fn start(&mut self) -> impl Future<Output = ()> + Send + 'static {
        let (stop, stopped) = oneshot::channel();
        let since = Instant::now();
        self.running = Some(Recording { since, stop });
        async move { drop(stopped.await) }
    }

    /// Forgets a recording that ended by itself, not one that started since.
    fn ended(&mut self) {
        self.running.take_if(|running| running.stop.is_closed());
    }
}

/// A clear pixel over all windows that redraws each second. wf-recorder takes a
/// frame, and sees a stop, only when the screen changes.
pub struct Pulse;

impl Pulse {
    fn new(cx: &mut Context<Self>) -> Self {
        every(cx, || Duration::from_secs(1), |_, cx| cx.notify());
        Self
    }
}

impl Render for Pulse {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// How long the recording runs, as the bar shows it.
pub fn time(cx: &App) -> Option<SharedString> {
    let running = cx.try_global::<Recorder>()?.running.as_ref()?;
    Some(format::track_time(running.since.elapsed().as_micros() as i64).into())
}

/// False when nothing records.
pub fn stop(cx: &mut App) -> bool {
    let stopped = cx.default_global::<Recorder>().running.take().is_some();
    if stopped {
        tick(cx);
    }
    stopped
}

pub(super) fn begin(area: Area, sound: bool, dir: PathBuf, cx: &mut App) {
    let stop = cx.default_global::<Recorder>().start();
    let work = tokio::spawn(capture::record(area, sound, dir, stop));
    tick(cx);
    let kind = SurfaceKind::PULSE;
    let placement = Placement {
        size: size(px(1.), px(1.)),
        ..Default::default()
    };
    let displays = ShellWindows::targets(cx, kind.displays).into_iter();
    let pulses: Vec<_> = displays
        .map(|id| ShellWindows::open(cx, kind, id, placement, |_, cx| cx.new(Pulse::new)))
        .collect();
    cx.spawn(async move |cx| {
        let done = work.await.unwrap_or_else(|err| Err(err.into()));
        cx.update(|cx| {
            cx.global_mut::<Recorder>().ended();
            tick(cx);
            match done {
                Ok(path) => {
                    let (summary, name) = ("Recording saved".into(), file_name(&path));
                    AppState::notification(cx).post_local(LocalSlot::Captured, summary, name);
                    cx.default_global::<Captures>().report = Some(Report::Video(path));
                }
                Err(err) => show(Report::Failed(format!("{err:#}").into()), cx),
            }
        });
        for pulse in pulses {
            if let Some(pulse) = pulse.await {
                let _ = pulse.update(cx, |_, window, _| window.remove_window());
            }
        }
    })
    .detach();
}

/// Shows the time each second until the stop. Stops the ticks of the call
/// before.
fn tick(cx: &mut App) {
    let recorder = cx.global_mut::<Recorder>();
    let latest = recorder.latest.clone();
    let Some(running) = &recorder.running else {
        latest.begin();
        return;
    };
    let past = running.since.elapsed();
    let next = Duration::from_secs(past.as_secs() + 1) - past;
    let next = cx.background_executor().timer(next);
    spawn_latest(cx, &latest, next, |(), cx| tick(cx));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_end_of_a_recording_keeps_the_next_one() {
        let mut recorder = Recorder::default();
        let first = tokio::spawn(recorder.start());
        recorder.running = None;
        let second = recorder.start();
        first.await.unwrap();
        recorder.ended();
        assert!(recorder.running.is_some());

        drop(second);
        recorder.ended();
        assert!(recorder.running.is_none());
    }
}
