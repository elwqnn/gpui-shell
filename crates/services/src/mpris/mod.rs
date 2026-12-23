//! MPRIS media player service for playback state and controls.

mod dbus;

use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::path::Path;

use anyhow::Context;
use dbus::{MprisPlayerProxy, MprisRootProxy};
use futures_signals::signal::Mutable;
use futures_util::StreamExt;
use futures_util::future::join_all;
use futures_util::stream::select_all;
use tracing::{debug, info, trace};
use zbus::{Connection, fdo::DBusProxy, zvariant::OwnedValue};

use crate::Percent;
use crate::core::{MutableExt, snapshot_then_listen};
use crate::jobs::JobQueue;
use crate::lifecycle::{Lifecycle, ManagedService, RunToken};

const MPRIS_PLAYER_SERVICE_PREFIX: &str = "org.mpris.MediaPlayer2.";
const EVENT_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(200);

#[derive(Debug, Clone)]
enum MprisEvent {
    TopologyChanged,
    Metadata(String),
    Volume(String),
    Playback(String),
    Seeked(String),
}

/// Current playback state reported by MPRIS, ordered playing first.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    #[default]
    Stopped,
}

impl From<String> for PlaybackStatus {
    fn from(value: String) -> Self {
        Self::from(value.as_str())
    }
}

impl From<&str> for PlaybackStatus {
    fn from(value: &str) -> Self {
        match value {
            "Playing" => Self::Playing,
            "Paused" => Self::Paused,
            "Stopped" => Self::Stopped,
            _ => Self::Stopped,
        }
    }
}

/// Simplified MPRIS metadata for display.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MprisPlayerMetadata {
    pub artists: Option<Vec<String>>,
    pub title: Option<String>,
}

impl Display for MprisPlayerMetadata {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match (&self.artists, &self.title) {
            (None, None) => String::new(),
            (None, Some(t)) => t.clone(),
            (Some(a), None) => a.join(", "),
            (Some(a), Some(t)) => format!("{} - {}", a.join(", "), t),
        };
        write!(f, "{label}")
    }
}

impl From<HashMap<String, OwnedValue>> for MprisPlayerMetadata {
    fn from(value: HashMap<String, OwnedValue>) -> Self {
        let artists = value
            .get("xesam:artist")
            .and_then(|v| v.clone().try_into().ok());
        let title = value
            .get("xesam:title")
            .and_then(|v| v.clone().try_into().ok());

        Self { artists, title }
    }
}

fn metadata_art_url(value: &HashMap<String, OwnedValue>) -> Option<String> {
    value
        .get("mpris:artUrl")
        .and_then(|v| v.clone().try_into().ok())
        .and_then(|source: String| {
            // A path or an http(s) URL: both are things `img` can load.
            if let Some(path) = source.strip_prefix("file://") {
                Some(path.to_string())
            } else if source.starts_with('/')
                || source.starts_with("http://")
                || source.starts_with("https://")
            {
                Some(source)
            } else {
                None
            }
        })
        // The render of an SVG has no limit, and any program can be a player.
        .filter(|source| {
            let extension = Path::new(source).extension();
            !extension.is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
        })
}

fn metadata_duration_us(value: &HashMap<String, OwnedValue>) -> Option<i64> {
    value
        .get("mpris:length")
        .and_then(|v| {
            v.clone()
                .try_into()
                .ok()
                .or_else(|| v.clone().try_into().ok().map(|n: u64| n as i64))
        })
        .filter(|v: &i64| *v > 0)
}

/// Per-player data snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MprisPlayerData {
    pub service: String,
    /// The player's own display name (`Identity`), when it has one.
    pub identity: Option<String>,
    /// The desktop file of the player, without its extension (`DesktopEntry`).
    pub desktop_entry: Option<String>,
    pub metadata: Option<MprisPlayerMetadata>,
    pub art_url: Option<String>,
    pub duration_us: Option<i64>,
    pub volume: Option<Percent>,
    pub state: PlaybackStatus,
    pub can_control: bool,
    pub position: Option<PlaybackPosition>,
}

/// Where playback was when the service last asked. Players do not announce
/// position changes, so the UI extrapolates from this while playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaybackPosition {
    pub position_us: i64,
    /// Unix time in milliseconds of the reading.
    pub observed_ms: i64,
}

impl MprisPlayerData {
    /// The current playback position, extrapolated while playing and clamped
    /// to the track length.
    pub fn position_us(&self) -> Option<i64> {
        let position = self.position?;
        let mut current = position.position_us;
        if self.state == PlaybackStatus::Playing {
            let elapsed_ms = chrono::Utc::now().timestamp_millis() - position.observed_ms;
            current += elapsed_ms.max(0) * 1000;
        }
        if let Some(duration) = self.duration_us {
            current = current.min(duration);
        }
        Some(current.max(0))
    }

    /// What to call the player: its identity, else the bus name without
    /// the MPRIS prefix and instance suffix.
    pub fn name(&self) -> String {
        self.identity
            .as_deref()
            .map(str::trim)
            .filter(|identity| !identity.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| player_name(&self.service))
    }
}

/// `org.mpris.MediaPlayer2.brave.instance_2620` reads as `Brave`.
fn player_name(service: &str) -> String {
    let short = service
        .strip_prefix(MPRIS_PLAYER_SERVICE_PREFIX)
        .unwrap_or(service)
        .split('.')
        .next()
        .unwrap_or(service);
    let mut chars = short.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Player".to_string(),
    }
}

/// Complete MPRIS service state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MprisData {
    pub players: Vec<MprisPlayerData>,
    /// Stays when its player leaves the bus.
    pub last: Option<LastPlayer>,
}

/// The last track that played, else the first one that a player announced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastPlayer {
    pub title: String,
    pub desktop_entry: Option<String>,
}

impl MprisData {
    /// A player often clears its title before it leaves, so an empty title
    /// keeps the last one. So does a player that only waits beside it.
    fn remember(&mut self) {
        let last = self
            .players
            .iter()
            .filter_map(|player| {
                let title = player.metadata.as_ref()?.title.as_deref()?.trim();
                (!title.is_empty()).then_some((player, title))
            })
            .min_by_key(|(player, _)| player.state);
        if let Some((player, title)) = last
            && (player.state == PlaybackStatus::Playing || self.last.is_none())
        {
            self.last = Some(LastPlayer {
                title: title.to_string(),
                desktop_entry: player.desktop_entry.clone(),
            });
        }
    }
}

/// Commands for controlling a specific MPRIS player.
#[derive(Debug, Clone)]
pub struct MprisCommand {
    pub service_name: String,
    pub command: PlayerCommand,
}

/// Player control command.
#[derive(Debug, Clone, Copy)]
pub enum PlayerCommand {
    Prev,
    PlayPause,
    Next,
    Volume(Percent),
}

/// Reactive MPRIS subscriber.
#[derive(Debug, Clone)]
pub struct MprisSubscriber {
    core: crate::ServiceCore<MprisData, MprisCommand>,
}

impl std::ops::Deref for MprisSubscriber {
    type Target = crate::ServiceCore<MprisData, MprisCommand>;

    fn deref(&self) -> &Self::Target {
        &self.core
    }
}

impl Default for MprisSubscriber {
    fn default() -> Self {
        Self {
            core: crate::ServiceCore::with_jobs(
                // A volume drag only needs its last value per player.
                JobQueue::new("MPRIS").coalesce(|older, newer| {
                    older.service_name == newer.service_name
                        && matches!(older.command, PlayerCommand::Volume(_))
                        && matches!(newer.command, PlayerCommand::Volume(_))
                }),
            ),
        }
    }
}

impl MprisSubscriber {
    /// Create a new MPRIS subscriber. Monitoring starts with
    /// [`ManagedService::start`].
    pub fn new() -> Self {
        Self::default()
    }

    /// The listener picks up the resulting property changes, so there is
    /// no refetch here racing it with an older snapshot.
    async fn execute(command: MprisCommand) -> anyhow::Result<()> {
        let conn = crate::bus::session().await?;
        let proxy = MprisPlayerProxy::builder(&conn)
            .destination(command.service_name.as_str())?
            .build()
            .await?;

        match command.command {
            PlayerCommand::Prev => {
                proxy.previous().await?;
            }
            PlayerCommand::PlayPause => {
                proxy.play_pause().await?;
            }
            PlayerCommand::Next => {
                proxy.next().await?;
            }
            PlayerCommand::Volume(v) => {
                proxy.set_volume(v.ratio()).await?;
            }
        }

        Ok(())
    }
}

impl ManagedService for MprisSubscriber {
    fn name(&self) -> &'static str {
        "MPRIS"
    }

    fn lifecycle(&self) -> &Lifecycle {
        &self.lifecycle
    }

    fn memory_bytes(&self) -> usize {
        crate::memory::memory_bytes(&self.data)
    }

    fn start(&self) {
        let data = self.data.clone();
        self.begin((), |(), command, _| Self::execute(command))
            .supervise(self.name(), move |token| run(data.clone(), token));
    }
}

crate::memory::heap_size!(PlaybackStatus, PlaybackPosition);
crate::memory::heap_size!(MprisPlayerMetadata { artists, title });
crate::memory::heap_size!(MprisPlayerData {
    service,
    identity,
    desktop_entry,
    metadata,
    art_url
});
crate::memory::heap_size!(LastPlayer {
    title,
    desktop_entry
});
crate::memory::heap_size!(MprisData { players, last });

/// The MPRIS wire volume (0-1), read once into a [`Percent`].
async fn read_volume(proxy: &MprisPlayerProxy<'_>) -> Option<Percent> {
    proxy.volume().await.ok().map(Percent::from_ratio)
}

/// Write one player's fields, notifying only on a real change.
fn update_player(data: &Mutable<MprisData>, service: &str, f: impl FnOnce(&mut MprisPlayerData)) {
    data.update_if_changed(|data| {
        if let Some(player) = data.players.iter_mut().find(|p| p.service == service) {
            f(player);
            data.remember();
        }
    });
}

/// Fetch current MPRIS data from all available players.
async fn fetch_mpris_data(
    conn: &Connection,
    last: Option<LastPlayer>,
) -> anyhow::Result<MprisData> {
    let dbus = DBusProxy::new(conn).await?;
    let names: Vec<String> = dbus
        .list_names()
        .await?
        .iter()
        .filter(|name| name.as_str().starts_with(MPRIS_PLAYER_SERVICE_PREFIX))
        .map(|name| name.to_string())
        .collect();

    let players = join_all(names.iter().map(|name| async move {
        let proxy = match MprisPlayerProxy::builder(conn).destination(name.as_str()) {
            Ok(builder) => match builder.build().await {
                Ok(proxy) => proxy,
                Err(_) => return None,
            },
            Err(_) => return None,
        };

        let (identity, desktop_entry) =
            match MprisRootProxy::builder(conn).destination(name.as_str()) {
                Ok(builder) => match builder.build().await {
                    Ok(root) => (root.identity().await.ok(), root.desktop_entry().await.ok()),
                    Err(_) => (None, None),
                },
                Err(_) => (None, None),
            };
        let metadata_raw = proxy.metadata().await.ok();
        let metadata = metadata_raw.clone().map(MprisPlayerMetadata::from);
        let art_url = metadata_raw.as_ref().and_then(metadata_art_url);
        let duration_us = metadata_raw.as_ref().and_then(metadata_duration_us);
        let volume = read_volume(&proxy).await;
        let state = proxy
            .playback_status()
            .await
            .map(PlaybackStatus::from)
            .unwrap_or_default();
        let can_control = proxy.can_control().await.unwrap_or(false);
        let position = read_position(&proxy).await;

        Some(MprisPlayerData {
            service: name.clone(),
            identity,
            desktop_entry,
            metadata,
            art_url,
            duration_us,
            volume,
            state,
            can_control,
            position,
        })
    }))
    .await
    .into_iter()
    .flatten()
    .collect();

    let mut data = MprisData { players, last };
    data.remember();
    Ok(data)
}

/// Only meaningful alongside a track; a stopped player reports nothing.
async fn read_position(proxy: &MprisPlayerProxy<'_>) -> Option<PlaybackPosition> {
    let position_us = proxy.position().await.ok()?;
    Some(PlaybackPosition {
        position_us,
        observed_ms: chrono::Utc::now().timestamp_millis(),
    })
}

/// One attempt: connect, snapshot, then follow players; a player that comes
/// or goes rebuilds both.
async fn run(data: Mutable<MprisData>, token: RunToken) -> anyhow::Result<()> {
    let conn = crate::bus::session()
        .await
        .context("connecting to the session bus")?;
    info!("MPRIS subscriber started");
    let (data, conn) = (&data, &conn);
    let following = snapshot_then_listen(
        data,
        &token,
        || async move {
            let last = data.lock_ref().last.clone();
            fetch_mpris_data(conn, last)
                .await
                .context("fetching MPRIS players")
        },
        || listen(data, conn),
    );
    // The property streams of a player never end, not even with their connection.
    tokio::select! {
        result = following => result,
        _ = conn.closed() => anyhow::bail!("the session bus connection closed"),
    }
}

/// Follow the current players until one comes or goes (`Ok`) or the bus
/// goes (`Err`).
async fn listen(data: &Mutable<MprisData>, conn: &Connection) -> anyhow::Result<()> {
    let services: Vec<String> = data
        .lock_ref()
        .players
        .iter()
        .map(|p| p.service.clone())
        .collect();

    let dbus = DBusProxy::new(conn).await?;
    let mut streams = vec![
        dbus.receive_name_owner_changed()
            .await?
            .filter_map(|signal| async move {
                let args = signal.args().ok()?;
                args.name
                    .as_str()
                    .starts_with(MPRIS_PLAYER_SERVICE_PREFIX)
                    .then_some(MprisEvent::TopologyChanged)
            })
            .boxed(),
    ];

    let mut proxies = HashMap::new();
    for service in &services {
        let proxy = match MprisPlayerProxy::builder(conn).destination(service.as_str()) {
            Ok(builder) => match builder.build().await {
                Ok(proxy) => proxy,
                Err(err) => {
                    debug!("Failed to build MPRIS proxy for {}: {}", service, err);
                    continue;
                }
            },
            Err(err) => {
                debug!("Invalid MPRIS destination {}: {}", service, err);
                continue;
            }
        };

        let name = service.clone();
        streams.push(
            proxy
                .receive_metadata_changed()
                .await
                .map(move |_| MprisEvent::Metadata(name.clone()))
                .boxed(),
        );
        let name = service.clone();
        streams.push(
            proxy
                .receive_volume_changed()
                .await
                .map(move |_| MprisEvent::Volume(name.clone()))
                .boxed(),
        );
        let name = service.clone();
        streams.push(
            proxy
                .receive_playback_status_changed()
                .await
                .map(move |_| MprisEvent::Playback(name.clone()))
                .boxed(),
        );
        let name = service.clone();
        streams.push(
            proxy
                .receive_seeked()
                .await?
                .map(move |_| MprisEvent::Seeked(name.clone()))
                .boxed(),
        );

        proxies.insert(service.clone(), proxy);
    }

    let mut events = select_all(streams);
    loop {
        let Some(first) = events.next().await else {
            anyhow::bail!("MPRIS event stream ended");
        };

        let batch = crate::debounce(first, &mut events, EVENT_DEBOUNCE).await;

        let mut metadata_services = HashSet::new();
        let mut volume_services = HashSet::new();
        let mut playback_services = HashSet::new();
        let mut position_services = HashSet::new();

        for event in batch {
            match event {
                MprisEvent::TopologyChanged => {
                    debug!("MPRIS topology changed, rebuilding player snapshot/streams");
                    return Ok(());
                }
                MprisEvent::Metadata(service) => {
                    trace!("MPRIS metadata changed: {}", service);
                    metadata_services.insert(service);
                }
                MprisEvent::Volume(service) => {
                    trace!("MPRIS volume changed: {}", service);
                    volume_services.insert(service);
                }
                MprisEvent::Playback(service) => {
                    trace!("MPRIS playback changed: {}", service);
                    playback_services.insert(service);
                }
                MprisEvent::Seeked(service) => {
                    trace!("MPRIS seeked: {}", service);
                    position_services.insert(service);
                }
            }
        }

        // A new track or a play/pause moves the position too.
        position_services.extend(metadata_services.iter().cloned());
        position_services.extend(playback_services.iter().cloned());

        for service in metadata_services {
            let Some(proxy) = proxies.get(service.as_str()) else {
                continue;
            };
            let Ok(raw) = proxy.metadata().await else {
                continue;
            };
            update_player(data, &service, |player| {
                player.art_url = metadata_art_url(&raw);
                player.duration_us = metadata_duration_us(&raw);
                player.metadata = Some(MprisPlayerMetadata::from(raw));
            });
        }

        for service in volume_services {
            let Some(proxy) = proxies.get(service.as_str()) else {
                continue;
            };
            if let Some(volume) = read_volume(proxy).await {
                update_player(data, &service, |player| player.volume = Some(volume));
            }
        }

        for service in playback_services {
            let Some(proxy) = proxies.get(service.as_str()) else {
                continue;
            };
            let Ok(raw_status) = proxy.playback_status().await else {
                continue;
            };
            let state = PlaybackStatus::from(raw_status);
            update_player(data, &service, |player| player.state = state);
        }

        for service in position_services {
            let Some(proxy) = proxies.get(service.as_str()) else {
                continue;
            };
            let position = read_position(proxy).await;
            update_player(data, &service, |player| player.position = position);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_names_drop_the_bus_prefix_and_instance() {
        assert_eq!(player_name("org.mpris.MediaPlayer2.spotify"), "Spotify");
        assert_eq!(
            player_name("org.mpris.MediaPlayer2.brave.instance_2620"),
            "Brave"
        );
        assert_eq!(player_name("mpv"), "Mpv");
    }

    #[test]
    fn a_cover_is_not_an_svg() {
        let cover = |url: &str| {
            let url = OwnedValue::try_from(zbus::zvariant::Value::from(url)).unwrap();
            metadata_art_url(&HashMap::from([("mpris:artUrl".to_string(), url)]))
        };
        assert_eq!(cover("file:///tmp/a.png").as_deref(), Some("/tmp/a.png"));
        for svg in ["file:///tmp/a.svg", "/tmp/a.SVG", "file://~/a.svg"] {
            assert_eq!(cover(svg), None, "{svg}");
        }
    }

    #[test]
    fn the_last_track_outlives_its_player() {
        let titled = |title: &str| {
            Some(MprisPlayerMetadata {
                title: Some(title.into()),
                artists: None,
            })
        };
        let mut data = MprisData {
            players: vec![
                MprisPlayerData {
                    metadata: titled("Paused"),
                    state: PlaybackStatus::Paused,
                    ..Default::default()
                },
                MprisPlayerData {
                    metadata: titled("Contact"),
                    desktop_entry: Some("music".into()),
                    state: PlaybackStatus::Playing,
                    ..Default::default()
                },
            ],
            last: None,
        };
        data.remember();
        let last = data.last.clone();
        assert_eq!(last.as_ref().unwrap().title, "Contact");
        assert_eq!(
            last.as_ref().unwrap().desktop_entry.as_deref(),
            Some("music")
        );

        data.players = vec![MprisPlayerData {
            metadata: titled(" "),
            ..Default::default()
        }];
        data.remember();
        data.players = vec![MprisPlayerData {
            metadata: titled("Paused"),
            state: PlaybackStatus::Paused,
            ..Default::default()
        }];
        data.remember();
        data.players.clear();
        data.remember();
        assert_eq!(data.last, last);
    }

    #[test]
    fn identity_wins_over_the_bus_name() {
        let player = MprisPlayerData {
            service: "org.mpris.MediaPlayer2.brave.instance_2620".into(),
            identity: Some("Brave".into()),
            ..Default::default()
        };
        assert_eq!(player.name(), "Brave");
        let player = MprisPlayerData {
            identity: Some("  ".into()),
            ..player
        };
        assert_eq!(player.name(), "Brave");
    }
}
