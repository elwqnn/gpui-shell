pub mod config;

use std::rc::Rc;

use gpui::{App, Context, SharedString};
use services::{
    MprisCommand, MprisData, MprisPlayerData, MprisSubscriber, PlaybackStatus, PlayerCommand,
};
use ui::patterns::MediaControls;
use ui::{ChipStyle, Color, IconName, format_track_time, image_source};

use self::config::MprisConfig;
use crate::bar::modules::mpris::tick_while_playing;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Fact, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows,
};
use crate::launcher::page::{LauncherPage, ModuleDescriptor, ModuleMeta};
use crate::state::{AppState, watch};

const GLYPH: IconName = IconName::GlyphCapsule;
/// Volume change per keypress, in percent.
const VOLUME_STEP: f64 = 5.0;

pub fn descriptor(config: &MprisConfig) -> ModuleDescriptor {
    ModuleDescriptor::new(
        ModuleMeta {
            id: "mpris",
            prefix: config.prefix.clone().into(),
            aliases: config.aliases.clone(),
            name: "Media",
            icon: GLYPH,
            description: "Play, pause and skip in any media player",
        },
        MprisModule::new,
    )
    .preview(preview)
}

fn preview(meta: &ModuleMeta, cx: &App) -> Inspector {
    let players = AppState::mpris(cx).get().players;
    let inspector = meta.inspector().fact("Players", players.len().to_string());
    let playing = players
        .iter()
        .find(|player| player.state == PlaybackStatus::Playing);
    let Some(player) = playing.or(players.first()) else {
        return inspector;
    };
    let (status, color) = status_display(player.state);
    inspector
        .hero(hero(player, None))
        .fact("Player", player.name())
        .facts([Fact::new("Status", status).dot(color)])
}

fn hero(player: &MprisPlayerData, controls: Option<MediaControls>) -> Hero {
    let (title, artists) = track(player);
    let progress = match (player.position_us(), player.duration_us) {
        (Some(position), Some(duration)) if duration > 0 => Some((
            position as f32 / duration as f32,
            SharedString::from(format_track_time(position)),
            SharedString::from(format_track_time(duration)),
        )),
        _ => None,
    };
    let cover = match &player.art_url {
        Some(art) => Lead::Image(image_source(art)),
        None => Lead::Icon(player_icon(&player.name()).into()),
    };
    Hero::Media {
        cover,
        title: title.unwrap_or_else(|| "No track".into()).into(),
        subtitle: artists.unwrap_or_default().into(),
        progress,
        playing: player.state == PlaybackStatus::Playing,
        controls,
    }
}

pub struct MprisModule {
    subscriber: MprisSubscriber,
    data: MprisData,
}

impl MprisModule {
    fn new(cx: &mut Context<Self>) -> Self {
        let subscriber = AppState::mpris(cx).clone();
        let data = subscriber.get();
        watch(cx, subscriber.subscribe(), |this, data, cx| {
            this.data = data;
            cx.notify();
        });
        tick_while_playing(cx, |this| &this.data);
        Self { subscriber, data }
    }

    fn dispatch(&self, player: &MprisPlayerData, command: PlayerCommand) -> impl Fn() + 'static {
        let subscriber = self.subscriber.clone();
        let service_name = player.service.clone();
        move || {
            subscriber.dispatch(MprisCommand {
                service_name: service_name.clone(),
                command,
            })
        }
    }

    /// An action that sends `command` to `player` and keeps the launcher
    /// open; the listener redraws once the player reports back.
    fn control(
        &self,
        player: &MprisPlayerData,
        command: PlayerCommand,
        title: &'static str,
        icon: IconName,
    ) -> Action {
        let send = self.dispatch(player, command);
        Action::new(title, move |_, _| {
            send();
            Outcome::Stay
        })
        .icon(icon)
    }

    fn actions(&self, player: &MprisPlayerData) -> ActionPanel {
        let mut actions = ActionPanel::new();
        if player.can_control {
            let (title, icon) = play_pause(player.state);
            actions = actions
                .action(self.control(player, PlayerCommand::PlayPause, title, icon))
                .action(
                    self.control(
                        player,
                        PlayerCommand::Next,
                        "Next Track",
                        IconName::SkipForward,
                    )
                    .shortcut("alt-right"),
                )
                .action(
                    self.control(
                        player,
                        PlayerCommand::Prev,
                        "Previous Track",
                        IconName::SkipBack,
                    )
                    .shortcut("alt-left"),
                );
            if let Some(volume) = player.volume {
                let up = (volume + VOLUME_STEP).min(100.0);
                let down = (volume - VOLUME_STEP).max(0.0);
                actions = actions.section(
                    "Volume",
                    [
                        self.control(
                            player,
                            PlayerCommand::Volume(up),
                            "Volume Up",
                            IconName::Volume,
                        )
                        .shortcut("alt-up"),
                        self.control(
                            player,
                            PlayerCommand::Volume(down),
                            "Volume Down",
                            IconName::VolumeLow,
                        )
                        .shortcut("alt-down"),
                    ],
                );
            }
        }
        if let Some(track) = track_label(player) {
            actions = actions.action(
                Action::copy(track)
                    .title("Copy Track")
                    .shortcut("ctrl-shift-c"),
            );
        }
        actions
    }

    fn inspector(&self, player: &MprisPlayerData, actions: &ActionPanel) -> Inspector {
        let name = player.name();
        let (title, artists) = track(player);
        let (status, color) = status_display(player.state);
        let subtitle = artists.unwrap_or_default();
        let controls = player.can_control.then(|| {
            let (previous, toggle, next) = (
                self.dispatch(player, PlayerCommand::Prev),
                self.dispatch(player, PlayerCommand::PlayPause),
                self.dispatch(player, PlayerCommand::Next),
            );
            MediaControls {
                previous: Rc::new(move |_, _| previous()),
                toggle: Rc::new(move |_, _| toggle()),
                next: Rc::new(move |_, _| next()),
            }
        });
        let hero = hero(player, controls);
        let progress = match &hero {
            Hero::Media { progress, .. } => progress.clone(),
            _ => None,
        };
        let mut inspector = Inspector::new(title.clone().unwrap_or_else(|| name.clone()))
            .hero(hero)
            .fact("Player", name.clone())
            .facts([Fact::new("Status", status).dot(color)]);
        if !subtitle.is_empty() {
            inspector = inspector.subtitle(subtitle);
        }
        if let Some((_, elapsed, length)) = progress {
            inspector = inspector.fact("Position", format!("{elapsed} / {length}"));
        }
        if let Some(volume) = player.volume {
            inspector = inspector.fact("Volume", ui::format_percent(volume.clamp(0.0, 100.0)));
        }
        if title.is_none() {
            inspector = inspector.tag("idle", ChipStyle::Default);
        }
        if !actions.is_empty() {
            inspector = inspector.related(action_rows(actions));
        }
        inspector
    }

    fn item(&self, player: &MprisPlayerData) -> Item {
        let name = player.name();
        let (title, artists) = track(player);
        let (status, color) = status_display(player.state);
        let actions = self.actions(player);
        let mut item = Item::new(player.service.clone(), name.clone())
            .icon(Lead::Icon(player_icon(&name).into()))
            .keywords(format!(
                "{} {status} {}",
                title.clone().unwrap_or_default(),
                artists.unwrap_or_default()
            ))
            .meta(Meta::text(status.to_lowercase()).dot(color))
            .inspector(self.inspector(player, &actions))
            .actions(actions);
        if let Some(title) = title {
            item = item.subtitle(title);
        }
        item
    }
}

impl LauncherPage for MprisModule {
    fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
        List::new()
            .placeholder("Filter players…")
            .unit("player")
            .empty(
                EmptyView::new("No media players")
                    .description("Nothing on the session bus speaks MPRIS"),
            )
            .section(
                Section::new("Players")
                    .items(self.data.players.iter().map(|player| self.item(player))),
            )
    }
}

fn track(player: &MprisPlayerData) -> (Option<String>, Option<String>) {
    let Some(meta) = &player.metadata else {
        return (None, None);
    };
    let title = meta.title.clone().filter(|title| !title.is_empty());
    let artists = meta
        .artists
        .as_ref()
        .filter(|artists| !artists.is_empty())
        .map(|artists| artists.join(", "));
    (title, artists)
}

/// `Artist - Title` as the service formats it, or nothing when the player
/// reports no track.
fn track_label(player: &MprisPlayerData) -> Option<String> {
    player
        .metadata
        .as_ref()
        .map(ToString::to_string)
        .filter(|label| !label.is_empty())
}

fn play_pause(state: PlaybackStatus) -> (&'static str, IconName) {
    match state {
        PlaybackStatus::Playing => ("Pause", IconName::Pause),
        _ => ("Play", IconName::Play),
    }
}

fn status_display(state: PlaybackStatus) -> (&'static str, Color) {
    match state {
        PlaybackStatus::Playing => ("Playing", Color::Success),
        PlaybackStatus::Paused => ("Paused", Color::Accent),
        PlaybackStatus::Stopped => ("Stopped", Color::Disabled),
    }
}

fn player_icon(name: &str) -> IconName {
    match name.to_lowercase().as_str() {
        "spotify" => IconName::Spotify,
        "firefox" => IconName::Firefox,
        "brave" | "chrome" | "chromium" => IconName::Chrome,
        _ => IconName::Music,
    }
}
