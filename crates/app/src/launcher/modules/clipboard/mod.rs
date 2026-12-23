use std::io;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use strum::IntoEnumIterator;

use gpui::{App, AppContext, Context, Hsla, Rgba, SharedString};
use services::{
    Application, ClipContent, ClipEntry, ClipboardCommand, ClipboardData, Latest, LocalSlot,
    ManagedService, ServiceMode, ServiceStatus, Window, applications, process,
};
use tokio::sync::oneshot;
use tokio::task::{JoinSet, spawn_blocking};
use ui::{IconName, format};

use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Facets, Filter, Hero, Inspector, Item, Lead, List, Meta, Related,
    RelatedRow, Section, action_rows,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, ModuleMeta, Page, Search};
use crate::state::{AppState, Watched, watch};
use crate::task::spawn_latest;
use crate::windows::ShellWindows;

const GLYPH: IconName = IconName::GlyphDash;
/// Characters of an entry the search sees and the preview shows.
const SEARCHED_CHARS: usize = 2000;
/// The universal search ranks every clip at each keystroke: keep it short.
const UNIVERSAL_CHARS: usize = 200;
const TITLE_CHARS: usize = 120;
const PREVIEW_CLIPS: usize = 3;

/// How often, and how many times, a closed launcher looks for its window.
const REFOCUS_POLL_MS: u64 = 25;
const REFOCUS_POLLS: u32 = 20;
pub(crate) const NOT_PASTED: &str = "Copied, but not pasted";
const WTYPE_SECS: u64 = 5;
const WTYPE_MAX_BYTES: usize = 4096;
// The first `-` waits for the end of stdin, see `type_into`.
const PASTE: &[&str] = &["-", "-M", "ctrl", "v", "-m", "ctrl"];
const PASTE_IN_TERMINAL: &[&str] = &[
    "-", "-M", "ctrl", "-M", "shift", "v", "-m", "shift", "-m", "ctrl",
];

impl Module for ClipboardModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "clipboard",
        name: "Clipboard",
        icon: GLYPH,
        description: "Search clipboard history, text and images",
        prefix: ";clip",
        aliases: &[";c"],
        fallback: false,
        search: Some(Search {
            position: 4,
            rows: 3,
        }),
        build: |_, cx| Page::new(cx.new(ClipboardModule::new)),
        preview: Some(preview),
        keys: |c| c.clipboard.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.clipboard, |c| &mut c.clipboard),
    };
}

fn preview(meta: &ModuleMeta, cx: &App) -> Inspector {
    let entries = AppState::clipboard(cx).get().entries;
    let rows = entries.iter().take(PREVIEW_CLIPS).map(|entry| {
        let lead = match entry.content {
            ClipContent::Image { .. } => IconName::GlyphEllipse,
            _ => GLYPH,
        };
        let row = RelatedRow::new(title(entry))
            .lead(Lead::glyph(lead))
            .meta(Meta::since(entry.copied_at));
        match actions(entry.id, &entry.content).iter().next() {
            Some(paste) => row.action(paste.clone()),
            None => row,
        }
    });
    meta.inspector()
        .fact("Entries", entries.len().to_string())
        .related(Related::new("Last copied").rows(rows))
}

/// What a clipboard facet narrows to.
#[derive(Clone, Copy, PartialEq, strum::IntoStaticStr, strum::EnumIter)]
enum Kind {
    Text,
    Images,
}

impl Kind {
    fn of(entry: &ClipEntry) -> Self {
        match entry.content {
            ClipContent::Image { .. } => Kind::Images,
            ClipContent::Text(_) | ClipContent::Files(_) => Kind::Text,
        }
    }
}

pub struct ClipboardModule {
    clips: Watched<ClipboardData>,
    status: ServiceStatus,
    filter: Filter<Kind>,
}

impl ClipboardModule {
    fn new(cx: &mut Context<Self>) -> Self {
        let service = AppState::clipboard(cx);
        let (status, status_signal) = (service.status(), service.status_signal());
        watch(cx, status_signal, |this, status, cx| {
            this.status = status;
            cx.notify();
        });
        Self {
            clips: Watched::new(cx, AppState::clipboard, |this| &mut this.clips),
            status,
            filter: Filter::All,
        }
    }

    fn empty_view(&self) -> EmptyView {
        match &self.status {
            ServiceStatus::Error(message) => EmptyView::new("Clipboard history is unavailable")
                .description(message.clone().unwrap_or_default()),
            ServiceStatus::Stopped | ServiceStatus::Unavailable => {
                EmptyView::new("Clipboard service is off")
                    .description("Start it from the services module")
            }
            _ if self.clips.entries.is_empty() => EmptyView::new("Nothing copied yet")
                .description("Text and images you copy show up here"),
            _ => EmptyView::new("No matching entries"),
        }
    }

    fn facets(&self, cx: &Context<Self>) -> Facets {
        let entries = &self.clips.entries;
        self.filter.facets(
            Kind::iter(),
            |filter| entries.iter().filter(|e| filter.keeps(Kind::of(e))).count(),
            cx,
            |this, filter, cx| {
                this.filter = filter;
                cx.notify();
            },
        )
    }
}

fn day(time: SystemTime) -> &'static str {
    const DAY: Duration = Duration::from_secs(86400);
    let ago = SystemTime::now().duration_since(time).unwrap_or_default();
    if ago < DAY {
        "Today"
    } else if ago < DAY * 2 {
        "Yesterday"
    } else {
        "Earlier"
    }
}

impl LauncherPage for ClipboardModule {
    fn search(&mut self, _query: &str, cx: &mut Context<Self>) -> Option<Section> {
        if AppState::clipboard(cx).mode() == ServiceMode::Off {
            return None;
        }
        let owner = cx.entity_id();
        Some(
            Section::new("Clipboard").text().items(
                self.clips
                    .entries
                    .iter()
                    .map(|entry| item(entry, owner, false, UNIVERSAL_CHARS)),
            ),
        )
    }

    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let view_actions = if self.clips.entries.is_empty() {
            ActionPanel::new()
        } else {
            ActionPanel::new().action(clear_action())
        };
        let owner = cx.entity_id();
        let mut list = List::new()
            .grid(self.filter == Filter::Only(Kind::Images))
            .placeholder("Search clipboard…")
            .unit("clip")
            .loading(self.status == ServiceStatus::Initializing)
            .facets(self.facets(cx))
            .empty(self.empty_view())
            .actions(view_actions);
        for section in ["Today", "Yesterday", "Earlier"] {
            let items = self
                .clips
                .entries
                .iter()
                .filter(|entry| {
                    self.filter.keeps(Kind::of(entry)) && day(entry.copied_at) == section
                })
                .map(|entry| {
                    item(
                        entry,
                        owner,
                        self.filter == Filter::Only(Kind::Images),
                        SEARCHED_CHARS,
                    )
                });
            list = list.section(Section::new(section).items(items));
        }
        list
    }
}

fn item(entry: &ClipEntry, owner: gpui::EntityId, grid: bool, searched: usize) -> Item {
    let actions = actions(entry.id, &entry.content);
    let shown = entry.clone();
    let item = Item::recent(
        entry.id.to_string(),
        title(entry),
        Lead::glyph(GLYPH),
        Some(entry.copied_at),
    )
    .inspect({
        let actions = actions.clone();
        move |_| inspector(&shown, owner, &actions)
    })
    .actions(actions);
    match &entry.content {
        ClipContent::Text(text) => {
            let lead = color(text).map_or_else(|| Lead::glyph(GLYPH), Lead::Swatch);
            item.icon(lead).keywords(format::truncate(text, searched))
        }
        ClipContent::Files(uris) => {
            let paths: Vec<_> = uris.iter().map(|uri| file_path(uri)).collect();
            item.keywords(format::truncate(&paths.join(" "), searched))
        }
        ClipContent::Image {
            path,
            mime,
            width,
            height,
            ..
        } => {
            let item = item.keywords(format!("image {mime}"));
            let item = if *width > 0 {
                item.subtitle(format!("{width} × {height}"))
            } else {
                item
            };
            if grid {
                item.icon(Lead::Thumbnail {
                    path: path.clone(),
                    mtime: None,
                    owner,
                })
            } else {
                item.icon(Lead::glyph(IconName::GlyphEllipse))
            }
        }
    }
}

/// The color that a clip like `#a9bab3` names.
pub(crate) fn color(text: &str) -> Option<Hsla> {
    let text = text.trim();
    let hex = text.starts_with('#').then(|| Rgba::try_from(text).ok());
    hex.flatten().map(Hsla::from)
}

pub(crate) fn title(entry: &ClipEntry) -> SharedString {
    match &entry.content {
        ClipContent::Text(text) => {
            let line = text.lines().map(str::trim).find(|l| !l.is_empty());
            format::truncate(line.unwrap_or_default(), TITLE_CHARS).into()
        }
        ClipContent::Files(uris) => match uris.as_slice() {
            [uri] => {
                let path = file_path(uri);
                let name = path.rsplit('/').find(|part| !part.is_empty());
                name.unwrap_or(&path).to_string().into()
            }
            _ => format!("{} files", uris.len()).into(),
        },
        ClipContent::Image { .. } => "Image".into(),
    }
}

fn actions(id: u64, content: &ClipContent) -> ActionPanel {
    let mut panel = ActionPanel::new()
        .action(paste_action(id))
        .action(copy_action(id))
        .action(
            Action::new("Delete Entry", move |_, cx| {
                AppState::clipboard(cx).dispatch(ClipboardCommand::Delete(id));
                Outcome::Stay
            })
            .icon(IconName::Trash)
            .shortcut("ctrl-shift-x")
            .destructive(),
        );
    match content {
        ClipContent::Image { path, .. } => {
            panel = panel
                .action(Action::open(path.to_string_lossy().to_string()).title("Open in Viewer"));
        }
        ClipContent::Files(uris) if uris.len() == 1 => {
            panel = panel.action(Action::open(uris[0].clone()).title("Open File"));
        }
        _ => {}
    }
    panel.section("Manage", [clear_action()])
}

pub(crate) fn copy_action(id: u64) -> Action {
    Action::new("Copy to Clipboard", move |_, cx| {
        AppState::clipboard(cx).dispatch(ClipboardCommand::Copy(id));
        Outcome::Close
    })
    .icon(IconName::Copy)
}

fn clear_action() -> Action {
    Action::new("Clear History", |_, cx| {
        AppState::clipboard(cx).dispatch(ClipboardCommand::Clear);
        Outcome::Stay
    })
    .icon(IconName::Trash)
    .shortcut("ctrl-shift-d")
    .destructive()
    .confirm()
}

/// Copy the entry, then paste it into the window under the launcher.
fn paste_action(id: u64) -> Action {
    Action::new("Paste", move |_, cx| {
        let target = crate::launcher::opened_over(cx).cloned();
        let copy = AppState::clipboard(cx).request(ClipboardCommand::Copy(id));
        spawn_latest(cx, &Latest::new(), copy, move |copied, cx| {
            if let Err(err) = copied {
                let notifications = AppState::notification(cx);
                let slot = LocalSlot::ActionFailed;
                return notifications.post_local(
                    slot,
                    "Nothing was copied".into(),
                    err.to_string(),
                );
            }
            if let Some(target) = target {
                let pasting = paste_into(target, async { Ok(()) }, cx);
                spawn_latest(cx, &Latest::new(), pasting, |typed, cx| {
                    if let Err(reason) = typed.done() {
                        AppState::notification(cx).post_local(
                            LocalSlot::ActionFailed,
                            NOT_PASTED.into(),
                            reason,
                        );
                    }
                });
            }
        });
        Outcome::Close
    })
    .icon(IconName::Clipboard)
}

/// [`type_into`] with the keys that paste the clipboard in `target`, unless
/// `ready` gives a reason not to. It runs just before the focus check.
pub(crate) fn paste_into<R>(
    target: Window,
    ready: R,
    cx: &mut App,
) -> impl Future<Output = Typed> + use<R>
where
    R: Future<Output = Result<(), String>> + Send + 'static,
{
    let keys = paste_keys(AppState::applications(cx).all(), &target.app_id);
    type_when(target, keys, Vec::new(), ready, cx)
}

fn paste_keys(apps: &[Application], app_id: &str) -> &'static [&'static str] {
    let terminal = applications::match_app_id(apps, app_id)
        .is_some_and(|app| app.categories.iter().any(|c| c == "TerminalEmulator"));
    if terminal { PASTE_IN_TERMINAL } else { PASTE }
}

/// What [`type_into`] did.
pub(crate) enum Typed {
    Done,
    /// Another window, a layer or the session lock had the keyboard.
    NotFocused,
    Failed(String),
}

impl Typed {
    /// Or why nothing was typed.
    pub(crate) fn done(self) -> Result<(), String> {
        match self {
            Self::Done => Ok(()),
            Self::NotFocused => Err("The window lost the focus".into()),
            Self::Failed(why) => Err(why),
        }
    }
}

/// Run `wtype` on `input` once the launcher is closed and `target` has the
/// focus, else type nothing. Read `target` from `opened_over` before any wait:
/// the next launcher overwrites it. When the future drops, `wtype` ends.
///
/// `args` starts with `-`: `wtype` connects at once and waits for its stdin, so
/// the focus check comes last. A `wtype` that starts after the check takes long
/// enough for another window to get the keys.
pub(crate) fn type_into(
    target: Window,
    args: &'static [&'static str],
    input: Vec<u8>,
    cx: &mut App,
) -> impl Future<Output = Typed> + use<> {
    type_when(target, args, input, async { Ok(()) }, cx)
}

fn type_when<R>(
    target: Window,
    args: &'static [&'static str],
    input: Vec<u8>,
    ready: R,
    cx: &mut App,
) -> impl Future<Output = Typed> + use<R>
where
    R: Future<Output = Result<(), String>> + Send + 'static,
{
    let (send, receive) = oneshot::channel::<Vec<u8>>();
    let compositor = AppState::compositor(cx).clone();
    let id = target.id.clone();
    let mut typing = JoinSet::new();
    typing.spawn(async move {
        let refused = OnceLock::new();
        let input = async {
            let input = receive.await.map_err(|_| io::ErrorKind::Interrupted)?;
            if let Err(why) = ready.await {
                let _ = refused.set(why);
                return Err(io::ErrorKind::Interrupted.into());
            }
            // Last: the checked state is late by an event.
            let focused = spawn_blocking(move || compositor.focused_now()).await?;
            match focused == Some(id) {
                true => Ok(input),
                false => Err(io::ErrorKind::Interrupted.into()),
            }
        };
        let time = Duration::from_secs(WTYPE_SECS);
        // Its stderr can name a character of the input.
        let ended = process::run_when("wtype", args, input, time, WTYPE_MAX_BYTES).await;
        if let Some(why) = refused.into_inner() {
            return Typed::Failed(why);
        }
        match ended {
            Ok(output) if output.status.success() => Typed::Done,
            Ok(output) => Typed::Failed(format!("wtype failed: {}", output.status)),
            Err(err) => match err.kind() {
                io::ErrorKind::Interrupted => Typed::NotFocused,
                io::ErrorKind::NotFound => Typed::Failed("wtype is not installed".into()),
                _ => Typed::Failed(format!("wtype failed: {err}")),
            },
        }
    });
    let focused = |cx: &App| AppState::compositor(cx).get().keyboard_window().cloned();
    refocused(target, focused, cx, |window, _| {
        if window.is_some() {
            let _ = send.send(input);
        }
    });
    async move {
        match typing.join_next().await {
            Some(Ok(typed)) => typed,
            _ => Typed::Failed("wtype failed".into()),
        }
    }
}

/// Hand `then` the window that gets the keys once the launcher is closed, or
/// `None` when that is not `target`.
fn refocused(
    target: Window,
    focused: fn(&App) -> Option<Window>,
    cx: &mut App,
    then: impl FnOnce(Option<Window>, &mut App) + 'static,
) {
    crate::launcher::after_close(cx, move |cx| {
        poll_focus(target, focused, REFOCUS_POLLS, cx, then);
    });
}

/// The compositor can report the window as focused while a surface of the shell
/// holds the keyboard.
fn poll_focus(
    target: Window,
    focused: fn(&App) -> Option<Window>,
    polls: u32,
    cx: &mut App,
    then: impl FnOnce(Option<Window>, &mut App) + 'static,
) {
    let window = focused(cx)
        .filter(|window| window.id == target.id && !ShellWindows::holds_keyboard_focus(cx));
    if window.is_some() || polls == 0 {
        return then(window, cx);
    }
    let wait = cx
        .background_executor()
        .timer(Duration::from_millis(REFOCUS_POLL_MS));
    spawn_latest(cx, &Latest::new(), wait, move |_, cx| {
        poll_focus(target, focused, polls - 1, cx, then);
    });
}

fn inspector(entry: &ClipEntry, owner: gpui::EntityId, actions: &ActionPanel) -> Inspector {
    let copied = format::relative_ago(entry.copied_at);
    let subtitle = format!("Copied {copied}");
    let inspector = match &entry.content {
        ClipContent::Text(text) => Inspector::new("Text")
            .hero(Hero::Text(format::truncate(text, SEARCHED_CHARS).into()))
            .fact("Characters", text.chars().count().to_string())
            .fact("Lines", text.lines().count().max(1).to_string())
            .fact("Copied", copied)
            .fact("Type", "text"),
        ClipContent::Files(uris) => Inspector::new("Files")
            .hero(Hero::Text({
                let paths: Vec<_> = uris.iter().map(|uri| file_path(uri)).collect();
                format::truncate(&paths.join("\n"), SEARCHED_CHARS).into()
            }))
            .fact("Files", uris.len().to_string())
            .fact("Copied", copied)
            .fact("Type", "files"),
        ClipContent::Image {
            path,
            mime,
            width,
            height,
            bytes,
        } => Inspector::new("Image")
            .hero(Hero::Image(Lead::Thumbnail {
                path: path.clone(),
                mtime: None,
                owner,
            }))
            .fact(
                "Size",
                if *width > 0 {
                    format!("{width} × {height}")
                } else {
                    "unknown".into()
                },
            )
            .fact("Format", format_name(mime))
            .fact("Bytes", format::bytes(*bytes))
            .fact("Copied", copied),
    };
    inspector.subtitle(subtitle).related(action_rows(actions))
}

/// `file:///a%20b` as `/a b`; other URIs as they are.
fn file_path(uri: &str) -> String {
    let Some(path) = uri.strip_prefix("file://") else {
        return uri.to_string();
    };
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [byte, tail @ ..] = rest {
        let escaped = match tail {
            [hi, lo, ..] if *byte == b'%' => std::str::from_utf8(&[*hi, *lo])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok()),
            _ => None,
        };
        match escaped {
            Some(decoded) => {
                bytes.push(decoded);
                rest = &tail[2..];
            }
            None => {
                bytes.push(*byte);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn format_name(mime: &str) -> String {
    mime.strip_prefix("image/").unwrap_or(mime).to_uppercase()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{Global, TestAppContext, layer_shell::KeyboardInteractivity};
    use services::compositor::PASSIVE_LAYERS;

    use super::*;
    use crate::launcher::OpenedOver;
    use crate::windows::{PanelId, SurfaceKind, tests as windows};

    #[test]
    fn the_passive_layers_are_the_surfaces_with_no_keyboard() {
        let kinds = [
            SurfaceKind::BAR,
            SurfaceKind::DOCK,
            SurfaceKind::FRAME,
            SurfaceKind::FRAME_STRIP,
            SurfaceKind::OSD,
            SurfaceKind::POPUP,
            SurfaceKind::LAUNCHER,
            SurfaceKind::PANEL,
        ];
        let passive: Vec<_> = kinds
            .iter()
            .filter(|kind| kind.keyboard == KeyboardInteractivity::None)
            .map(|kind| kind.namespace)
            .collect();
        assert_eq!(passive, PASSIVE_LAYERS);
    }

    struct Focused(Option<Window>);

    impl Global for Focused {}

    fn window(id: &str) -> Window {
        Window {
            id: id.into(),
            ..Window::default()
        }
    }

    fn focus(id: &str, cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Focused(Some(window(id)))));
    }

    /// The window that gets the keys, `Some(None)` once the wait gave up.
    type Outcomes = Rc<RefCell<Option<Option<String>>>>;

    fn wait_for(target: Window, cx: &mut TestAppContext) -> Outcomes {
        let outcome = Outcomes::default();
        let seen = outcome.clone();
        cx.update(|cx| {
            let focused = |cx: &App| cx.global::<Focused>().0.clone();
            refocused(target, focused, cx, move |window, _| {
                assert!(seen.replace(Some(window.map(|w| w.id))).is_none());
            });
        });
        outcome
    }

    fn pass(ms: u64, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn keys_wait_for_the_window_under_the_launcher(cx: &mut TestAppContext) {
        windows::init(cx);
        cx.update(|cx| cx.set_global(Focused(None)));
        let outcome = wait_for(window("a"), cx);
        pass(200, cx);
        assert_eq!(*outcome.borrow(), None);
        focus("a", cx);
        pass(REFOCUS_POLL_MS, cx);
        assert_eq!(*outcome.borrow(), Some(Some("a".into())));
    }

    #[gpui::test]
    fn another_window_gets_no_keys(cx: &mut TestAppContext) {
        windows::init(cx);
        focus("a", cx);
        let outcome = wait_for(window("a"), cx);
        cx.update(|cx| cx.set_global(OpenedOver(Some(window("b")))));
        focus("b", cx);
        for _ in 0..40 {
            pass(REFOCUS_POLL_MS, cx);
        }
        assert_eq!(*outcome.borrow(), Some(None));
    }

    #[gpui::test]
    fn a_panel_with_the_keyboard_gets_no_keys(cx: &mut TestAppContext) {
        windows::init(cx);
        focus("a", cx);
        cx.update(|cx| windows::toggle(PanelId::ControlCenter, false, cx));
        let outcome = wait_for(window("a"), cx);
        pass(200, cx);
        assert_eq!(*outcome.borrow(), None);
        cx.update(ShellWindows::close_panel);
        pass(REFOCUS_POLL_MS, cx);
        assert_eq!(*outcome.borrow(), Some(Some("a".into())));
    }

    #[test]
    fn enter_pastes_and_only_clear_asks() {
        let panel = actions(1, &ClipContent::Text("text".into()));
        let shown: Vec<_> = panel
            .iter()
            .enumerate()
            .map(|(ix, action)| {
                let keys = action.keys(ix).unwrap_or_default();
                (action.title.to_string(), keys.to_string(), action.confirm)
            })
            .collect();
        let row = |title: &str, keys: &str, confirm| (title.into(), keys.into(), confirm);
        assert_eq!(
            shown,
            [
                row("Paste", "enter", false),
                row("Copy to Clipboard", "shift enter", false),
                row("Delete Entry", "ctrl shift X", false),
                row("Clear History", "ctrl shift D", true),
            ]
        );
    }

    #[test]
    fn a_terminal_pastes_with_shift() {
        let app = |name: &str, categories: &[&str]| Application {
            name: name.into(),
            exec: name.into(),
            icon: None,
            icon_path: None,
            description: None,
            desktop_file: format!("/{name}.desktop").into(),
            startup_wm_class: None,
            categories: categories.iter().map(|c| c.to_string()).collect(),
            keywords: Vec::new(),
        };
        let apps = [
            app("foot", &["System", "TerminalEmulator"]),
            app("editor", &["Utility", "TextEditor"]),
        ];
        assert_eq!(paste_keys(&apps, "foot"), PASTE_IN_TERMINAL);
        assert_eq!(paste_keys(&apps, "editor"), PASTE);
        assert_eq!(paste_keys(&apps, "unknown"), PASTE);
    }

    #[test]
    fn file_uris_are_decoded() {
        assert_eq!(
            file_path("file:///home/a%20b/%C3%A7.txt"),
            "/home/a b/ç.txt"
        );
        assert_eq!(file_path("file:///100%"), "/100%");
        assert_eq!(file_path("https://x.y"), "https://x.y");
    }
}
