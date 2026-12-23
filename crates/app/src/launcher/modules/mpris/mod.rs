use gpui::{App, AppContext, Context, SharedString};
use services::{MprisCommand, MprisData, MprisPlayerData, MprisSubscriber, PlayerCommand};
use ui::Handler;
use ui::patterns::MediaControls;
use ui::{IconName, Level, format, image_source};

use crate::bar::modules::mpris::tick_while_playing;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Hero, Inspector, Item, Lead, List, Meta, Section, action_rows,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, ModuleMeta, Page};
use crate::state::{AppState, Command, Watched};
use crate::status::Status;
use crate::status::media::NowPlaying;

const GLYPH: IconName = IconName::GlyphCapsule;

impl Module for MprisModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "mpris",
        name: "Media",
        icon: GLYPH,
        description: "Play, pause and skip in any media player",
        prefix: ";media",
        aliases: &[";m"],
        fallback: false,
        search: None,
        build: |_, cx| Page::new(cx.new(MprisModule::new)),
        preview: Some(preview),
        keys: |c| c.mpris.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.mpris, |c| &mut c.mpris),
    };
}

fn preview(meta: &ModuleMeta, cx: &App) -> Inspector {
    let data = AppState::mpris(cx).get();
    let inspector = meta
        .inspector()
        .fact("Players", data.players.len().to_string());
    let Some(now) = NowPlaying::primary(&data) else {
        return inspector;
    };
    inspector
        .hero(hero(&now, None))
        .fact("Player", now.player.name())
        .facts([now.player.state.fact()])
}

fn hero(now: &NowPlaying, controls: Option<MediaControls>) -> Hero {
    let player = now.player;
    let progress = match (player.position_us(), player.duration_us) {
        (Some(position), Some(duration)) if duration > 0 => Some((
            position as f32 / duration as f32,
            SharedString::from(format::track_time(position)),
            SharedString::from(format::track_time(duration)),
        )),
        _ => None,
    };
    let cover = match &player.art_url {
        Some(art) => Lead::Image(image_source(art)),
        None => Lead::Icon(now.icon().into()),
    };
    Hero::Media {
        cover,
        title: now.heading().into(),
        subtitle: now.artist.clone().unwrap_or_default().into(),
        progress,
        playing: now.playing(),
        controls,
    }
}

pub struct MprisModule {
    subscriber: MprisSubscriber,
    data: Watched<MprisData>,
}

impl MprisModule {
    fn new(cx: &mut Context<Self>) -> Self {
        tick_while_playing(cx, |this| &this.data);
        Self {
            subscriber: AppState::mpris(cx).clone(),
            data: Watched::new(cx, AppState::mpris, |this| &mut this.data),
        }
    }

    fn command(&self, player: &MprisPlayerData, command: PlayerCommand) -> Handler {
        self.subscriber.command(MprisCommand {
            service_name: player.service.clone(),
            command,
        })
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
        let send = self.command(player, command);
        Action::new(title, move |window, cx| {
            send(window, cx);
            Outcome::Stay
        })
        .icon(icon)
    }

    fn actions(&self, now: &NowPlaying) -> ActionPanel {
        let player = now.player;
        let mut actions = ActionPanel::new();
        if player.can_control {
            let (title, icon) = now.toggle();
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
            if player.volume.is_some() {
                let (up, down) = (now.volume(true), now.volume(false));
                actions = actions.section(
                    "Volume",
                    [
                        self.control(
                            player,
                            PlayerCommand::Volume(up),
                            "Volume Up",
                            IconName::Volume,
                        )
                        .shortcut("alt-up")
                        .repeats(),
                        self.control(
                            player,
                            PlayerCommand::Volume(down),
                            "Volume Down",
                            IconName::VolumeLow,
                        )
                        .shortcut("alt-down")
                        .repeats(),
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

    fn inspector(&self, now: &NowPlaying, actions: &ActionPanel) -> Inspector {
        let player = now.player;
        let name = player.name();
        let controls = player.can_control.then(|| MediaControls {
            previous: self.command(player, PlayerCommand::Prev),
            toggle: self.command(player, PlayerCommand::PlayPause),
            next: self.command(player, PlayerCommand::Next),
        });
        let hero = hero(now, controls);
        let progress = match &hero {
            Hero::Media { progress, .. } => progress.clone(),
            _ => None,
        };
        let mut inspector = Inspector::new(now.heading())
            .hero(hero)
            .fact("Player", name)
            .facts([now.player.state.fact()]);
        if let Some(artist) = now.artist.clone() {
            inspector = inspector.subtitle(artist);
        }
        if let Some((_, elapsed, length)) = progress {
            inspector = inspector.fact("Position", format!("{elapsed} / {length}"));
        }
        if let Some(volume) = player.volume {
            inspector = inspector.fact("Volume", ui::format::percent(volume.get()));
        }
        if now.title.is_none() {
            inspector = inspector.tag("idle", Level::Muted);
        }
        if !actions.is_empty() {
            inspector = inspector.related(action_rows(actions));
        }
        inspector
    }

    fn item(&self, player: &MprisPlayerData) -> Item {
        let now = NowPlaying::new(player);
        let state = player.state;
        let actions = self.actions(&now);
        let mut item = Item::new(player.service.clone(), player.name())
            .icon(Lead::Icon(now.icon().into()))
            .keywords(format!(
                "{} {} {}",
                now.title.clone().unwrap_or_default(),
                state.label(),
                now.artist.clone().unwrap_or_default()
            ))
            // Lowercase like the other row metas; `Status::meta` keeps the label's case.
            .meta(Meta::text(state.label().to_lowercase()).dot(state.level()))
            .inspector(self.inspector(&now, &actions))
            .actions(actions);
        if let Some(title) = now.title {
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
                EmptyView::new("Nothing is playing")
                    .description("Start a song or a video, and its player shows here"),
            )
            .section(
                Section::new("Players")
                    .items(self.data.players.iter().map(|player| self.item(player))),
            )
    }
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
