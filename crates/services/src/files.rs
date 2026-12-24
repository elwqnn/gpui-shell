//! The folders and files of the user. All of it blocks on the disk, so none of
//! it runs on the UI thread. The name of a file is untrusted and private: it
//! goes to a program as an argument, and to no log.

use std::cmp::Reverse;
use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rustix::fs::{CWD, OFlags, RenameFlags, renameat_with};
use rustix::io::Errno;

use crate::extensions::{self, visible};
use crate::process;

mod transfer;

pub use transfer::{copy_into, move_into};

/// Folders of generated files, which hold no name that a person looks for.
const SKIPPED: &[&str] = &["node_modules", "target", "__pycache__", "venv"];
/// Marks a folder that a program can make again.
const CACHE_TAG: &str = "CACHEDIR.TAG";
const MAX_WALKED: usize = 200_000;
const MAX_NAME: usize = 255;
const MAX_TEXT: u64 = 4096;
const MAX_RECENT: u64 = 4 << 20;
/// Entries of a [`Preview::Folder`].
const PREVIEWED: usize = 8;
const USER_DIRS: &[&str] = &[
    "XDG_DESKTOP_DIR",
    "XDG_DOWNLOAD_DIR",
    "XDG_DOCUMENTS_DIR",
    "XDG_PICTURES_DIR",
    "XDG_MUSIC_DIR",
    "XDG_VIDEOS_DIR",
    "XDG_PROJECTS_DIR",
    "XDG_PUBLICSHARE_DIR",
    "XDG_TEMPLATES_DIR",
];
const DRIVES: &[&str] = &["/run/media", "/media", "/mnt"];
const TRASH_TIME: Duration = Duration::from_secs(120);
const INFO_TIME: Duration = Duration::from_secs(5);
const MAX_OUTPUT: usize = 64 * 1024;
const CONTENT_TYPE: &str = "standard::content-type";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
    /// A FIFO, a socket, a device or a broken link.
    Other,
}

/// No `Debug`: a log must not hold a name.
#[derive(Clone)]
pub struct Entry {
    pub path: PathBuf,
    /// For display only.
    pub name: String,
    /// The kind, size and date of a link are the ones of its target.
    pub kind: Kind,
    pub link: Option<PathBuf>,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
    /// The shell does not rename it or move it to the trash.
    pub protected: bool,
}

/// `text` for display: no control character, and no byte that is not UTF-8.
pub fn shown(text: impl AsRef<OsStr>) -> String {
    extensions::shown(&text.as_ref().to_string_lossy(), usize::MAX)
}

/// The entries of `dir`, in no order.
pub fn list(dir: &Path) -> io::Result<Vec<Entry>> {
    let guarded = guarded();
    let resolved = dir.canonicalize()?;
    let mut entries = Vec::new();
    for found in fs::read_dir(dir)? {
        let found = found?;
        let own = match found.metadata() {
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            own => own.ok(),
        };
        let protected = guarded.contains(&resolved.join(found.file_name()));
        entries.push(entry(found.path(), own, protected));
    }
    Ok(entries)
}

/// The entries at `paths`, without the ones that are gone.
pub fn entries(paths: impl IntoIterator<Item = PathBuf>) -> impl Iterator<Item = Entry> {
    let guarded = guarded();
    paths.into_iter().filter_map(move |path| {
        let own = path.symlink_metadata().ok()?;
        let protected = is_guarded(&path, &guarded);
        Some(entry(path, Some(own), protected))
    })
}

/// `own` is the metadata of `path` itself, or `None` when the folder gives none.
fn entry(path: PathBuf, own: Option<Metadata>, protected: bool) -> Entry {
    let is_link = own.as_ref().is_some_and(Metadata::is_symlink);
    let link = is_link.then(|| fs::read_link(&path).ok()).flatten();
    let meta = match is_link {
        true => fs::metadata(&path).ok().or(own),
        false => own,
    };
    let name = path.file_name().unwrap_or(path.as_os_str());
    Entry {
        name: shown(name),
        kind: match &meta {
            Some(meta) if meta.is_dir() => Kind::Folder,
            Some(meta) if meta.is_file() => Kind::File,
            _ => Kind::Other,
        },
        link,
        size: meta.as_ref().map_or(0, Metadata::len),
        modified: meta.and_then(|meta| meta.modified().ok()),
        hidden: is_hidden(name),
        protected,
        path,
    }
}

fn is_hidden(name: &OsStr) -> bool {
    name.as_bytes().starts_with(b".")
}

/// Folders first, without case, and `a2` before `a10`.
pub fn sort_by_name(entries: &mut [Entry]) {
    entries.sort_by_cached_key(|entry| {
        let is_file = entry.kind != Kind::Folder;
        (is_file, natural_key(&entry.name), entry.path.clone())
    });
}

/// The newest first.
pub fn sort_by_date(entries: &mut [Entry]) {
    entries.sort_by_cached_key(|entry| (Reverse(entry.modified), natural_key(&entry.name)));
}

/// `name` in lower case, with its length before each number, so that the order
/// of two keys is the natural one.
fn natural_key(name: &str) -> String {
    let name = name.to_lowercase();
    let mut key = String::with_capacity(name.len() + 8);
    let mut rest = name.as_str();
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (text, from) = rest.split_at(start);
        let end = from.find(|c: char| !c.is_ascii_digit());
        let (number, after) = from.split_at(end.unwrap_or(from.len()));
        let number = number.trim_start_matches('0');
        key.push_str(text);
        key.push('0');
        key.extend(char::from_u32(number.len() as u32));
        key.push_str(number);
        rest = after;
    }
    key + rest
}

/// What [`walk`] found.
pub struct Walk {
    /// Below the root.
    pub hits: Vec<Box<Path>>,
    /// It stopped before the end.
    pub partial: bool,
}

/// The names below `root`, the closest first, while `go_on` holds. It stays on
/// the file system of `root`, follows no link, and leaves out caches, and
/// hidden names unless `hidden`.
pub fn walk(root: &Path, hidden: bool, go_on: impl Fn() -> bool) -> io::Result<Walk> {
    walk_up_to(MAX_WALKED, root, hidden, go_on)
}

fn walk_up_to(max: usize, root: &Path, hidden: bool, go_on: impl Fn() -> bool) -> io::Result<Walk> {
    let device = fs::metadata(root)?.dev();
    let mut hits = Vec::new();
    let mut folders = VecDeque::from([PathBuf::new()]);
    let mut walked = 0;
    'folders: while let Some(folder) = folders.pop_front() {
        let is_root = folder.as_os_str().is_empty();
        let (known, queued) = (hits.len(), folders.len());
        if !is_root {
            hits.push(folder.as_path().into());
        }
        let found = match fs::read_dir(root.join(&folder)) {
            Err(err) if is_root => return Err(err),
            found => found.into_iter().flatten().flatten(),
        };
        for found in found {
            if walked == max || !go_on() {
                return Ok(Walk {
                    hits,
                    partial: true,
                });
            }
            walked += 1;
            let name = found.file_name();
            if name == CACHE_TAG && !is_root {
                hits.truncate(known);
                folders.truncate(queued);
                continue 'folders;
            }
            let Ok(kind) = found.file_type() else {
                continue;
            };
            let skipped = kind.is_dir() && SKIPPED.iter().any(|skipped| name == *skipped);
            if skipped || (!hidden && is_hidden(&name)) {
                continue;
            }
            let path = folder.join(&name);
            if kind.is_dir() && found.metadata().is_ok_and(|meta| meta.dev() == device) {
                folders.push_back(path);
                continue;
            }
            hits.push(path.into());
        }
    }
    Ok(Walk {
        hits,
        partial: false,
    })
}

pub enum Preview {
    /// The first entries by name, and the number of all.
    Folder {
        count: usize,
        first: Vec<Entry>,
    },
    /// The start of a text.
    Text(String),
    /// A file that only its owner can read, or a `.env` file.
    Private,
    Nothing,
}

/// `hidden` counts the hidden entries of a folder too.
pub fn preview(path: &Path, hidden: bool) -> io::Result<Preview> {
    let meta = fs::metadata(path)?;
    if meta.is_dir() {
        let mut first = list(path)?;
        first.retain(|entry| hidden || !entry.hidden);
        sort_by_name(&mut first);
        let count = first.len();
        first.truncate(PREVIEWED);
        return Ok(Preview::Folder { count, first });
    }
    if !meta.is_file() {
        return Ok(Preview::Nothing);
    }
    let is_env = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        name.as_bytes().starts_with(b".env")
    };
    if is_private(&meta) || is_env(path) || is_env(&path.canonicalize()?) {
        return Ok(Preview::Private);
    }
    let (file, meta) = open_regular(path)?;
    if is_private(&meta) {
        return Ok(Preview::Private);
    }
    let mut bytes = Vec::new();
    file.take(MAX_TEXT).read_to_end(&mut bytes)?;
    Ok(text_start(&bytes).map_or(Preview::Nothing, Preview::Text))
}

fn is_private(meta: &Metadata) -> bool {
    meta.mode() & 0o077 == 0
}

/// `bytes` as text, without a character that the limit cut.
fn text_start(bytes: &[u8]) -> Option<String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) if err.error_len().is_none() && bytes.len() as u64 == MAX_TEXT => {
            std::str::from_utf8(&bytes[..err.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    let keep = |c| match c {
        '\n' | '\t' => Some(c),
        '\r' => None,
        c => visible(c),
    };
    let is_text = !text.is_empty() && !text.contains('\0');
    is_text.then(|| text.chars().filter_map(keep).collect())
}

/// Open the regular file `path` to read it. A FIFO cannot block it.
pub(crate) fn open_regular(path: &Path) -> io::Result<(File, Metadata)> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    match meta.is_file() {
        true => Ok((file, meta)),
        false => Err(io::Error::new(ErrorKind::InvalidInput, "Not a file")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlaceKind {
    Home,
    /// A folder of `user-dirs.dirs`.
    User,
    Drive,
}

#[derive(Clone)]
pub struct Place {
    pub path: PathBuf,
    /// For display only.
    pub name: String,
    pub kind: PlaceKind,
}

/// The home folder, the user folders that exist, then the mounted drives.
pub fn places() -> Vec<Place> {
    places_with(&mount_points())
}

fn places_with(mounts: &[PathBuf]) -> Vec<Place> {
    let home = home();
    let user_dirs = home.as_deref().map(user_dirs).unwrap_or_default();
    places_in(home.as_deref(), &user_dirs, mounts)
}

fn places_in(home: Option<&Path>, user_dirs: &str, mounts: &[PathBuf]) -> Vec<Place> {
    let user = home.into_iter().flat_map(|home| {
        let named = |key| user_dir(user_dirs, key, home);
        USER_DIRS
            .iter()
            .filter_map(move |key| named(key))
            .filter(move |dir| dir != home && dir.is_absolute() && dir.is_dir())
    });
    let drives = mounts.iter().filter(|mount| {
        let is_below = |root: &&str| mount.starts_with(root) && **mount != Path::new(root);
        DRIVES.iter().any(is_below) || **mount == Path::new("/mnt")
    });
    let mut seen = HashSet::new();
    let home = home.map(|home| (PlaceKind::Home, home.to_owned()));
    home.into_iter()
        .chain(user.map(|dir| (PlaceKind::User, dir)))
        .chain(drives.map(|mount| (PlaceKind::Drive, mount.clone())))
        .filter(|(_, path)| seen.insert(path.clone()))
        .map(|(kind, path)| Place {
            name: match kind {
                PlaceKind::Home => "Home".into(),
                _ => shown(path.file_name().unwrap_or(path.as_os_str())),
            },
            kind,
            path,
        })
        .collect()
}

/// `$HOME`, when it is absolute.
pub fn home() -> Option<PathBuf> {
    absolute("HOME")
}

/// `$XDG_DATA_HOME`, else `~/.local/share`.
pub(crate) fn data_home() -> Option<PathBuf> {
    absolute("XDG_DATA_HOME").or_else(|| Some(home()?.join(".local/share")))
}

fn absolute(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// The text of `user-dirs.dirs`, for [`user_dir`].
pub(crate) fn user_dirs(home: &Path) -> String {
    let config = absolute("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default()
}

pub(crate) fn user_dir(user_dirs: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let value = user_dirs
        .lines()
        .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))?
        .trim_matches('"');
    Some(match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    })
}

fn mount_points() -> Vec<PathBuf> {
    mounted(&fs::read("/proc/self/mountinfo").unwrap_or_default())
}

fn mounted(mountinfo: &[u8]) -> Vec<PathBuf> {
    mountinfo
        .split(|byte| *byte == b'\n')
        .filter_map(|line| line.split(|byte| *byte == b' ').nth(4))
        .map(|path| to_path(decode(path, b'\\', 3, 8)))
        .collect()
}

/// True for `/`, the home folder, a place and a mount point: the shell does not
/// rename them or move them to the trash.
fn protected(path: &Path) -> bool {
    is_guarded(path, &guarded())
}

fn guarded() -> HashSet<PathBuf> {
    // No drive among them: to resolve one that does not answer hangs.
    let places = places_with(&[]).into_iter().map(|place| place.path);
    guarded_in(places, mount_points())
}

/// `places` with their links resolved, but a place that is a link stays too.
fn guarded_in(places: impl Iterator<Item = PathBuf>, mounts: Vec<PathBuf>) -> HashSet<PathBuf> {
    places
        .flat_map(|place| [place.canonicalize().ok(), Some(resolved(&place))])
        .flatten()
        .chain(mounts)
        .collect()
}

fn is_guarded(path: &Path, guarded: &HashSet<PathBuf>) -> bool {
    path.file_name().is_none() || guarded.contains(&resolved(path))
}

/// `path` with the links of its folder resolved, but not its own.
fn resolved(path: &Path) -> PathBuf {
    let folder = path.parent().and_then(|folder| folder.canonicalize().ok());
    match (folder, path.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => path.to_owned(),
    }
}

/// The newest files that the applications opened and that still exist.
pub fn recent(limit: usize) -> Vec<Entry> {
    let mut bytes = Vec::new();
    let read = data_home()
        .and_then(|data| open_regular(&data.join("recently-used.xbel")).ok())
        .and_then(|(file, _)| file.take(MAX_RECENT).read_to_end(&mut bytes).ok());
    if read.is_none() {
        return Vec::new();
    }
    entries(recent_in(&String::from_utf8_lossy(&bytes)))
        .filter(|entry| entry.kind == Kind::File)
        .take(limit)
        .collect()
}

/// The local paths of an XBEL file, the newest first. A bookmark that its
/// application keeps for itself stays out.
fn recent_in(xbel: &str) -> Vec<PathBuf> {
    let mut found: Vec<_> = xbel
        .split("<bookmark ")
        .skip(1)
        .filter(|bookmark| !bookmark.contains("<bookmark:private"))
        .filter_map(|bookmark| {
            let path = from_uri(&unescape(attribute(bookmark, "href")?))?;
            Some((attribute(bookmark, "modified").unwrap_or_default(), path))
        })
        .collect();
    // The dates are ISO 8601 in UTC.
    found.sort_by_key(|(modified, _)| Reverse(*modified));
    let mut seen = HashSet::new();
    let paths = found.into_iter().map(|(_, path)| path);
    paths.filter(|path| seen.insert(path.clone())).collect()
}

/// The raw value of an attribute, in the text after the name of its element.
fn attribute<'a>(mut element: &'a str, wanted: &str) -> Option<&'a str> {
    loop {
        let (name, rest) = element.trim_start().split_once('=')?;
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (value, rest) = rest[1..].split_once(quote)?;
        if name == wanted {
            return Some(value);
        }
        element = rest;
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut parts = text.split('&');
    out.extend(parts.next());
    for part in parts {
        let known = part.split_once(';').and_then(|(entity, rest)| {
            let c = match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let code = entity.strip_prefix('#')?;
                    let code = match code.strip_prefix('x') {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => code.parse(),
                    };
                    char::from_u32(code.ok()?)?
                }
            };
            Some((c, rest))
        });
        let (c, rest) = known.unwrap_or(('&', part));
        out.push(c);
        out.push_str(rest);
    }
    out
}

/// `path` as a `file://` URI, in ASCII.
pub fn to_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                uri.push(char::from(*byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// The path of a `file://` URI of this computer.
pub fn from_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    path.starts_with('/').then(|| percent_decoded(path))
}

/// An escape that is not valid stays as it is.
pub(crate) fn percent_decoded(text: &str) -> PathBuf {
    to_path(decode(text.as_bytes(), b'%', 2, 16))
}

fn to_path(bytes: Vec<u8>) -> PathBuf {
    std::ffi::OsString::from_vec(bytes).into()
}

/// Replace each `mark` and its `digits` with their byte.
fn decode(mut from: &[u8], mark: u8, digits: usize, radix: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(from.len());
    while let [byte, rest @ ..] = from {
        let code = rest
            .get(..digits)
            .filter(|code| *byte == mark && code.iter().all(u8::is_ascii_hexdigit))
            .and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, radix).ok());
        out.push(code.unwrap_or(*byte));
        from = match code {
            Some(_) => &rest[digits..],
            None => rest,
        };
    }
    out
}

/// Or why no file can have `name`.
pub fn valid_name(name: impl AsRef<OsStr>) -> Result<(), &'static str> {
    match name.as_ref().as_bytes() {
        b"" => Err("The name is empty"),
        b"." | b".." => Err("This name is reserved"),
        name if name.len() > MAX_NAME => Err("The name is too long"),
        name if name.contains(&b'/') => Err("A name cannot hold a slash"),
        name if name.contains(&0) => Err("A name cannot hold a NUL character"),
        _ => Ok(()),
    }
}

/// Give `path` a new name in its folder, and return the new path. It never
/// replaces a file.
pub fn rename(path: &Path, new_name: impl AsRef<OsStr>) -> io::Result<PathBuf> {
    let new_name = new_name.as_ref();
    let to = named(path.parent().unwrap_or(path), new_name)?;
    if protected(path) {
        return Err(refused("The shell does not rename this folder"));
    }
    let name = path.file_name().unwrap_or_default();
    // Without a slash at the end, which would follow a link.
    let from = path.with_file_name(name);
    if name == new_name {
        return Ok(to);
    }
    let moved = match move_new(&from, &to) {
        Err(Errno::EXIST) if is_same_but_case(&from, &to) => change_case(&from, &to),
        moved => moved,
    };
    moved.map(|()| to).map_err(|err| match err {
        Errno::EXIST => exists(),
        // From the kernel for the flag, and from FAT for a character.
        Errno::INVAL | Errno::NOSYS => io::Error::new(
            ErrorKind::Unsupported,
            "This drive does not accept the name, or cannot protect a file with the same name",
        ),
        err => err.into(),
    })
}

fn move_new(from: &Path, to: &Path) -> rustix::io::Result<()> {
    renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)
}

/// True for the two names of one file on a drive that ignores case.
fn is_same_but_case(from: &Path, to: &Path) -> bool {
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    lower(from) == lower(to) && is_same(from, to)
}

/// True for two paths of one entry. It follows no link at the end of a path.
fn is_same(a: &Path, b: &Path) -> bool {
    matches!((a.symlink_metadata(), b.symlink_metadata()), (Ok(a), Ok(b)) if id(&a) == id(&b))
}

fn id(meta: &Metadata) -> (u64, u64) {
    (meta.dev(), meta.ino())
}

/// Through a name between the two, as the new name counts as taken.
fn change_case(from: &Path, to: &Path) -> rustix::io::Result<()> {
    let between = from.with_file_name(format!(".gpuishell-rename-{}", std::process::id()));
    move_new(from, &between)?;
    move_new(&between, to).inspect_err(|_| {
        let _ = move_new(&between, from);
    })
}

/// Make the folder `name` in `dir`, and return its path.
pub fn create_folder(dir: &Path, name: impl AsRef<OsStr>) -> io::Result<PathBuf> {
    let path = named(dir, name.as_ref())?;
    match fs::create_dir(&path) {
        Err(err) if err.kind() == ErrorKind::AlreadyExists => Err(exists()),
        made => made.map(|()| path),
    }
}

fn named(dir: &Path, name: &OsStr) -> io::Result<PathBuf> {
    valid_name(name).map_err(|reason| io::Error::new(ErrorKind::InvalidInput, reason))?;
    Ok(dir.join(name))
}

fn exists() -> io::Error {
    io::Error::new(ErrorKind::AlreadyExists, "This name exists already")
}

fn refused(reason: &'static str) -> io::Error {
    io::Error::new(ErrorKind::PermissionDenied, reason)
}

/// Move `path` to the trash with `gio`. A failure deletes nothing, and its text
/// does not name the file.
pub async fn trash(path: &Path) -> io::Result<()> {
    trash_with(tokio::process::Command::new("gio"), path).await
}

async fn trash_with(mut gio: tokio::process::Command, path: &Path) -> io::Result<()> {
    let checked = path.to_owned();
    if tokio::task::spawn_blocking(move || protected(&checked)).await? {
        return Err(refused("The shell does not move this folder to the trash"));
    }
    gio.args(["trash", "--"]).arg(path);
    let output = process::run_command("gio", gio, TRASH_TIME, MAX_OUTPUT).await;
    let output = output.map_err(|err| match err.kind() {
        ErrorKind::NotFound => io::Error::new(err.kind(), "`gio` is not installed"),
        _ => err,
    })?;
    match output.status.success() {
        true => Ok(()),
        false => Err(io::Error::other(
            reason(&output.stderr, path).unwrap_or_else(|| "The trash does not accept it".into()),
        )),
    }
}

/// The end of the last message of a program, when it does not name the file.
fn reason(stderr: &[u8], path: &Path) -> Option<String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    process::last_line(stderr)
        .and_then(|line| Some(shown(line.rsplit_once(": ")?.1)))
        .filter(|reason| !name.lines().any(|part| reason.contains(part)))
}

/// The MIME type of `path`, or `None` without `gio`.
pub async fn content_type(path: &Path) -> Option<String> {
    let mut gio = tokio::process::Command::new("gio");
    gio.args(["info", "-a", CONTENT_TYPE, "--"]).arg(path);
    let output = process::run_command("gio", gio, INFO_TIME, MAX_OUTPUT).await;
    content_type_in(&output.ok()?.stdout)
}

/// The attributes come after the path, which can hold a line that looks like one.
fn content_type_in(info: &[u8]) -> Option<String> {
    let info = String::from_utf8_lossy(info);
    let mut lines = info.lines().rev();
    let mime = lines.find_map(|line| line.trim().strip_prefix(CONTENT_TYPE)?.strip_prefix(": "))?;
    Some(mime.to_string())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use rustix::fs::{FileType, Mode, mknodat};

    use super::*;

    /// A new folder that goes away with the test.
    pub(super) struct Temp(pub(super) PathBuf);

    impl Temp {
        pub(super) fn new(name: &str) -> Self {
            Self::below(&std::env::temp_dir(), name)
        }

        pub(super) fn below(dir: &Path, name: &str) -> Self {
            let name = format!("gpuishell-files-{}-{name}", std::process::id());
            let dir = dir.join(name);
            fs::create_dir(&dir).unwrap();
            Self(dir.canonicalize().unwrap())
        }

        pub(super) fn file(&self, name: impl AsRef<Path>) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, path.as_os_str().as_bytes()).unwrap();
            path
        }

        pub(super) fn dir(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(&path).unwrap();
            path
        }

        pub(super) fn fifo(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            mknodat(CWD, &path, FileType::Fifo, Mode::from(0o644), 0).unwrap();
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn hostile_names() -> Vec<OsString> {
        let mut names: Vec<OsString> = [
            "a b",
            "it's",
            "say \"x\"",
            "-rf",
            "--help",
            "new\nline",
            "\u{202e}gpj.exe",
            "$(touch x)",
            "`id`",
            "100%",
            "%u %%",
            "a: b",
            "back\\slash",
            "é",
            "*",
        ]
        .map(OsString::from)
        .into();
        names.push(OsString::from_vec(b"bytes \xff\xc3".to_vec()));
        names
    }

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| &*entry.name).collect()
    }

    #[test]
    fn a_folder_lists_each_kind_of_entry() {
        let temp = Temp::new("list");
        temp.file("file");
        temp.file(".hidden");
        temp.dir("folder");
        temp.fifo("fifo");
        symlink("folder", temp.0.join("to-folder")).unwrap();
        symlink("gone", temp.0.join("broken")).unwrap();

        let mut found = list(&temp.0).unwrap();
        sort_by_name(&mut found);
        assert_eq!(
            names(&found),
            ["folder", "to-folder", ".hidden", "broken", "fifo", "file"]
        );
        let [folder, link, hidden, broken, fifo, file] = &found[..] else {
            unreachable!()
        };
        assert_eq!((folder.kind, &folder.link), (Kind::Folder, &None));
        assert_eq!(link.kind, Kind::Folder);
        assert_eq!(link.link.as_deref(), Some(Path::new("folder")));
        assert!(hidden.hidden && !file.hidden);
        assert_eq!(broken.kind, Kind::Other);
        assert_eq!(broken.link.as_deref(), Some(Path::new("gone")));
        assert_eq!(fifo.kind, Kind::Other);
        assert_eq!(file.size, file.path.as_os_str().len() as u64);
        assert!(file.modified.is_some());
        assert!(found.iter().all(|entry| !entry.protected));

        let gone = list(&temp.0.join("gone")).err().unwrap();
        assert_eq!(gone.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn a_hostile_name_lists_and_renames() {
        let temp = Temp::new("hostile");
        for name in hostile_names() {
            let path = temp.file(&name);
            let found = list(&temp.0).unwrap();
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].path, path);
            assert!(!found[0].name.contains(['\n', '\u{202e}']));
            assert_eq!(from_uri(&to_uri(&path)).as_ref(), Some(&path));
            let plain = rename(&path, "plain").unwrap();
            let back = rename(&plain, &name).unwrap();
            assert_eq!(back, path);
            fs::remove_file(back).unwrap();
        }
    }

    #[test]
    fn the_order_is_natural_or_by_date() {
        let temp = Temp::new("order");
        for name in [
            "a10",
            "A2",
            "a2b",
            "a 1",
            "b",
            "a02",
            "a99999999999999999999999",
        ] {
            temp.file(name);
        }
        temp.dir("z");
        let mut found = list(&temp.0).unwrap();
        sort_by_name(&mut found);
        assert_eq!(
            names(&found),
            [
                "z",
                "a 1",
                "A2",
                "a02",
                "a2b",
                "a10",
                "a99999999999999999999999",
                "b"
            ]
        );

        let old = SystemTime::now() - Duration::from_secs(60);
        for name in ["z", "a10"] {
            let file = File::open(temp.0.join(name)).unwrap();
            file.set_modified(old).unwrap();
        }
        let mut found = list(&temp.0).unwrap();
        sort_by_date(&mut found);
        assert_eq!(names(&found)[6..], ["a10", "z"]);
    }

    fn walked(root: &Path, hidden: bool) -> Vec<String> {
        let walk = walk(root, hidden, || true).unwrap();
        assert!(!walk.partial);
        let hits = walk.hits.iter();
        let mut paths: Vec<_> = hits.map(|hit| hit.to_str().unwrap().to_string()).collect();
        paths.sort();
        paths
    }

    #[test]
    fn a_walk_skips_hidden_names_caches_and_links() {
        let temp = Temp::new("walk");
        for name in [
            "a/b/c",
            "target/x",
            "node_modules/x",
            ".git/x",
            ".env",
            "cache/sub/x",
            "cache/CACHEDIR.TAG",
            "file/target",
        ] {
            temp.file(name);
        }
        symlink("..", temp.0.join("a/up")).unwrap();
        let shown = ["a", "a/b", "a/b/c", "a/up", "file", "file/target"];
        assert_eq!(walked(&temp.0, false), shown);
        assert_eq!(walked(&temp.0, true).len(), shown.len() + 3);
        assert_eq!(
            walked(&temp.0.join("cache"), false),
            ["CACHEDIR.TAG", "sub", "sub/x"]
        );
        assert!(walk(&temp.0.join("gone"), false, || true).is_err());
    }

    #[test]
    fn a_walk_stops_at_its_limit_and_on_request() {
        let temp = Temp::new("limit");
        for name in 0..20 {
            temp.file(name.to_string());
        }
        let cut = walk_up_to(19, &temp.0, false, || true).unwrap();
        assert!(cut.partial && cut.hits.len() == 19);
        assert!(!walk_up_to(20, &temp.0, false, || true).unwrap().partial);
        let stopped = walk(&temp.0, false, || false).unwrap();
        assert!(stopped.partial && stopped.hits.is_empty());
    }

    fn text_of(path: &Path) -> Option<String> {
        match preview(path, false).unwrap() {
            Preview::Text(text) => Some(text),
            _ => None,
        }
    }

    #[test]
    fn a_preview_shows_text_only_from_open_files() {
        let temp = Temp::new("preview");
        let write = |name: &str, bytes: &[u8]| {
            let path = temp.0.join(name);
            fs::write(&path, bytes).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            path
        };
        let text = write("text", "a\tb\r\n\u{202e}é\u{1b}".as_bytes());
        assert_eq!(text_of(&text).as_deref(), Some("a\tb\n é "));
        let long = write("long", "é".repeat(3000).as_bytes());
        assert_eq!(text_of(&long).unwrap().chars().count(), 2048);
        let cut = write("cut", format!("a{}", "é".repeat(3000)).as_bytes());
        assert_eq!(text_of(&cut).unwrap().chars().count(), 2048);
        for bytes in [&b""[..], b"a\0b", b"\xff\xfe", b"end \xc3"] {
            assert_eq!(text_of(&write("binary", bytes)), None);
        }

        let secret = write("secret", b"key");
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).unwrap();
        let env = write(".env.local", b"key");
        let link = temp.0.join("link");
        symlink(&env, &link).unwrap();
        for path in [&secret, &env, &link] {
            assert!(matches!(preview(path, false), Ok(Preview::Private)));
        }

        let fifo = temp.fifo("fifo");
        assert!(matches!(preview(&fifo, false), Ok(Preview::Nothing)));
        assert!(open_regular(&fifo).is_err());
        let device = preview(Path::new("/dev/zero"), false);
        assert!(matches!(device, Ok(Preview::Nothing)));
    }

    #[test]
    fn a_preview_of_a_folder_has_its_first_entries() {
        let temp = Temp::new("preview-folder");
        for name in 1..=12 {
            temp.file(name.to_string());
        }
        temp.file(".hidden");
        for (hidden, all) in [(false, 12), (true, 13)] {
            let Preview::Folder { count, first } = preview(&temp.0, hidden).unwrap() else {
                panic!("a folder");
            };
            assert_eq!((count, first.len()), (all, PREVIEWED));
        }
    }

    #[test]
    fn a_user_folder_comes_from_the_user_dirs() {
        let home = Path::new("/home/tester");
        let named = |text| user_dir(text, "XDG_PICTURES_DIR", home);
        assert_eq!(
            named("# x\nXDG_MUSIC_DIR=\"$HOME/Music\"\nXDG_PICTURES_DIR=\"$HOME/Images\"\n"),
            Some(home.join("Images"))
        );
        assert_eq!(
            named("XDG_PICTURES_DIR=\"/data/pics\""),
            Some("/data/pics".into())
        );
        assert_eq!(named(""), None);
        let both = "XDG_PICTURES_DIR=\"$HOME/Images\"\nXDG_VIDEOS_DIR=\"$HOME/Films\"\n";
        let videos = user_dir(both, "XDG_VIDEOS_DIR", home);
        assert_eq!(videos, Some(home.join("Films")));
    }

    const MOUNTS: &[u8] = b"\
22 1 0:20 / / rw,relatime shared:1 - ext4 /dev/a rw
23 22 0:21 / /proc rw - proc proc rw
24 22 0:22 / /run/media rw - tmpfs tmpfs rw
25 22 8:1 / /run/media/me/My\\040Disk\\134 rw - vfat /dev/b rw
26 22 8:2 / /mnt/data rw - ext4 /dev/c rw
27 22 8:3 / /mntx rw - ext4 /dev/d rw
";

    #[test]
    fn the_places_are_home_user_folders_and_drives() {
        let temp = Temp::new("places");
        temp.dir("Files");
        let user_dirs = "XDG_DOWNLOAD_DIR=\"$HOME/Gone\"\nXDG_DESKTOP_DIR=\"$HOME/\"\n\
            XDG_DOCUMENTS_DIR=\"$HOME/Files\"\nXDG_MUSIC_DIR=\"$HOME/Files\"\n";
        let mounts = mounted(MOUNTS);
        let places = places_in(Some(&temp.0), user_dirs, &mounts);
        let shown: Vec<_> = places
            .iter()
            .map(|place| (place.kind, &*place.name))
            .collect();
        assert_eq!(
            shown,
            [
                (PlaceKind::Home, "Home"),
                (PlaceKind::User, "Files"),
                (PlaceKind::Drive, "My Disk\\"),
                (PlaceKind::Drive, "data"),
            ]
        );
        assert_eq!(places[2].path, Path::new("/run/media/me/My Disk\\"));
    }

    #[test]
    fn the_shell_keeps_places_and_mount_points() {
        let temp = Temp::new("protected");
        let (home, disk) = (temp.dir("home"), temp.dir("disk/docs"));
        let file = temp.file("home/file");
        symlink(&disk, home.join("docs")).unwrap();
        symlink(&home, temp.0.join("way")).unwrap();
        let places = [home.clone(), home.join("docs")];
        let guarded = guarded_in(places.into_iter(), mounted(MOUNTS));
        for path in [
            Path::new("/"),
            Path::new("/proc"),
            Path::new("/mnt/data"),
            &home,
            &home.join("docs"),
            &temp.0.join("way/docs"),
            &disk,
            &home.join(".."),
        ] {
            assert!(is_guarded(path, &guarded), "{path:?}");
        }
        for path in [&file, &temp.0.join("way"), &temp.0.join("disk")] {
            assert!(!is_guarded(path, &guarded), "{path:?}");
        }
        assert!(protected(Path::new("/")) && protected(Path::new("/proc")));
        let refused = rename(Path::new("/proc"), "x").unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::PermissionDenied);
    }

    #[test]
    fn the_recent_files_are_local_and_the_newest_first() {
        let xbel = r#"<?xml version="1.0"?><xbel version="1.0">
  <bookmark href="file:///d/old%20one" added="2026-01-01T00:00:00Z" modified="2026-01-01T00:00:00Z">
    <info><metadata><mime:mime-type type="text/plain"/>
      <bookmark:applications><bookmark:application name="x" exec="x %u"/></bookmark:applications>
    </metadata></info>
  </bookmark>
  <bookmark modified='2026-03-01T00:00:00.5Z' href='file://localhost/d/a&amp;b&#39;&#x3c;&nope;%FF'></bookmark>
  <bookmark href="file:///d/old%20one" modified="2026-02-01T00:00:00Z"></bookmark>
  <bookmark href="file://other/d/x" modified="2026-04-01T00:00:00Z"></bookmark>
  <bookmark href="https://x.y/" modified="2026-04-01T00:00:00Z"></bookmark>
  <bookmark href="file:///d/private" modified="2026-04-01T00:00:00Z"><bookmark:private/></bookmark>
  <bookmark modified="2026-04-01T00:00:00Z"></bookmark>
  <bookmark href="file:///d/cut"#;
        let mut odd = b"/d/a&b'<&nope;".to_vec();
        odd.push(0xff);
        assert_eq!(recent_in(xbel), [to_path(odd), "/d/old one".into()]);
        for broken in [
            "",
            "<bookmark ",
            "<bookmark href=x>",
            "<bookmark href=\"\">",
        ] {
            assert!(recent_in(broken).is_empty());
        }
    }

    #[test]
    fn a_file_uri_keeps_each_byte() {
        let path = to_path(b"/a b/%2F#?\xff\n".to_vec());
        assert_eq!(to_uri(&path), "file:///a%20b/%252F%23%3F%FF%0A");
        assert_eq!(from_uri(&to_uri(&path)), Some(path));
        assert_eq!(from_uri("file:///100%"), Some("/100%".into()));
        assert_eq!(from_uri("file:///%+1%zz%é"), Some("/%+1%zz%é".into()));
        for other in ["https://x.y", "file://host/a", "file://", "/a", "file:a"] {
            assert_eq!(from_uri(other), None, "{other}");
        }
    }

    #[test]
    fn a_name_is_one_part_of_a_path() {
        let long = "é".repeat(128);
        for bad in ["", ".", "..", "a/b", "/", "a\0", &long] {
            assert!(valid_name(bad).is_err(), "{bad:?}");
            assert!(create_folder(Path::new("/gpuishell-none"), bad).is_err());
        }
        for good in ["...", " ", "-a", "a\n", &long[2..]] {
            assert!(valid_name(good).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn a_new_name_never_replaces_a_file() {
        let temp = Temp::new("rename");
        let (a, b) = (temp.file("a"), temp.file("b"));
        temp.dir("empty");
        for taken in ["b", "empty"] {
            let err = rename(&a, taken).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::AlreadyExists);
            let err = create_folder(&temp.0, taken).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::AlreadyExists);
        }
        assert_eq!(fs::read(&b).unwrap(), b.as_os_str().as_bytes());
        assert_eq!(rename(&a, "a").unwrap(), a);
        assert!(rename(&a, "../x").is_err());

        let upper = rename(&a, "A").unwrap();
        assert_eq!(upper, temp.0.join("A"));
        assert!(upper.exists() && !a.exists());

        symlink("b", temp.0.join("link")).unwrap();
        let link = rename(&temp.0.join("link"), "moved").unwrap();
        assert!(link.is_symlink() && b.exists());
        assert!(create_folder(&temp.0, "new").unwrap().is_dir());
    }

    #[test]
    fn a_change_of_case_keeps_both_names_of_one_file() {
        let temp = Temp::new("case");
        let (lower, upper) = (temp.file("a"), temp.0.join("A"));
        fs::hard_link(&lower, &upper).unwrap();
        let err = rename(&lower, "A").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::AlreadyExists);
        assert_eq!(list(&temp.0).unwrap().len(), 2);
        fs::remove_file(&upper).unwrap();
        change_case(&lower, &upper).unwrap();
        assert!(upper.exists() && !lower.exists());
    }

    /// `gio` with a trash of its own.
    fn own_gio(home: &Path) -> tokio::process::Command {
        let mut gio = tokio::process::Command::new("gio");
        gio.env("HOME", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("GIO_USE_VFS", "local")
            .env_remove("DBUS_SESSION_BUS_ADDRESS");
        gio
    }

    #[tokio::test]
    async fn the_trash_keeps_each_file() {
        let temp = Temp::new("trash");
        let trash = temp.0.join("data/Trash/files");
        for name in hostile_names() {
            let path = temp.file(Path::new("in").join(&name));
            trash_with(own_gio(&temp.0), &path).await.unwrap();
            assert!(!path.exists());
            assert_eq!(
                fs::read(trash.join(&name)).unwrap(),
                path.as_os_str().as_bytes()
            );
        }
        let target = temp.file("in/target");
        let link = temp.0.join("in/link");
        symlink("target", &link).unwrap();
        trash_with(own_gio(&temp.0), &link).await.unwrap();
        assert!(target.exists() && trash.join("link").is_symlink());
    }

    #[tokio::test]
    async fn a_failed_trash_deletes_nothing() {
        let temp = Temp::new("trash-fails");
        let path = temp.file("private name");
        fs::write(temp.0.join("data"), "no folder").unwrap();
        let err = trash_with(own_gio(&temp.0), &path).await.unwrap_err();
        assert!(!err.to_string().contains("private name"), "{err}");
        let missing = tokio::process::Command::new("gpuishell-no-such-program");
        let err = trash_with(missing, &path).await.unwrap_err();
        assert_eq!(err.to_string(), "`gio` is not installed");
        let err = trash(Path::new("/")).await.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::PermissionDenied);
        assert!(path.exists());
    }

    #[test]
    fn the_reason_of_the_trash_does_not_name_the_file() {
        let reason = |text: &str| reason(text.as_bytes(), Path::new("/d/my\nfile"));
        assert_eq!(
            reason("gio: file:///d/my%0Afile: Not found\n").as_deref(),
            Some("Not found")
        );
        assert_eq!(reason("gio: x: Unable to trash file my\nfile here"), None);
        assert_eq!(reason(""), None);
    }

    #[tokio::test]
    async fn the_content_type_comes_from_the_attributes() {
        let info = b"uri: file:///x\nlocal path: /x\n  standard::content-type: image/fake\n\
            attributes:\n  standard::content-type: text/plain\n";
        assert_eq!(content_type_in(info).as_deref(), Some("text/plain"));
        assert_eq!(content_type_in(b"attributes:\n"), None);

        let temp = Temp::new("type");
        for name in hostile_names() {
            assert!(content_type(&temp.file(&name)).await.is_some(), "{name:?}");
        }
        assert_eq!(content_type(&temp.0.join("gone")).await, None);
    }
}
