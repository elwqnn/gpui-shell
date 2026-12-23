//! Now playing: the bar widget, its panel and the launcher read one view.

use gpui::SharedString;
use services::{MprisData, MprisPlayerData, Percent, PlaybackStatus};
use ui::{IconName, Level, format};

use super::Status;
use super::identity::{self, Kind};

/// Volume change per press, in percent.
const VOLUME_STEP: f64 = 5.0;

impl Status for PlaybackStatus {
    fn label(&self) -> SharedString {
        match self {
            Self::Playing => "Playing",
            Self::Paused => "Paused",
            Self::Stopped => "Stopped",
        }
        .into()
    }

    fn icon(&self) -> IconName {
        match self {
            Self::Playing => IconName::Play,
            Self::Paused => IconName::Pause,
            Self::Stopped => IconName::Stop,
        }
    }

    fn level(&self) -> Level {
        match self {
            Self::Playing => Level::Success,
            Self::Paused => Level::Accent,
            Self::Stopped => Level::Muted,
        }
    }
}

pub struct NowPlaying<'a> {
    pub player: &'a MprisPlayerData,
    /// `None` when the player reports no title.
    pub title: Option<String>,
    pub artist: Option<String>,
}

impl<'a> NowPlaying<'a> {
    pub fn new(player: &'a MprisPlayerData) -> Self {
        let metadata = player.metadata.as_ref();
        Self {
            player,
            title: metadata
                .and_then(|m| m.title.clone())
                .filter(|title| !title.is_empty()),
            artist: metadata
                .and_then(|m| m.artists.as_ref())
                .map(|artists| artists.join(", "))
                .filter(|artist| !artist.is_empty()),
        }
    }

    /// The playing player, else the first.
    pub fn primary(data: &'a MprisData) -> Option<Self> {
        data.players
            .iter()
            .find(|p| p.state == PlaybackStatus::Playing)
            .or_else(|| data.players.first())
            .map(Self::new)
    }

    /// The title, or the player's name when it reports none.
    pub fn heading(&self) -> String {
        self.title.clone().unwrap_or_else(|| self.player.name())
    }

    /// The share that has played, the position and the length; `None` for a
    /// track with no length.
    pub fn progress(&self) -> Option<(f32, SharedString, SharedString)> {
        let (position, duration) = (self.player.position_us()?, self.player.duration_us?);
        (duration > 0).then(|| {
            (
                position as f32 / duration as f32,
                format::track_time(position).into(),
                format::track_time(duration).into(),
            )
        })
    }

    pub fn playing(&self) -> bool {
        self.player.state == PlaybackStatus::Playing
    }

    pub fn icon(&self) -> IconName {
        identity::icon(&[Kind::App], &[&self.player.name()], IconName::Music)
    }

    /// The play-pause action: its title and icon.
    pub fn toggle(&self) -> (&'static str, IconName) {
        if self.playing() {
            ("Pause", IconName::Pause)
        } else {
            ("Play", IconName::Play)
        }
    }

    /// The volume one step up or down, clamped.
    pub fn volume(&self, up: bool) -> Percent {
        let step = if up { VOLUME_STEP } else { -VOLUME_STEP };
        self.player.volume.unwrap_or_default().step(step)
    }

    /// The state words for the media panel; none while playing.
    pub fn status(&self) -> Option<SharedString> {
        (!self.playing()).then(|| self.player.state.label())
    }
}
