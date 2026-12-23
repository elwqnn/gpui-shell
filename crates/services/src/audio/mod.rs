//! Audio service for volume control via PulseAudio/PipeWire.
//!
//! This module provides a reactive subscriber for monitoring and controlling
//! audio sinks (outputs) and sources (inputs): their volume, and which one is
//! the default. Both monitoring and commands go through libpulse on one
//! mainloop thread.

use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::Arc;

use anyhow::{Context as _, anyhow, bail};
use futures_signals::signal::Mutable;
use libpulse_binding::{
    callbacks::ListResult,
    context::{self, Context, FlagSet, introspect::Introspector, subscribe::InterestMaskSet},
    mainloop::api::Mainloop as _,
    mainloop::events::io::FlagSet as IoEventFlagSet,
    mainloop::standard::{IterateResult, Mainloop},
    proplist::{Proplist, properties::APPLICATION_NAME},
    volume::{ChannelVolumes, Volume},
};
use tracing::{debug, error};

use crate::Percent;
use crate::jobs::{JobQueue, JobReceiver};
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};

const DEFAULT_SINK: &str = "@DEFAULT_SINK@";
const DEFAULT_SOURCE: &str = "@DEFAULT_SOURCE@";

crate::memory::heap_size!(AudioDevice { name, description });
crate::memory::heap_size!(AudioData {
    sinks,
    sources,
    default_sink,
    default_source
});

/// An output or an input that can be the default one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    /// The PulseAudio name, which selects it.
    pub name: String,
    /// The name to show.
    pub description: String,
}

impl AudioDevice {
    /// `None` for a device with no name and for a monitor, which mirrors a
    /// sink.
    fn new(name: Option<&str>, description: Option<&str>, monitor: bool) -> Option<Self> {
        let name = name.filter(|_| !monitor)?;
        let description = description.filter(|text| !text.trim().is_empty());
        Some(Self {
            name: name.to_string(),
            description: description.unwrap_or(name).to_string(),
        })
    }
}

/// Audio device data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioData {
    /// Sink (output) volume, in whole percents.
    pub sink_volume: Percent,
    /// Whether the sink is muted.
    pub sink_muted: bool,
    /// Source (input) volume, in whole percents.
    pub source_volume: Percent,
    /// Whether the source is muted.
    pub source_muted: bool,
    /// Every sink.
    pub sinks: Vec<AudioDevice>,
    /// Every source that is not the monitor of a sink.
    pub sources: Vec<AudioDevice>,
    /// The name of the default sink.
    pub default_sink: Option<String>,
    /// The name of the default source. A monitor is not in `sources`.
    pub default_source: Option<String>,
}

/// Commands for controlling audio.
#[derive(Debug, Clone)]
pub enum AudioCommand {
    SetSinkVolume(Percent),
    SetSourceVolume(Percent),
    /// Toggle sink mute state.
    ToggleSinkMute,
    /// Toggle source mute state.
    ToggleSourceMute,
    /// Adjust sink volume by delta percentage (+/-).
    AdjustSinkVolume(i8),
    /// Adjust source volume by delta percentage (+/-).
    AdjustSourceVolume(i8),
    /// Make the sink of this name the default one.
    SetDefaultSink(String),
    /// Make the source of this name the default one.
    SetDefaultSource(String),
}

/// Event-driven audio subscriber.
///
/// This subscriber monitors audio state via PulseAudio's subscribe API
/// and provides reactive state updates through `futures_signals`.
#[derive(Debug, Clone)]
pub struct AudioSubscriber {
    core: crate::ServiceCore<AudioData, AudioCommand>,
}

impl std::ops::Deref for AudioSubscriber {
    type Target = crate::ServiceCore<AudioData, AudioCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl Default for AudioSubscriber {
    fn default() -> Self {
        use AudioCommand::{SetSinkVolume, SetSourceVolume};
        Self {
            // A slider drag only needs its last value per device.
            core: crate::ServiceCore::with_jobs(JobQueue::new("Audio").coalesce(|older, newer| {
                matches!(
                    (older, newer),
                    (SetSinkVolume(_), SetSinkVolume(_)) | (SetSourceVolume(_), SetSourceVolume(_))
                )
            })),
        }
    }
}

impl AudioSubscriber {
    /// Create a new audio subscriber. Monitoring starts with
    /// [`ManagedService::start`].
    pub fn new() -> Self {
        Self::default()
    }
}

impl ManagedService for AudioSubscriber {
    fn name(&self) -> &'static str {
        "Audio"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    fn start(&self) {
        let token = self.lifecycle.begin();

        // The mainloop thread sleeps in `iterate(true)` until PulseAudio has
        // something for it. Writing a byte to this pair wakes it for a queued
        // command or a stop.
        let (wake_rx, wake_tx) = match UnixStream::pair().and_then(|(rx, tx)| {
            rx.set_nonblocking(true)?;
            tx.set_nonblocking(true)?;
            Ok((rx, Arc::new(tx)))
        }) {
            Ok(pair) => pair,
            Err(e) => {
                error!("Failed to create the audio wake-up socket: {}", e);
                token.error(e.to_string());
                return;
            }
        };

        let mut jobs = self.jobs.attach({
            let wake_tx = wake_tx.clone();
            move || wake(&wake_tx)
        });

        let data = self.data.clone();
        token.supervise_blocking(self.name(), move |token| {
            let wake_tx = wake_tx.clone();
            let _wake = token.wake_on_cancel(move || wake(&wake_tx));
            run(&data, token, &mut jobs, wake_rx.try_clone()?)
        });
    }
}

/// Nudge the mainloop thread. A full socket already has a wake-up pending.
fn wake(tx: &UnixStream) {
    let _ = (&*tx).write(&[1]);
}

/// Whole percents, so a channel's rounding noise never reads as a change.
fn volume_to_percent(volume: Volume) -> Percent {
    let ratio = volume.0 as f64 / Volume::NORMAL.0 as f64;
    Percent::new((ratio * 100.).round())
}

fn percent_to_volume(percent: Percent) -> Volume {
    Volume((Volume::NORMAL.0 as f64 * percent.ratio()).round() as u32)
}

/// What the mainloop thread knows about the default devices.
#[derive(Default)]
struct Local {
    data: AudioData,
    /// Per-channel volumes, kept so a volume change preserves balance.
    sink: Option<ChannelVolumes>,
    source: Option<ChannelVolumes>,
    /// Counts the volume and mute commands, to find the answer of a query
    /// that is older than one of them.
    edits: u64,
}

impl Local {
    fn device(&mut self, sink: bool) -> (&mut Option<ChannelVolumes>, &mut Percent, &mut bool) {
        let data = &mut self.data;
        if sink {
            (&mut self.sink, &mut data.sink_volume, &mut data.sink_muted)
        } else {
            (
                &mut self.source,
                &mut data.source_volume,
                &mut data.source_muted,
            )
        }
    }

    /// Take the answer of a query sent at `edits`. `false` when a command came
    /// after it: the old volume must not undo that command.
    fn answer(&mut self, sink: bool, edits: u64, volume: ChannelVolumes, mute: bool) -> bool {
        if edits != self.edits {
            return false;
        }
        let (channels, percent, muted) = self.device(sink);
        *percent = volume_to_percent(volume.avg());
        *muted = mute;
        *channels = Some(volume);
        true
    }
}

/// One run of the PulseAudio thread: connect, snapshot, then follow events
/// and run queued commands until the token is superseded.
fn run(
    data: &Mutable<AudioData>,
    token: &RunToken,
    jobs: &mut JobReceiver<AudioCommand>,
    wake_rx: UnixStream,
) -> anyhow::Result<()> {
    let mut proplist = Proplist::new().context("creating PulseAudio proplist")?;
    let _ = proplist.set_str(APPLICATION_NAME, "gpuishell");

    let mut mainloop = Mainloop::new().context("creating PulseAudio mainloop")?;

    // Declared after the mainloop so it is dropped before it.
    let _wake_event = mainloop
        .new_io_event(
            wake_rx.as_raw_fd(),
            IoEventFlagSet::INPUT,
            Box::new(move |_, _, _| {
                let mut buf = [0u8; 64];
                while matches!((&wake_rx).read(&mut buf), Ok(n) if n > 0) {}
            }),
        )
        .context("registering the PulseAudio wake-up event")?;

    let mut context = Context::new_with_proplist(&mainloop, "gpuishell", &proplist)
        .context("creating PulseAudio context")?;
    context
        .connect(None, FlagSet::NOFLAGS, None)
        .map_err(|e| anyhow!("connecting to PulseAudio: {e}"))?;

    // Wait for context to be ready
    loop {
        if !token.alive() {
            return Ok(());
        }
        iterate(&mut mainloop, true)?;
        match context.get_state() {
            context::State::Ready => break,
            context::State::Failed | context::State::Terminated => {
                bail!("PulseAudio context failed or terminated")
            }
            _ => {}
        }
    }

    debug!("PulseAudio connection established");

    let pending_queries = Rc::new(Cell::new(0u32));
    let local = Rc::new(RefCell::new(Local::default()));
    let needs_refresh = Rc::new(Cell::new(true));

    let query_sink = {
        let introspector = context.introspect();
        let local = local.clone();
        let pending = pending_queries.clone();
        let needs_refresh = needs_refresh.clone();
        move || {
            pending.set(pending.get() + 1);
            let local = local.clone();
            let pending = pending.clone();
            let needs_refresh = needs_refresh.clone();
            let edits = local.borrow().edits;
            introspector.get_sink_info_by_name(DEFAULT_SINK, move |result| match result {
                ListResult::Item(sink) => {
                    let mut local = local.borrow_mut();
                    local.data.default_sink = sink.name.as_deref().map(str::to_string);
                    if !local.answer(true, edits, sink.volume, sink.mute) {
                        needs_refresh.set(true);
                    }
                }
                ListResult::End | ListResult::Error => {
                    pending.set(pending.get().saturating_sub(1));
                }
            });
        }
    };

    let query_source = {
        let introspector = context.introspect();
        let local = local.clone();
        let pending = pending_queries.clone();
        let needs_refresh = needs_refresh.clone();
        move || {
            pending.set(pending.get() + 1);
            let local = local.clone();
            let pending = pending.clone();
            let needs_refresh = needs_refresh.clone();
            let edits = local.borrow().edits;
            introspector.get_source_info_by_name(DEFAULT_SOURCE, move |result| match result {
                ListResult::Item(source) => {
                    let mut local = local.borrow_mut();
                    local.data.default_source = source.name.as_deref().map(str::to_string);
                    // Skip monitor sources (they mirror sinks)
                    if source.monitor_of_sink.is_none()
                        && !local.answer(false, edits, source.volume, source.mute)
                    {
                        needs_refresh.set(true);
                    }
                }
                ListResult::End | ListResult::Error => {
                    pending.set(pending.get().saturating_sub(1));
                }
            });
        }
    };

    let query_devices = {
        let introspector = context.introspect();
        let local = local.clone();
        let pending = pending_queries.clone();
        move || {
            pending.set(pending.get() + 2);
            let done = {
                let pending = pending.clone();
                move || pending.set(pending.get().saturating_sub(1))
            };

            let (sinks, finish) = (local.clone(), done.clone());
            let mut devices = Vec::new();
            introspector.get_sink_info_list(move |result| match result {
                ListResult::Item(sink) => devices.extend(AudioDevice::new(
                    sink.name.as_deref(),
                    sink.description.as_deref(),
                    false,
                )),
                ListResult::End => {
                    sinks.borrow_mut().data.sinks = std::mem::take(&mut devices);
                    finish();
                }
                ListResult::Error => finish(),
            });

            let sources = local.clone();
            let mut devices = Vec::new();
            introspector.get_source_info_list(move |result| match result {
                ListResult::Item(source) => devices.extend(AudioDevice::new(
                    source.name.as_deref(),
                    source.description.as_deref(),
                    source.monitor_of_sink.is_some(),
                )),
                ListResult::End => {
                    sources.borrow_mut().data.sources = std::mem::take(&mut devices);
                    done();
                }
                ListResult::Error => done(),
            });
        }
    };

    // Re-query on every sink, source or server change.
    context.subscribe(
        InterestMaskSet::SINK
            .union(InterestMaskSet::SOURCE)
            .union(InterestMaskSet::SERVER),
        |success| {
            if !success {
                error!("PulseAudio subscription failed");
            }
        },
    );
    let needs_refresh_cb = needs_refresh.clone();
    context.set_subscribe_callback(Some(Box::new(move |_facility, _operation, _idx| {
        needs_refresh_cb.set(true);
    })));

    let mut introspector = context.introspect();
    let mut published: Option<AudioData> = None;

    while token.alive() {
        if needs_refresh.replace(false) {
            query_sink();
            query_source();
            query_devices();
        }

        jobs.drain(|command| {
            apply(
                command,
                &mut context,
                &mut introspector,
                &mut local.borrow_mut(),
            )
        });

        // Publish once every query in flight has answered, so a half-updated
        // snapshot never reaches the UI.
        if pending_queries.get() == 0 {
            let current = local.borrow().data.clone();
            if published.as_ref() != Some(&current) {
                debug!(
                    "Audio state: sink={}% (muted={}), source={}% (muted={})",
                    current.sink_volume.get(),
                    current.sink_muted,
                    current.source_volume.get(),
                    current.source_muted
                );
                token.write(data, |data| *data = current.clone());
                // Active only once `data` holds real values, see the OSD.
                if published.replace(current).is_none() {
                    token.active();
                }
            }
        }

        iterate(&mut mainloop, !needs_refresh.get())?;
        if matches!(
            context.get_state(),
            context::State::Failed | context::State::Terminated
        ) {
            bail!("PulseAudio connection lost");
        }
    }

    Ok(())
}

fn iterate(mainloop: &mut Mainloop, block: bool) -> anyhow::Result<()> {
    match mainloop.iterate(block) {
        IterateResult::Success(_) => Ok(()),
        IterateResult::Quit(_) | IterateResult::Err(_) => bail!("PulseAudio mainloop error"),
    }
}

/// Run one command against the default devices.
///
/// `local` is updated right away so the next queued command (another +5%
/// click) builds on this one instead of on the last snapshot.
fn apply(
    command: AudioCommand,
    context: &mut Context,
    introspector: &mut Introspector,
    local: &mut Local,
) -> anyhow::Result<()> {
    let data = &local.data;
    let step = |current: Percent, delta: i8| Some(current.step(delta.into()));
    let (sink, volume, toggle_mute) = match command {
        AudioCommand::SetSinkVolume(v) => (true, Some(v), false),
        AudioCommand::SetSourceVolume(v) => (false, Some(v), false),
        AudioCommand::AdjustSinkVolume(d) => (true, step(data.sink_volume, d), false),
        AudioCommand::AdjustSourceVolume(d) => (false, step(data.source_volume, d), false),
        AudioCommand::ToggleSinkMute => (true, None, true),
        AudioCommand::ToggleSourceMute => (false, None, true),
        // The streams that follow the default move with it; the server event
        // brings the new state.
        AudioCommand::SetDefaultSink(name) => {
            context.set_default_sink(&name, default_set("output"));
            return Ok(());
        }
        AudioCommand::SetDefaultSource(name) => {
            context.set_default_source(&name, default_set("input"));
            return Ok(());
        }
    };

    let name = if sink { DEFAULT_SINK } else { DEFAULT_SOURCE };
    let (channels, percent, muted) = local.device(sink);

    if let Some(target) = volume {
        let channels = channels
            .as_mut()
            .ok_or_else(|| anyhow!("no {name} to set the volume of"))?;
        channels
            .scale(percent_to_volume(target))
            .ok_or_else(|| anyhow!("scaling the {name} volume"))?;
        if sink {
            introspector.set_sink_volume_by_name(name, channels, None);
        } else {
            introspector.set_source_volume_by_name(name, channels, None);
        }
        *percent = target;
    }

    if toggle_mute {
        *muted = !*muted;
        if sink {
            introspector.set_sink_mute_by_name(name, *muted, None);
        } else {
            introspector.set_source_mute_by_name(name, *muted, None);
        }
    }
    local.edits += 1;

    Ok(())
}

/// Logs and reports a default device that the server refused, after the
/// command ended.
fn default_set(direction: &'static str) -> impl FnMut(bool) + 'static {
    move |success| {
        if !success {
            error!("PulseAudio refused the default {direction}");
            crate::jobs::report("Audio");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_list_skips_monitors_and_names_every_device() {
        let devices: Vec<AudioDevice> = [
            (Some("alsa_output.pci"), Some("Built-in speakers"), false),
            (Some("alsa_output.pci.monitor"), Some("Monitor"), true),
            (Some("bluez_output.1"), None, false),
            (Some("null"), Some(" "), false),
            (None, Some("No name"), false),
        ]
        .into_iter()
        .filter_map(|(name, description, monitor)| AudioDevice::new(name, description, monitor))
        .collect();
        let shown: Vec<_> = devices
            .iter()
            .map(|device| (device.name.as_str(), device.description.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("alsa_output.pci", "Built-in speakers"),
                ("bluez_output.1", "bluez_output.1"),
                ("null", "null"),
            ]
        );
    }

    #[test]
    fn an_answer_older_than_a_command_keeps_the_volume_of_the_command() {
        let volume = |percent| {
            let mut channels = ChannelVolumes::default();
            channels.set(2, percent_to_volume(Percent::new(percent)));
            channels
        };
        let mut local = Local::default();
        assert!(local.answer(true, local.edits, volume(40.), false));
        assert_eq!(local.data.sink_volume, Percent::new(40.));

        let asked = local.edits;
        // What `apply` does for a step of +5.
        *local.device(true).1 = Percent::new(45.);
        local.edits += 1;
        assert!(!local.answer(true, asked, volume(40.), true));
        assert_eq!(local.data.sink_volume, Percent::new(45.));
        assert!(!local.data.sink_muted);

        assert!(local.answer(true, local.edits, volume(45.), true));
        assert!(local.data.sink_muted);
    }

    #[test]
    fn percent_and_volume_round_trip() {
        for percent in [0., 1., 33., 50., 99., 100.] {
            let percent = Percent::new(percent);
            assert_eq!(volume_to_percent(percent_to_volume(percent)), percent);
        }
        assert_eq!(percent_to_volume(Percent::new(150.)), Volume::NORMAL);
    }
}
