//! Files module: browse folders and find files by name. All disk work runs in
//! the background, and no name goes to a log.

mod config;
mod find;
mod pages;

pub use config::FilesConfig;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use gpui::{
    App, AppContext, BorrowAppContext, Context, EntityId, Global, SharedString, Task, WeakEntity,
};
use services::files::{self, Entry, Kind, PlaceKind, Preview, Walk};
use services::notification::SLOW;
use services::{Latest, clipboard, process};
use tokio::sync::oneshot;
use ui::thumbnail::has_extension;
use ui::{IconName, format};

use self::find::{Find, Listing, Rows, reason, typed_path};
use self::pages::{OpenWith, Rename};
use super::shell::open_terminal_in;
use super::wallpaper::{IMAGE_EXTENSIONS, tilde};
use crate::config::ActiveConfig;
use crate::launcher::action::{Action, ActionPanel, Outcome, notice};
use crate::launcher::content::{
    Content, EmptyView, Fact, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow,
    Section, action_rows,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page, Search};
use crate::state::AppState;
use crate::task::{on_tokio, spawn_latest};

impl Module for FilesModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "files",
        name: "Files",
        icon: IconName::Folder,
        description: "Browse folders and find files by name",
        prefix: ";file",
        aliases: &[";f"],
        fallback: true,
        // No name of a file shows outside the module.
        search: Some(Search {
            position: 7,
            rows: 1,
        }),
        build: |meta, cx| {
            let prefix = meta.prefix.to_string();
            Page::new(cx.new(|cx| FilesModule {
                prefix,
                ..FilesModule::new(None, None, cx)
            }))
        },
        preview: None,
        keys: |c| (&c.files.prefix, &c.files.aliases),
        settings: |d| Field::nested(d.id, d.name, |c| &c.files, |c| &mut c.files),
    };
}

/// What all pages share until the shell stops.
#[derive(Default)]
struct Files {
    by_date: bool,
    hidden: bool,
    grid: bool,
    /// The new path of the last change on the disk, to select it.
    changed: Option<PathBuf>,
    /// The entry that waits for a folder.
    held: Option<Held>,
    work: Option<Work>,
}

impl Global for Files {}

#[derive(Clone)]
struct Held {
    entry: Arc<Entry>,
    /// A move, else a copy.
    moves: bool,
}

/// The copy or the move that runs.
struct Work {
    title: SharedString,
    /// The work stops when it drops.
    stop: Option<oneshot::Sender<()>>,
}

impl Files {
    /// Hand out the held entry, the title of its work and what stops it. The
    /// entry stays held while another work runs.
    fn begin(&mut self, dir: &Path) -> Option<(Held, String, oneshot::Receiver<()>)> {
        if self.work.is_some() {
            return None;
        }
        let held = self.held.take()?;
        let (stop, stopped) = oneshot::channel();
        let title = held.title(if held.moves { "Moving" } else { "Copying" }, dir);
        self.changed = None;
        self.work = Some(Work {
            title: title.clone().into(),
            stop: Some(stop),
        });
        Some((held, title, stopped))
    }

    fn end(&mut self) {
        self.changed = None;
        self.work = None;
    }
}

/// A longer name leaves no room for the folder in the row of the held entry.
const NAME_CHARS: usize = 12;

impl Held {
    fn title(&self, does: &str, dir: &Path) -> String {
        let name = format::truncate(&self.entry.name, NAME_CHARS);
        format!("{does} “{name}” to {}", tilde(dir))
    }

    fn icon(&self) -> IconName {
        match self.moves {
            true => IconName::ArrowRight,
            false => IconName::Copy,
        }
    }
}

/// Every page reloads, as each one can show the change.
fn changed(path: Option<PathBuf>, cx: &mut App) {
    cx.update_global::<Files, _>(|files, _| files.changed = path);
}

enum Below {
    Unread,
    /// The walk ends when its token drops.
    Reading(#[allow(dead_code)] Arc<()>),
    Read(Option<(PathBuf, Arc<Walk>)>),
}

/// The start page, or the page of a folder.
pub struct FilesModule {
    prefix: String,
    /// `None` on the start page.
    dir: Option<PathBuf>,
    query: Option<String>,
    /// Those of an older query, until the new ones are ready.
    rows: Option<Rows>,
    listing: Listing,
    below: Below,
    pending: bool,
    /// The folder does not exist yet.
    creating: bool,
    select: Option<PathBuf>,
    jump: Option<SharedString>,
    /// The next content selects its first row that is not a notice.
    fresh: bool,
    finding: Latest,
    walking: Latest,
    /// The work for `rows` ends when it drops.
    job: Arc<()>,
    preview: Rc<RefCell<Shown>>,
}

impl FilesModule {
    fn new(dir: Option<PathBuf>, select: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        if !cx.has_global::<Files>() {
            let config = &cx.config().launcher.modules.files;
            let files = Files {
                hidden: config.show_hidden,
                grid: config.grid,
                ..Default::default()
            };
            cx.set_global(files);
        }
        cx.observe_global::<Files>(Self::reload).detach();
        Self {
            prefix: String::new(),
            dir,
            query: None,
            rows: None,
            listing: None,
            below: Below::Unread,
            pending: false,
            creating: false,
            select,
            jump: None,
            fresh: false,
            finding: Latest::new(),
            walking: Latest::new(),
            job: Arc::default(),
            preview: Rc::default(),
        }
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        // The universal search builds the module too: it reads nothing then.
        if self.query.is_none() {
            return;
        }
        self.listing = None;
        self.below = Below::Unread;
        self.walking.begin();
        if let Some(path) = &cx.global::<Files>().changed {
            self.select = Some(path.clone());
        }
        self.start(cx);
        cx.notify();
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.creating {
            return;
        }
        let query = self.query.clone().unwrap_or_default();
        let &Files {
            by_date, hidden, ..
        } = cx.global::<Files>();
        if is_search(&query) {
            self.read_below(hidden, cx);
        }
        let find = Find {
            query,
            dir: self.dir.clone(),
            by_date,
            hidden,
            listing: self.listing.clone(),
            walk: match &self.below {
                Below::Read(walk) => walk.clone(),
                _ => None,
            },
            select: self.select.clone(),
        };
        self.pending = true;
        self.job = Arc::default();
        let job = Arc::downgrade(&self.job);
        let work = async move { find.run(|| job.strong_count() > 0) };
        Content::load(cx, &self.finding, work, |this, (rows, listing), cx| {
            this.show(rows, listing);
            cx.notify();
        });
    }

    fn read_below(&mut self, hidden: bool, cx: &mut Context<Self>) {
        let (Below::Unread, Some(root)) = (&self.below, self.dir.clone().or_else(files::home))
        else {
            return;
        };
        let token = Arc::new(());
        let job = Arc::downgrade(&token);
        self.below = Below::Reading(token);
        let work = async move {
            let walk = files::walk(&root, hidden, || job.strong_count() > 0).ok()?;
            Some((root, Arc::new(walk)))
        };
        Content::load(cx, &self.walking, work, |this, walk, cx| {
            this.below = Below::Read(walk);
            this.start(cx);
        });
    }

    fn searching(&self) -> bool {
        self.query.as_deref().is_some_and(is_search) && matches!(self.below, Below::Reading(_))
    }

    fn show(&mut self, rows: Rows, listing: Listing) {
        self.pending = false;
        self.listing = listing;
        let new_query = self.rows.as_ref().is_none_or(|old| old.query != rows.query);
        // After a reload the old rows stay until the walk ends, with the selected one.
        let waits = rows.here.is_empty() || !new_query;
        if self.searching() && waits && rows.reason.is_none() {
            return;
        }
        let select = self.select.take();
        let mut entries = rows.here.iter().chain(&rows.away);
        self.jump = entries
            .find(|entry| Some(&entry.path) == select.as_ref())
            .map(|entry| id(&entry.path));
        self.fresh |= new_query;
        self.rows = Some(rows);
    }

    /// Rows of an older query keep their look, but their own actions do
    /// nothing: Enter must not open what the user no longer asks for.
    fn is_current(&self, rows: &Rows) -> bool {
        self.query.as_deref() == Some(rows.query.as_str())
    }

    /// The folder that the rows of `query` come from. The start page has none.
    fn folder(&self, query: &str) -> Option<PathBuf> {
        let typed = typed_path(query).map(|(dir, _)| dir);
        typed.or_else(|| self.dir.clone())
    }

    /// Where the held entry can go: the folder that the list shows.
    fn target(&self, held: &Held) -> Option<PathBuf> {
        let rows = self.rows.as_ref().filter(|rows| rows.reason.is_none())?;
        let dir = self.folder(&rows.query)?;
        let stays = held.moves && held.entry.path.parent() == Some(&dir);
        (!stays).then_some(dir)
    }

    /// An action on the held entry. As in [`Self::is_current`], it does nothing
    /// while the list still shows another folder than the query asks for.
    fn on_held(&self, action: Action) -> Action {
        let shown = self.rows.as_ref().map(|rows| self.folder(&rows.query));
        match shown == self.query.as_deref().map(|query| self.folder(query)) {
            true => action,
            false => action.handler(|_, _| Outcome::Stay),
        }
    }

    /// "Copy Here" or "Move Here".
    fn put(&self, cx: &App) -> Option<Action> {
        let held = cx.global::<Files>().held.as_ref()?;
        let dir = self.target(held)?;
        let title = if held.moves { "Move Here" } else { "Copy Here" };
        let put = Action::new(title, move |_, cx| {
            put_held(dir.clone(), cx);
            Outcome::Stay
        });
        Some(self.on_held(put.icon(held.icon()).shortcut("ctrl-shift-v")))
    }

    /// The work that runs and the held entry, above the results.
    fn notices(&self, cx: &Context<Self>) -> Section {
        let files = cx.global::<Files>();
        let mut section = Section::untitled().notice().full_rows();
        let rows = self.rows.as_ref();
        let closed = rows
            .and_then(|rows| rows.reason.as_ref())
            .map(|reason| format!("{CLOSED}. {reason}"));
        if let Some(work) = &files.work {
            // A start with Enter leaves this row under the next Enter.
            let stop = switch("Stop", |files| {
                drop(files.work.as_mut().and_then(|work| work.stop.take()));
            })
            .confirm();
            let mut item = Item::new("work", work.title.clone())
                .icon(Lead::glyph(IconName::LoaderCircle))
                .actions(self.panel(vec![stop.icon(IconName::Stop)], cx));
            if let Some(closed) = closed.as_ref().filter(|_| files.held.is_none()) {
                item = item.subtitle(closed.clone());
            }
            section = section.item(item);
        }
        if let Some(held) = &files.held {
            let does = if held.moves { "Move" } else { "Copy" };
            let target = self.target(held);
            let title = match &target {
                Some(dir) => held.title(does, dir),
                None => format!("Choose a folder for “{}”", held.entry.name),
            };
            let cancel = switch("Cancel", |files| files.held = None).icon(IconName::Close);
            let own = self.put(cx).into_iter().chain([self.on_held(cancel)]);
            let actions = self.panel(own.collect(), cx);
            let from = held.entry.path.parent().map(|dir| ("From", dir));
            let to = target.as_deref().map(|dir| ("To", dir));
            let facts = from.into_iter().chain(to);
            let mut inspector = Inspector::new(held.entry.name.clone())
                .facts(facts.map(|(label, dir)| Fact::new(label, tilde(dir))))
                .related(action_rows(&actions));
            let mut item = Item::new("held", title)
                .icon(Lead::glyph(held.icon()))
                .actions(actions);
            if let Some(closed) = closed {
                inspector = inspector.subtitle(closed.clone());
                item = item.subtitle(closed);
            }
            section = section.item(item.inspector(inspector));
        }
        section
    }

    /// `own`, then the actions of the view that `own` does not have.
    fn panel(&self, own: Vec<Action>, cx: &App) -> ActionPanel {
        let mut view = self.view_actions(cx);
        view.retain(|action| own.iter().all(|own| own.title != action.title));
        own.into_iter()
            .fold(ActionPanel::new(), ActionPanel::action)
            .section("View", view)
    }

    fn row(
        &self,
        entry: &Arc<Entry>,
        place: Option<PlaceKind>,
        away: bool,
        cx: &Context<Self>,
    ) -> Item {
        let lead = lead(entry, place, cx.entity_id());
        let (shown, page) = (self.preview.clone(), cx.weak_entity());
        let inspected = entry.clone();
        let mut own = own_actions(entry, away);
        if !self.rows.as_ref().is_some_and(|rows| self.is_current(rows)) {
            own = own
                .into_iter()
                .map(|action| action.handler(|_, _| Outcome::Stay))
                .collect();
        }
        let item = Item::new(id(&entry.path), entry.name.clone())
            .icon(lead)
            .actions(self.panel(own, cx))
            .inspect(move |cx| inspector(&inspected, place, &shown, &page, cx));
        let item = match entry.modified {
            Some(at) => item.meta(Meta::since(at)),
            None => item,
        };
        match entry.path.parent() {
            _ if place.is_some() => item.subtitle(tilde(&entry.path)),
            Some(parent) if away => item.subtitle(tilde(parent)),
            _ => item,
        }
    }

    fn view_actions(&self, cx: &App) -> Vec<Action> {
        let files = cx.global::<Files>();
        let parent = self.dir.as_deref().and_then(|dir| {
            let (parent, dir) = (dir.parent()?.to_path_buf(), dir.to_path_buf());
            Some(
                show_in_folder(parent, dir)
                    .title("Open Parent Folder")
                    .icon(IconName::ArrowUp)
                    .shortcut("alt-up"),
            )
        });
        let sort = if files.by_date {
            "Sort by Name"
        } else {
            "Sort by Date"
        };
        let (hidden, eye) = match files.hidden {
            true => ("Hide Hidden Files", IconName::EyeOff),
            false => ("Show Hidden Files", IconName::Eye),
        };
        let (grid, layout) = match files.grid {
            true => ("Show as List", IconName::List),
            false => ("Show as Grid", IconName::Layout),
        };
        let switches = [
            switch(hidden, |files| files.hidden ^= true)
                .icon(eye)
                .shortcut("ctrl-h"),
            switch(sort, |files| files.by_date ^= true)
                .icon(IconName::ArrowDownUp)
                .shortcut("ctrl-t"),
            switch(grid, |files| files.grid ^= true)
                .icon(layout)
                .shortcut("ctrl-g"),
        ];
        let put = self.put(cx).into_iter();
        put.chain(parent).chain(switches).collect()
    }

    fn sections(&self, rows: &Rows, cx: &Context<Self>) -> Vec<Section> {
        let here = match typed_path(&rows.query) {
            Some((dir, _)) => Section::new(tilde(&dir)),
            None if rows.query.is_empty() => Section::untitled(),
            None => Section::new("This folder"),
        };
        let away = match (&self.dir, rows.query.is_empty()) {
            (_, true) => Section::new("Recent"),
            (Some(_), _) => Section::new("Below"),
            (None, _) => Section::untitled(),
        };
        let places = rows.places.iter();
        let mut sections = vec![
            self.notices(cx),
            Section::new("Places")
                .items(places.map(|(kind, entry)| self.row(entry, Some(*kind), false, cx))),
            here.items(
                rows.here
                    .iter()
                    .map(|entry| self.row(entry, None, false, cx)),
            ),
            away.items(
                rows.away
                    .iter()
                    .map(|entry| self.row(entry, None, true, cx)),
            ),
        ];
        if rows.total == 0 && rows.concealed > 0 {
            let hidden = format::plural(rows.concealed, "hidden item");
            let show = switch("Show Hidden Files", |files| files.hidden = true)
                .icon(IconName::Eye)
                .shortcut("ctrl-h");
            sections.push(
                Section::untitled().full_rows().item(
                    Item::new("hidden", format!("Show {hidden}"))
                        .icon(Lead::glyph(IconName::Eye))
                        .actions(self.panel(vec![show], cx)),
                ),
            );
        }
        if let Some(dir) = self.dir.as_ref().filter(|_| rows.new_folder) {
            let mut create = create_folder(dir.clone(), rows.query.clone());
            if !self.is_current(rows) {
                create = create.handler(|_, _| Outcome::Stay);
            }
            sections.push(
                Section::new("New").full_rows().item(
                    Item::new(
                        "create",
                        format!("Create folder “{}”", files::shown(&rows.query)),
                    )
                    .icon(Lead::glyph(IconName::FolderPlus))
                    .actions(self.panel(vec![create], cx)),
                ),
            );
        }
        sections
    }
}

impl LauncherPage for FilesModule {
    fn content(&mut self, query: &str, cx: &mut Context<Self>) -> Content {
        let query = query.trim();
        if self.query.as_deref() != Some(query) {
            self.query = Some(query.to_string());
            self.fresh = true;
            self.start(cx);
        }
        let title = self.dir.as_deref().map_or("Places".into(), folder_name);
        let list = List::new()
            .title(title)
            .filtering(false)
            .wide_grid(cx.global::<Files>().grid, cx)
            .loading(self.pending || self.creating || self.searching())
            .placeholder("Search files, or type a path…")
            .actions(
                self.view_actions(cx)
                    .into_iter()
                    .fold(ActionPanel::new(), ActionPanel::action),
            );
        let Some(rows) = &self.rows else {
            return list;
        };
        let count = match rows.partial {
            true => format!("{}, partial search", format::plural(rows.total, "result")),
            false => format::plural(rows.total, "result"),
        };
        let empty = match &rows.reason {
            Some(reason) => EmptyView::new(CLOSED).description(reason.clone()),
            None if rows.query.is_empty() => EmptyView::new("This folder is empty"),
            None => EmptyView::new("No matching files"),
        };
        let mut sections = self.sections(rows, cx);
        sections.retain(|section| !section.items.is_empty());
        let mut results = sections.iter().filter(|section| !section.notice);
        let first = results.next().map(|section| section.items[0].id.clone());
        let first = first.filter(|_| std::mem::take(&mut self.fresh));
        let jump = self.jump.take().or(first);
        sections
            .into_iter()
            .fold(list.count(count).empty(empty).select(jump), List::section)
    }

    fn search(&mut self, query: &str, _cx: &mut Context<Self>) -> Option<Section> {
        let query = query.trim().to_string();
        let title = format!("Search files for “{query}”");
        Some(
            Section::new("Fallbacks").exact().item(
                Item::new("fallback:files", title)
                    .icon(Lead::glyph(IconName::Folder))
                    .meta(Meta::text(self.prefix.clone()))
                    .action(
                        Action::new("Search", move |_, _| {
                            Outcome::open::<FilesModule>(query.clone())
                        })
                        .icon(IconName::MagnifyingGlass),
                    ),
            ),
        )
    }
}

fn is_search(query: &str) -> bool {
    !query.is_empty() && typed_path(query).is_none()
}

/// A path has one URI, also when it is not UTF-8.
fn id(path: &Path) -> SharedString {
    files::to_uri(path).into()
}

fn folder_name(dir: &Path) -> String {
    match dir.file_name() {
        _ if files::home().as_deref() == Some(dir) => "Home".into(),
        Some(name) => files::shown(name),
        None => "/".into(),
    }
}

fn is_image(entry: &Entry) -> bool {
    entry.kind == Kind::File && has_extension(&entry.path, IMAGE_EXTENSIONS)
}

const CLOSED: &str = "This folder does not open";

const ICONS: &[(IconName, &[&str])] = &[
    (
        IconName::FileText,
        &[
            "txt", "md", "pdf", "doc", "docx", "odt", "rtf", "tex", "epub", "log",
        ],
    ),
    (
        IconName::FileCode,
        &[
            "rs", "c", "h", "cpp", "hpp", "go", "java", "kt", "swift", "py", "rb", "php", "lua",
            "js", "jsx", "ts", "tsx", "svelte", "vue", "html", "css", "scss", "sh", "fish", "nix",
            "sql", "json", "toml", "yaml", "yml", "xml",
        ],
    ),
    (IconName::Table, &["csv", "tsv", "xls", "xlsx", "ods"]),
    (
        IconName::FileImage,
        &["svg", "avif", "heic", "ico", "tiff", "psd", "xcf"],
    ),
    (
        IconName::Music,
        &["mp3", "flac", "ogg", "opus", "wav", "m4a", "aac"],
    ),
    (IconName::Play, &["mp4", "mkv", "webm", "mov", "avi"]),
];

fn file_icon(path: &Path) -> IconName {
    let known = ICONS.iter().find(|(_, of)| has_extension(path, of));
    known.map_or(IconName::File, |(icon, _)| *icon)
}

fn kind(entry: &Entry) -> SharedString {
    let extension = entry.path.extension().map(files::shown);
    match (entry.kind, &entry.link) {
        (Kind::Folder, None) => "Folder".into(),
        (Kind::Folder, Some(_)) => "Link to a folder".into(),
        (Kind::File, None) => match extension.filter(|e| !e.contains(' ')) {
            Some(extension) => format!("{} file", extension.to_uppercase()).into(),
            None => "File".into(),
        },
        (Kind::File, Some(_)) => "Link to a file".into(),
        (Kind::Other, None) => "Special file".into(),
        (Kind::Other, Some(_)) => "Broken link".into(),
    }
}

fn lead(entry: &Entry, place: Option<PlaceKind>, owner: EntityId) -> Lead {
    if is_image(entry) {
        return Lead::Thumbnail {
            path: entry.path.clone(),
            mtime: entry.modified,
            owner,
        };
    }
    Lead::glyph(match (place, entry.kind) {
        (Some(PlaceKind::Home), _) => IconName::Home,
        (Some(PlaceKind::Drive), _) => IconName::HardDrive,
        (_, Kind::Folder) => IconName::Folder,
        (_, Kind::Other) if entry.link.is_some() => IconName::Link,
        _ => file_icon(&entry.path),
    })
}

fn switch(title: &'static str, change: fn(&mut Files)) -> Action {
    Action::new(title, move |_, cx| {
        cx.update_global::<Files, _>(|files, _| {
            files.changed = None;
            change(files);
        });
        Outcome::Stay
    })
}

/// Run `work`, tell when it fails, and reload the pages in both cases.
fn change(
    failed: String,
    work: impl Future<Output = Result<Option<PathBuf>, String>> + 'static,
    cx: &mut App,
) {
    spawn_latest(cx, &Latest::new(), work, move |done, cx| {
        let path = done.unwrap_or_else(|why| {
            notice(&failed, why, cx);
            None
        });
        changed(path, cx);
    });
}

/// Run `then` if `path` is still there, else tell it and reload the pages.
fn check(path: PathBuf, failed: String, cx: &mut App, then: impl FnOnce(&mut App) + 'static) {
    let found = cx.background_spawn(async move { path.symlink_metadata() });
    spawn_latest(cx, &Latest::new(), found, move |found, cx| match found {
        Ok(_) => then(cx),
        Err(err) => {
            notice(&failed, reason(&err), cx);
            changed(None, cx);
        }
    });
}

/// Copy or move the held entry into `dir`. The work goes on when the launcher
/// closes.
fn put_held(dir: PathBuf, cx: &mut App) {
    let Some(held) = cx.global::<Files>().held.clone() else {
        return;
    };
    let does = if held.moves { "move" } else { "copy" };
    let failed = format!("Could not {does} “{}”", held.entry.name);
    let begun = cx.update_global::<Files, _>(|files, _| files.begin(&dir));
    let Some((held, title, stopped)) = begun else {
        notice(&failed, "Another copy still runs".into(), cx);
        return;
    };
    let notifications = AppState::notification(cx).clone();
    let work = on_tokio(async move {
        let begun = Instant::now();
        let from = &held.entry.path;
        let stop = async { drop(stopped.await) };
        let work = async {
            match held.moves {
                true => files::move_into(from, &dir, stop).await,
                false => files::copy_into(from, &dir, stop).await,
            }
        };
        let path = notifications.while_slow(&title, work).await;
        // After a longer work the selection stays where the user is now.
        path.map(|path| path.filter(|_| begun.elapsed() < SLOW))
            .map_err(|err| err.to_string())
    });
    let work = {
        let cx = cx.to_async();
        async move {
            let path = work.await;
            cx.update_global::<Files, _>(|files, _| files.end());
            path
        }
    };
    change(failed, work, cx);
}

/// Hold the entry, and go to the start page to choose a folder for it.
fn hold(entry: &Arc<Entry>, moves: bool) -> Action {
    let held = Held {
        entry: entry.clone(),
        moves,
    };
    let icon = held.icon();
    let (title, key) = match moves {
        true => ("Move To…", "f6"),
        false => ("Copy To…", "f5"),
    };
    Action::new(title, move |_, cx| {
        cx.update_global::<Files, _>(|files, _| {
            files.changed = None;
            files.held = Some(held.clone());
        });
        Outcome::push(cx.new(|cx| FilesModule::new(None, None, cx)))
    })
    .icon(icon)
    .shortcut(key)
}

fn create_folder(dir: PathBuf, name: String) -> Action {
    Action::new("Create Folder", move |_, cx| {
        let (dir, name) = (dir.clone(), name.clone());
        let path = dir.join(&name);
        let page = cx.new(|cx| FilesModule {
            creating: true,
            ..FilesModule::new(Some(path), None, cx)
        });
        let made = page.downgrade();
        let failed = format!("Could not create “{}”", files::shown(&name));
        let work = cx.background_spawn(async move { files::create_folder(&dir, &name) });
        let work = {
            let mut cx = cx.to_async();
            async move {
                let path = work.await.map_err(|err| err.to_string());
                made.update(&mut cx, |page, _| page.creating = false).ok();
                path.map(Some)
            }
        };
        change(failed, work, cx);
        Outcome::push(page)
    })
    .icon(IconName::FolderPlus)
}

fn show_in_folder(dir: PathBuf, file: PathBuf) -> Action {
    Action::new("Show in Folder", move |_, cx| {
        Outcome::push(cx.new(|cx| FilesModule::new(Some(dir.clone()), Some(file.clone()), cx)))
    })
    .icon(IconName::FolderOpen)
}

/// What Enter does. No program opens a special file or a broken link.
fn main_action(entry: &Entry) -> Option<Action> {
    let path = entry.path.clone();
    let failed = format!("Could not open “{}”", entry.name);
    match entry.kind {
        Kind::Folder => Some(Action::push("Browse", move |cx| {
            check(path.clone(), failed.clone(), cx, |_| {});
            FilesModule::new(Some(path.clone()), None, cx)
        })),
        Kind::File => Some(open(path)),
        Kind::Other => None,
    }
}

fn open(path: PathBuf) -> Action {
    Action::new("Open", move |_, _| {
        process::open(&path);
        Outcome::Close
    })
    .icon(IconName::ExternalLink)
}

/// The actions of the entry itself. `away` is an entry that shows out of its
/// folder.
fn own_actions(entry: &Arc<Entry>, away: bool) -> Vec<Action> {
    let path = &entry.path;
    let folder = entry.kind == Kind::Folder;
    let mut actions: Vec<Action> = main_action(entry).into_iter().collect();
    if folder {
        actions.push(open(path.clone()).title("Open Folder"));
    } else {
        if let Some(parent) = path.parent().filter(|_| away) {
            actions.push(show_in_folder(parent.to_path_buf(), path.clone()));
        }
        if entry.kind == Kind::File {
            let with = path.clone();
            actions.push(
                Action::push("Open With…", move |cx| OpenWith::new(with.clone(), cx))
                    .shortcut("ctrl-o"),
            );
        }
    }
    let text = path
        .to_str()
        .map_or_else(|| files::to_uri(path), Into::into);
    actions.push(
        Action::copy(text)
            .title("Copy Path")
            .shortcut("ctrl-shift-c"),
    );
    if entry.kind == Kind::File {
        actions.push(copy_file(entry.clone()));
    }
    let dir = if folder { Some(&**path) } else { path.parent() };
    if let Some(dir) = dir.map(Path::to_path_buf) {
        let failed = format!("Could not open “{}”", entry.name);
        let path = path.clone();
        actions.push(
            Action::new("Open in Terminal", move |_, cx| {
                let dir = dir.clone();
                check(path.clone(), failed.clone(), cx, move |cx| {
                    open_terminal_in(&dir, cx)
                });
                Outcome::Close
            })
            .icon(IconName::Terminal),
        );
    }
    actions.push(hold(entry, false));
    if !entry.protected {
        actions.push(hold(entry, true));
        let renamed = path.clone();
        actions.push(
            Action::new("Rename…", move |_, cx| {
                let page = Rename::new(renamed.clone());
                let name = page.name.clone();
                Outcome::push_with_input(cx.new(|_| page), name)
            })
            .icon(IconName::Pencil)
            .shortcut("f2"),
        );
        actions.push(trash(entry.clone()));
    }
    actions
}

fn copy_file(entry: Arc<Entry>) -> Action {
    Action::new("Copy File", move |_, cx| {
        let failed = format!("Could not copy “{}”", entry.name);
        let path = entry.path.clone();
        let work = on_tokio(async move {
            let copied = clipboard::copy_file(&path).await;
            copied.map(|()| None).map_err(|err| err.to_string())
        });
        change(failed, work, cx);
        Outcome::Close
    })
    .icon(IconName::Copy)
}

fn trash(entry: Arc<Entry>) -> Action {
    Action::new("Move to Trash", move |_, cx| {
        let failed = format!("Could not move “{}” to the trash", entry.name);
        let path = entry.path.clone();
        let work = on_tokio(async move {
            let trashed = files::trash(&path).await;
            trashed.map(|()| None).map_err(|err| err.to_string())
        });
        change(failed, work, cx);
        Outcome::Stay
    })
    .icon(IconName::Trash)
    .shortcut("ctrl-shift-d")
    .destructive()
    .confirm()
}

/// The preview of the last inspected row.
#[derive(Default)]
struct Shown {
    of: Option<(PathBuf, Option<SystemTime>, bool)>,
    found: Option<Result<Preview, String>>,
    /// A read of another row stops here.
    _read: Option<Task<()>>,
}

impl Shown {
    /// The inspector builds during a render, so the read runs in the background
    /// and then notifies the page.
    fn read(this: &Rc<RefCell<Self>>, entry: &Entry, page: &WeakEntity<FilesModule>, cx: &App) {
        let hidden = cx.global::<Files>().hidden;
        let of = Some((entry.path.clone(), entry.modified, hidden));
        if this.borrow().of == of {
            return;
        }
        let path = entry.path.clone();
        let read = cx.background_spawn(async move { files::preview(&path, hidden) });
        let (shown, page) = (Rc::downgrade(this), page.clone());
        let task = cx.spawn(async move |cx| {
            let found = read.await.map_err(|err| reason(&err));
            if let Some(shown) = shown.upgrade() {
                shown.borrow_mut().found = Some(found);
            }
            page.update(cx, |_, cx| cx.notify()).ok();
        });
        *this.borrow_mut() = Self {
            of,
            found: None,
            _read: Some(task),
        };
    }
}

fn inspector(
    entry: &Entry,
    place: Option<PlaceKind>,
    shown: &Rc<RefCell<Shown>>,
    page: &WeakEntity<FilesModule>,
    cx: &App,
) -> Inspector {
    Shown::read(shown, entry, page, cx);
    let shown = shown.borrow();
    let found = shown.found.as_ref();
    let lead = lead(entry, place, page.entity_id());
    let hero = match found {
        _ if is_image(entry) => Hero::Image(lead),
        Some(Ok(Preview::Text(text))) => Hero::Text(text.clone().into()),
        _ => Hero::App(lead),
    };
    let mut inspector = Inspector::new(entry.name.clone())
        .hero(hero)
        .fact("Kind", kind(entry));
    if entry.kind == Kind::File {
        inspector = inspector.fact("Size", format::bytes(entry.size));
    }
    if let Some(at) = entry.modified {
        inspector = inspector.fact("Modified", format::relative_ago(at));
    }
    if let Some(parent) = entry.path.parent() {
        inspector = inspector.fact("Folder", tilde(parent));
    }
    if let Some(target) = &entry.link {
        inspector = inspector.fact("Target", tilde(target));
    }
    match found {
        Some(Err(why)) => inspector.subtitle(why.clone()),
        Some(Ok(Preview::Private)) => inspector.subtitle("Private file"),
        Some(Ok(Preview::Folder { count, first })) => {
            let rows = first.iter().map(|entry| {
                let row = RelatedRow::new(entry.name.clone()).lead(self::lead(
                    entry,
                    None,
                    page.entity_id(),
                ));
                main_action(entry).into_iter().fold(row, RelatedRow::action)
            });
            let contents = Related::new("Contents").count(count.to_string());
            inspector.related(contents.rows(rows))
        }
        _ => inspector,
    }
}

#[cfg(test)]
mod tests;
