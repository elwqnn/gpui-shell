//! The rows of a query. All of it reads the disk or ranks many names, so it
//! runs on the background executor.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use services::files::{self, Entry, PlaceKind, Walk};

use crate::launcher::matcher::Ranker;

pub const ROWS: usize = 200;
const RECENT: usize = 20;

/// Every entry of a folder, in the order of the pages.
pub type Listing = Option<(PathBuf, Arc<Vec<Entry>>)>;

#[derive(Default)]
pub struct Rows {
    pub query: String,
    pub places: Vec<(PlaceKind, Arc<Entry>)>,
    /// From the folder of the page, or of a typed path.
    pub here: Vec<Arc<Entry>>,
    /// From other folders: the recent files, or the search below.
    pub away: Vec<Arc<Entry>>,
    /// How many there are, shown or not.
    pub total: usize,
    pub partial: bool,
    /// The hidden entries that do not show, with no filter.
    pub concealed: usize,
    pub new_folder: bool,
    /// Why the folder does not list.
    pub reason: Option<String>,
}

pub struct Find {
    pub query: String,
    /// The folder of the page.
    pub dir: Option<PathBuf>,
    pub by_date: bool,
    pub hidden: bool,
    pub listing: Listing,
    /// The names below a root, once the walk ends.
    pub walk: Option<(PathBuf, Arc<Walk>)>,
    /// This one shows, even hidden, past [`ROWS`] or without a match.
    pub select: Option<PathBuf>,
}

/// The folder and the filter of a query that is a path.
pub fn typed_path(query: &str) -> Option<(PathBuf, &str)> {
    if query == "~" {
        return Some((files::home()?, ""));
    }
    if !query.starts_with('/') && !query.starts_with("~/") {
        return None;
    }
    let (dir, name) = query.split_at(query.rfind('/')? + 1);
    Some((ui::expand_home(dir), name))
}

pub fn reason(err: &io::Error) -> String {
    match err.kind() {
        io::ErrorKind::NotFound => "It does not exist".into(),
        io::ErrorKind::PermissionDenied => "You have no access to it".into(),
        io::ErrorKind::NotADirectory => "It is not a folder".into(),
        _ => err.to_string(),
    }
}

impl Find {
    /// Stops early when `go_on` fails: its rows are then worth nothing.
    pub fn run(self, go_on: impl Fn() -> bool) -> (Rows, Listing) {
        let mut rows = Rows {
            query: self.query.clone(),
            ..Default::default()
        };
        let typed = typed_path(&self.query);
        let is_path = typed.is_some();
        let (dir, filter) = match typed {
            Some((dir, name)) => (Some(dir), name),
            None => (self.dir.clone(), &*self.query),
        };
        let mut ranker = Ranker::default();
        let mut listing = None;
        if let Some(dir) = dir {
            let entries = match self.listing.clone() {
                Some((listed, entries)) if listed == dir => entries,
                _ => match self.list(&dir) {
                    Ok(entries) => Arc::new(entries),
                    Err(err) => {
                        rows.reason = Some(reason(&err));
                        return (rows, None);
                    }
                },
            };
            let hidden = self.hidden || filter.starts_with('.');
            let shows = |e: &&Entry| hidden || !e.hidden || Some(&e.path) == self.select.as_ref();
            let seen: Vec<&Entry> = entries.iter().filter(shows).collect();
            if filter.is_empty() {
                rows.concealed = entries.len() - seen.len();
            }
            rows.new_folder = !is_path
                && files::valid_name(filter).is_ok()
                && !entries
                    .iter()
                    .any(|e| e.path.file_name() == Some(filter.as_ref()));
            let names = seen
                .iter()
                .map(|e| Path::new(e.path.file_name().unwrap_or_default()))
                .take_while(|_| go_on());
            let mut found: Vec<&Entry> = ranker
                .rank_paths(filter, names)
                .into_iter()
                .map(|found| seen[found.index])
                .collect();
            let selected = |e: &&Entry| Some(&e.path) == self.select.as_ref();
            match found.iter().position(selected) {
                Some(ix) if ix >= ROWS => found.swap(ROWS - 1, ix),
                Some(_) => {}
                // A new name can leave the filter.
                None => found
                    .splice(0..0, seen.iter().copied().filter(selected))
                    .for_each(drop),
            }
            rows.total = found.len();
            found.truncate(ROWS);
            rows.here = found.into_iter().cloned().map(Arc::new).collect();
            listing = Some((dir, entries));
        } else if filter.is_empty() {
            rows.places = places();
            rows.away = files::recent(RECENT).into_iter().map(Arc::new).collect();
            rows.total = rows.places.len() + rows.away.len();
        }
        if let Some((root, walk)) = &self.walk
            && !is_path
            && !filter.is_empty()
        {
            // The folder of the page has its own section.
            let far = |path: &Path| self.dir.is_none() || path.components().nth(1).is_some();
            let paths = walk.hits.iter().map(|hit| &**hit);
            let paths: Vec<&Path> = paths.filter(|path| far(path)).collect();
            let found = ranker.rank_paths(filter, paths.iter().copied().take_while(|_| go_on()));
            rows.total += found.len();
            rows.partial = walk.partial;
            let best = found.iter().map(|found| root.join(paths[found.index]));
            let best: Vec<PathBuf> = best.take(ROWS - rows.here.len()).collect();
            let shows =
                |path: &&PathBuf| best.contains(path) || rows.here.iter().any(|e| e.path == **path);
            let renamed = self.select.iter().filter(|path| path.starts_with(root));
            let renamed: Vec<PathBuf> = renamed.filter(|path| !shows(path)).cloned().collect();
            rows.away = files::entries(renamed.into_iter().chain(best))
                .map(Arc::new)
                .collect();
        }
        (rows, listing)
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let mut entries = files::list(dir)?;
        match self.by_date {
            true => files::sort_by_date(&mut entries),
            false => files::sort_by_name(&mut entries),
        }
        Ok(entries)
    }
}

fn places() -> Vec<(PlaceKind, Arc<Entry>)> {
    let places = files::places();
    let paths: Vec<_> = places.iter().map(|place| place.path.clone()).collect();
    let mut entries = files::entries(paths).peekable();
    let places = places.into_iter().filter_map(|place| {
        let entry = entries.next_if(|entry| entry.path == place.path)?;
        let name = place.name;
        Some((place.kind, Arc::new(Entry { name, ..entry })))
    });
    places.collect()
}
