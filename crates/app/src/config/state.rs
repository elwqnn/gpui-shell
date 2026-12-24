//! Values the shell persists on its own, kept out of `config.toml`.
//!
//! `config.toml` is hand-written, so the shell never serializes over it: a
//! dock pin toggled from the UI or a service mode set from `;svc` lands in
//! `state.toml` instead. The config editor is the one exception, and it edits
//! `config.toml` one key at a time through `toml_edit` (see `store`), so a
//! file that does not parse is never written and nothing else in it moves.
//!
//! Each field here overrides its `config.toml` counterpart rather than
//! replacing it, so a hand-written value stays live until the UI overrides it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context as _;
use gpui::{App, AppContext, Global};
use serde::{Deserialize, Serialize};
use services::{Latest, ServiceMode};
use toml_edit::DocumentMut;

use super::persistence::{config_dir, parse_toml, write_atomic};
use super::{ActiveConfig, ConfigSignals};

/// State written by the shell itself.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Overrides `dock.pinned`. Stays `None` until something is pinned from
    /// the UI, so a hand-written list keeps working until then.
    pinned: Option<Vec<String>>,
    keep_awake: bool,
    /// Overrides `[services]`, per service.
    services: BTreeMap<String, ServiceMode>,
    launches: Launches,
    emojis: Emojis,
    /// `state.toml` did not parse: a save would overwrite what it holds.
    #[serde(skip)]
    read_only: bool,
}

/// `app` is the desktop file id; `at` is in seconds since the epoch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Launch {
    pub app: String,
    pub at: u64,
}

impl Launch {
    pub fn time(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(self.at)
    }

    /// Older entries hold the full path of the desktop file.
    pub fn id(&self) -> &str {
        services::applications::desktop_id(&self.app)
    }
}

const LAUNCHES: usize = 30;
const EMOJIS: usize = 16;

type Launches = services::Recent<Launch, LAUNCHES>;
type Emojis = services::Recent<String, EMOJIS>;

impl Global for State {}

/// Saves run on the background executor, one at a time, and only the newest
/// writes: an older one finishing late must not land.
static SAVES: LazyLock<Latest> = LazyLock::new(Latest::new);
static WRITING: Mutex<()> = Mutex::new(());

impl State {
    /// Load `state.toml` into the global. A broken one is not worth a fuss:
    /// the config values it overrides still apply.
    pub(super) fn init(cx: &mut App) {
        let state = load().unwrap_or_else(|err| {
            tracing::warn!(
                "Failed to load state, using config values and keeping changes in memory \
                 until restart: {err:#}"
            );
            State {
                read_only: true,
                ..State::default()
            }
        });
        cx.set_global(state);
    }

    /// Pinned dock entries: what the UI last saved, else what `config.toml`
    /// declares.
    pub fn pinned(cx: &App) -> &[String] {
        cx.global::<Self>()
            .pinned
            .as_deref()
            .unwrap_or(&cx.config().dock.pinned)
    }

    /// Replace the pinned list and persist it.
    pub fn set_pinned(pinned: Vec<String>, cx: &mut App) {
        cx.global_mut::<Self>().pinned = Some(pinned);
        Self::save(cx);
        ConfigSignals::publish(cx);
    }

    /// Startup mode for a service: what the UI last saved, else what
    /// `config.toml` declares, else eager.
    pub fn service_mode(name: &str, cx: &App) -> ServiceMode {
        resolve_mode(&cx.global::<Self>().services, &cx.config().services, name)
    }

    /// Set a service's startup mode and persist it.
    pub fn set_service_mode(name: &str, mode: ServiceMode, cx: &mut App) {
        cx.global_mut::<Self>()
            .services
            .insert(name.to_lowercase(), mode);
        Self::save(cx);
        ConfigSignals::publish(cx);
    }

    pub fn keep_awake(cx: &App) -> bool {
        cx.global::<Self>().keep_awake
    }

    pub fn set_keep_awake(on: bool, cx: &mut App) {
        if Self::keep_awake(cx) != on {
            cx.global_mut::<Self>().keep_awake = on;
            Self::save(cx);
        }
    }

    pub fn launches(cx: &App) -> &[Launch] {
        &cx.global::<Self>().launches
    }

    pub fn record_launch(app: &str, cx: &mut App) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        push_launch(&mut cx.global_mut::<Self>().launches, app, at);
        Self::save(cx);
    }

    pub fn emojis(cx: &App) -> &[String] {
        &cx.global::<Self>().emojis
    }

    pub fn record_emoji(emoji: &str, cx: &mut App) {
        push_emoji(&mut cx.global_mut::<Self>().emojis, emoji);
        Self::save(cx);
    }

    fn save(cx: &App) {
        let state = cx.global::<Self>().clone();
        if state.read_only {
            return;
        }
        let ticket = SAVES.begin();
        cx.background_spawn(async move {
            let Ok(_writing) = WRITING.lock() else {
                return;
            };
            if !SAVES.is_current(ticket) {
                return;
            }
            if let Err(err) = state_path().and_then(|path| write_state(&path, &state)) {
                tracing::warn!("Failed to persist state: {err:#}");
            }
        })
        .detach();
    }
}

/// Service names are keyed lowercased in both maps.
fn resolve_mode(
    state: &BTreeMap<String, ServiceMode>,
    config: &BTreeMap<String, ServiceMode>,
    name: &str,
) -> ServiceMode {
    let name = name.to_lowercase();
    state
        .get(&name)
        .or_else(|| config.get(&name))
        .copied()
        .unwrap_or_default()
}

fn push_launch(launches: &mut Launches, app: &str, at: u64) {
    let app = services::applications::desktop_id(app).to_string();
    launches.push_by(Launch { app, at }, |old, new| old.id() == new.id());
}

fn push_emoji(emojis: &mut Emojis, emoji: &str) {
    emojis.push_by(emoji.to_string(), |old, new| old == new);
}

pub(super) fn state_path() -> anyhow::Result<PathBuf> {
    Ok(config_dir()?.join("state.toml"))
}

fn load() -> anyhow::Result<State> {
    Ok(parse_toml(&state_path()?)?.unwrap_or_default())
}

fn write_state(path: &Path, state: &State) -> anyhow::Result<()> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err).with_context(|| format!("Failed to read {}", path.display())),
    };
    write_atomic(path, &merge(&raw, state)?)
}

/// `raw` with the shell's own keys replaced, so other top-level keys and comments stay.
fn merge(raw: &str, state: &State) -> anyhow::Result<String> {
    let mut doc: DocumentMut = raw
        .parse()
        .context("state.toml does not parse, so it is not written")?;
    let fresh: DocumentMut = toml::to_string(state)
        .context("Failed to encode the state")?
        .parse()?;
    for (key, item) in fresh.iter() {
        doc.insert(key, item.clone());
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modes(pairs: &[(&str, ServiceMode)]) -> BTreeMap<String, ServiceMode> {
        pairs
            .iter()
            .map(|(name, mode)| ((*name).to_string(), *mode))
            .collect()
    }

    #[test]
    fn state_overrides_config_which_overrides_the_default() {
        let state = modes(&[("tray", ServiceMode::Eager)]);
        let config = modes(&[("tray", ServiceMode::Off), ("audio", ServiceMode::Lazy)]);

        // The UI had the last word on tray.
        assert_eq!(resolve_mode(&state, &config, "Tray"), ServiceMode::Eager);
        // Nothing in state, so the hand-written value stands.
        assert_eq!(resolve_mode(&state, &config, "Audio"), ServiceMode::Lazy);
        // Neither file mentions it.
        assert_eq!(
            resolve_mode(&state, &config, "Bluetooth"),
            ServiceMode::Eager
        );
    }

    #[test]
    fn state_round_trips_through_toml() {
        let state = State {
            pinned: Some(vec!["firefox.desktop".to_string()]),
            keep_awake: true,
            services: modes(&[("tray", ServiceMode::Off)]),
            launches: vec![Launch {
                app: "/usr/share/applications/firefox.desktop".to_string(),
                at: 42,
            }]
            .into(),
            emojis: vec!["👍🏽".to_string()].into(),
            read_only: false,
        };

        let encoded = toml::to_string_pretty(&state).expect("state serializes");
        let decoded: State = toml::from_str(&encoded).expect("state parses back");

        assert_eq!(
            decoded.pinned.as_deref(),
            Some(&["firefox.desktop".to_string()][..])
        );
        assert!(decoded.keep_awake);
        assert_eq!(decoded.services.get("tray"), Some(&ServiceMode::Off));
        assert_eq!(decoded.launches, state.launches);
        assert_eq!(*decoded.emojis, ["👍🏽"]);
    }

    #[test]
    fn a_save_keeps_unknown_keys_and_comments() {
        let raw = "# written by hand\nmpris_player = \"spotify\"\n\n[services]\ntray = \"off\"\n";
        let mut state: State = toml::from_str(raw).expect("parses");
        push_launch(&mut state.launches, "kitty.desktop", 7);
        let merged = merge(raw, &state).expect("merges");
        assert!(merged.contains("# written by hand"));
        assert!(merged.contains("mpris_player = \"spotify\""));
        let back: State = toml::from_str(&merged).expect("parses back");
        assert_eq!(back.services.get("tray"), Some(&ServiceMode::Off));
        assert_eq!(back.launches, state.launches);
    }

    #[test]
    fn a_file_that_does_not_parse_is_not_merged() {
        assert!(merge("launches = [", &State::default()).is_err());
    }

    #[test]
    fn a_launch_moves_to_the_front_once_and_the_history_stays_bounded() {
        let mut launches = Launches::default();
        for at in 0..LAUNCHES as u64 + 5 {
            push_launch(&mut launches, &format!("app{at}"), at);
        }
        push_launch(&mut launches, "app20", 100);
        assert_eq!(launches.len(), LAUNCHES);
        assert_eq!(
            launches[0],
            Launch {
                app: "app20".into(),
                at: 100
            }
        );
        assert_eq!(launches.iter().filter(|l| l.app == "app20").count(), 1);
        assert_eq!(launches[1].app, format!("app{}", LAUNCHES + 4));
    }

    #[test]
    fn a_used_emoji_moves_to_the_front_once_and_16_stay() {
        let mut emojis = Emojis::default();
        for used in 0..20 {
            push_emoji(&mut emojis, &used.to_string());
        }
        push_emoji(&mut emojis, "10");
        assert_eq!(emojis.len(), 16);
        assert_eq!(emojis[..3], ["10", "19", "18"]);
        assert_eq!(emojis.iter().filter(|used| *used == "10").count(), 1);
    }

    #[test]
    fn a_launch_replaces_an_older_entry_that_holds_the_full_path() {
        let mut launches = Launches::from(vec![Launch {
            app: "/usr/share/applications/kitty.desktop".into(),
            at: 1,
        }]);
        push_launch(&mut launches, "kitty.desktop", 2);
        assert_eq!(
            *launches,
            [Launch {
                app: "kitty.desktop".into(),
                at: 2
            }]
        );
    }

    #[test]
    fn a_state_without_launches_loads_an_empty_history() {
        let state: State = toml::from_str("pinned = []").expect("parses");
        assert!(state.launches.is_empty());
    }

    /// An empty pinned list is a real answer - "the user unpinned everything" -
    /// and must not fall back to the config's list.
    #[test]
    fn an_empty_pinned_list_still_overrides_the_config() {
        let state = State {
            pinned: Some(Vec::new()),
            ..State::default()
        };

        assert_eq!(state.pinned.as_deref(), Some(&[][..]));
    }
}
