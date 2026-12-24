//! Applications service for managing installed desktop applications.
//!
//! This module provides functionality for scanning and launching desktop
//! applications from standard XDG directories.

pub mod icons;

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tracing::debug;

use crate::files::{data_home, to_uri};
use crate::process::sh_quoted;

/// Represents a desktop application entry.
#[derive(Debug, Clone)]
pub struct Application {
    /// Application name.
    pub name: String,
    /// Exec command.
    pub exec: String,
    /// Icon name or path.
    pub icon: Option<String>,
    /// Resolved icon filesystem path (for rendering).
    pub icon_path: Option<PathBuf>,
    /// Description or comment.
    pub description: Option<String>,
    /// Path to the desktop file.
    pub desktop_file: PathBuf,
    /// The `StartupWMClass` desktop-entry key, when present. Used to
    /// reliably match a running window's app_id/class back to this entry.
    pub startup_wm_class: Option<String>,
    pub categories: Vec<String>,
    /// Searched but not shown: `Keywords`, and the `Comment` or `GenericName`
    /// that `description` leaves out.
    pub keywords: Vec<String>,
    /// The types of file that it declares.
    pub mime_types: Vec<String>,
    /// It has no window of its own.
    pub terminal: bool,
}

/// The desktop file id (`firefox.desktop`) of a desktop file path or an id.
pub fn desktop_id(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

impl Application {
    /// The desktop file id of this entry.
    pub fn desktop_id(&self) -> String {
        desktop_id(&self.desktop_file.to_string_lossy()).to_string()
    }

    /// True when [`Target::File`] can start it: that opens no terminal.
    pub fn takes_file(&self) -> bool {
        !self.terminal && self.command(Some(Path::new("/"))).is_some()
    }

    /// The `Exec` line for `sh`, with `file` in the place of its field code and
    /// without the other codes. `None` when it has no safe place for `file`.
    fn command(&self, file: Option<&Path>) -> Option<OsString> {
        let mut out = OsString::with_capacity(self.exec.len());
        let mut placed = file.is_none();
        let mut quote = None;
        let mut chars = self.exec.chars();
        while let Some(c) = chars.next() {
            let mut buffer = [0; 4];
            let mut push = |c: char| out.push(&*c.encode_utf8(&mut buffer));
            match c {
                '\\' if quote != Some('\'') => {
                    push(c);
                    chars.next().into_iter().for_each(push);
                }
                '%' => match (chars.next(), file) {
                    (Some('%'), _) => push('%'),
                    // Inside quotes, the quotes of the name would end them.
                    (Some('f' | 'F' | 'u' | 'U'), Some(_)) if quote.is_some() => return None,
                    (Some('f' | 'F'), Some(file)) => {
                        out.push(sh_quoted(file));
                        placed = true;
                    }
                    (Some('u' | 'U'), Some(file)) => {
                        out.push(sh_quoted(to_uri(file)));
                        placed = true;
                    }
                    (Some('f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'i' | 'c' | 'k'), _) => {}
                    (other, _) => {
                        push('%');
                        other.into_iter().for_each(push);
                    }
                },
                _ => {
                    match quote {
                        Some(open) if open == c => quote = None,
                        None if matches!(c, '"' | '\'' | '`') => quote = Some(c),
                        _ => {}
                    }
                    push(c);
                }
            }
        }
        placed.then_some(out)
    }

    /// Get the icon name for lookup (without path or extension).
    pub fn icon_name(&self) -> Option<&str> {
        self.icon.as_ref().map(|i| {
            // If it's a path, extract just the filename without extension
            if i.contains('/') {
                std::path::Path::new(i)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(i)
            } else {
                i.as_str()
            }
        })
    }
}

/// What [`ApplicationsService::launch`] starts.
#[derive(Clone)]
pub enum Target {
    /// A catalog entry by desktop file id (`firefox.desktop`).
    App(String),
    /// The catalog entry read from this desktop file.
    Desktop(PathBuf),
    /// The catalog entry read from this desktop file, with a file to open.
    File {
        desktop_file: PathBuf,
        file: PathBuf,
    },
    /// A shell command, run with `sh -c`.
    Command(String),
}

/// A log has the target, but not the file.
impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::App(id) => f.debug_tuple("App").field(id).finish(),
            Self::Desktop(path) => f.debug_tuple("Desktop").field(path).finish(),
            Self::File { desktop_file, .. } => f.debug_tuple("File").field(desktop_file).finish(),
            Self::Command(command) => f.debug_tuple("Command").field(command).finish(),
        }
    }
}

/// Service for managing installed applications.
#[derive(Debug, Clone)]
pub struct ApplicationsService {
    apps: Vec<Application>,
}

impl ApplicationsService {
    /// Create a new applications service by scanning for desktop entries.
    pub fn new() -> Self {
        let apps = scan_applications();
        debug!("Found {} applications", apps.len());
        Self { apps }
    }

    /// Get all applications.
    pub fn all(&self) -> &[Application] {
        &self.apps
    }

    /// Filter applications by search query.
    pub fn search(&self, query: &str) -> Vec<&Application> {
        self.search_indices(query)
            .into_iter()
            .map(|ix| &self.apps[ix])
            .collect()
    }

    /// Filter applications by search query, returning indices into
    /// [`Self::all`].
    ///
    /// Callers that need to hold matches across frames want this rather
    /// than [`Self::search`]: the indices are plain `usize`, so they can be
    /// stored without borrowing the service.
    pub fn search_indices(&self, query: &str) -> Vec<usize> {
        if query.is_empty() {
            return (0..self.apps.len()).collect();
        }

        let query_lower = query.to_lowercase();
        self.apps
            .iter()
            .enumerate()
            .filter(|(_, app)| {
                app.name.to_lowercase().contains(&query_lower)
                    || app
                        .description
                        .as_ref()
                        .is_some_and(|d| d.to_lowercase().contains(&query_lower))
            })
            .map(|(ix, _)| ix)
            .collect()
    }

    /// Find an application by name (exact match, case-insensitive).
    pub fn find_by_name(&self, name: &str) -> Option<&Application> {
        let name_lower = name.to_lowercase();
        self.apps
            .iter()
            .find(|app| app.name.to_lowercase() == name_lower)
    }

    /// Start `target`. An app returns its desktop file id, for the Recent apps;
    /// a command returns `None`, since shell history stays out of `state.toml`.
    pub fn launch(&self, target: &Target) -> io::Result<Option<String>> {
        let app = match target {
            Target::App(id) => self.apps.iter().find(|app| app.desktop_id() == *id),
            Target::Desktop(path)
            | Target::File {
                desktop_file: path, ..
            } => self.apps.iter().find(|app| app.desktop_file == *path),
            Target::Command(command) => {
                spawn_shell(command)?;
                return Ok(None);
            }
        };
        let app = app.ok_or_else(|| {
            crate::jobs::report(LAUNCH);
            io::Error::new(io::ErrorKind::NotFound, "no such desktop entry")
        })?;
        let file = match target {
            Target::File { file, .. } => Some(file.as_path()),
            _ => None,
        };
        let command = app.command(file).ok_or_else(|| {
            crate::jobs::report(LAUNCH);
            io::Error::new(io::ErrorKind::InvalidInput, "the entry takes no file")
        })?;
        debug!("Launching application: {} ({})", app.name, app.exec);
        spawn_shell(command)?;
        Ok(Some(app.desktop_id()))
    }

    /// Rescan for applications.
    pub fn refresh(&mut self) {
        self.apps = scan_applications();
        debug!("Refreshed applications, found {}", self.apps.len());
    }
}

impl Default for ApplicationsService {
    fn default() -> Self {
        Self::new()
    }
}

/// What a failed launch is called in its notification.
const LAUNCH: &str = "Launch";

/// Many programs end with another code in normal use, so only the two codes of
/// `sh` for a command that it cannot run count as a failure.
fn spawn_shell(command: impl AsRef<OsStr>) -> io::Result<()> {
    let cannot_run = |code| matches!(code, 126 | 127);
    crate::process::spawn_reported("sh", &["-c".as_ref(), command.as_ref()], LAUNCH, cannot_run)
}

/// Scan for desktop applications in standard XDG directories.
fn scan_applications() -> Vec<Application> {
    scan_dirs(get_application_dirs())
}

/// `dirs` in priority order: the first file of a desktop file id decides, so a
/// user copy with `Hidden` or `NoDisplay` hides the system entry; then the
/// first entry of a name wins.
fn scan_dirs(dirs: Vec<PathBuf>) -> Vec<Application> {
    let mut ids = HashSet::new();
    let mut seen = HashMap::new();

    for dir in dirs {
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                // Not recursive, so the file name is the whole id.
                if path.extension().map(|e| e == "desktop").unwrap_or(false)
                    && ids.insert(entry.file_name())
                    && let Some(app) = parse_desktop_file(&path)
                {
                    // Use name as key to deduplicate (user entries override system)
                    seen.entry(app.name.clone()).or_insert(app);
                }
            }
        }
    }

    let mut apps: Vec<_> = seen.into_values().collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Get XDG application directories in priority order.
fn get_application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // User-specific directory (higher priority)
    if let Some(data_home) = data_home() {
        dirs.push(data_home.join("applications"));
    }

    // System directories
    if let Some(data_dirs) = std::env::var_os("XDG_DATA_DIRS") {
        for dir in std::env::split_paths(&data_dirs) {
            dirs.push(dir.join("applications"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/local/share/applications"));
        dirs.push(PathBuf::from("/usr/share/applications"));
    }

    dirs
}

/// The entries of a `;` separated value.
fn list(value: &str) -> impl Iterator<Item = String> {
    value
        .split(';')
        .filter(|entry| !entry.is_empty())
        .map(str::to_string)
}

/// Parse a desktop file and extract application information.
fn parse_desktop_file(path: &PathBuf) -> Option<Application> {
    let content = fs::read_to_string(path).ok()?;

    let mut name = None;
    let mut exec = None;
    let mut icon = None;
    let mut description = None;
    let mut startup_wm_class = None;
    let mut categories = Vec::new();
    let mut keywords = Vec::new();
    let mut mime_types = Vec::new();
    let mut terminal = false;
    let mut no_display = false;
    let mut hidden = false;
    let mut in_desktop_entry = false;

    for line in content.lines() {
        let line = line.trim();

        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }

        if !in_desktop_entry {
            continue;
        }

        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim();

            match key {
                "Name" if name.is_none() => name = Some(value.to_string()),
                "Exec" => exec = Some(value.to_string()),
                "Icon" => icon = Some(value.to_string()),
                "Comment" if description.is_none() => description = Some(value.to_string()),
                "GenericName" if description.is_none() => description = Some(value.to_string()),
                "Comment" | "GenericName" => keywords.push(value.to_string()),
                "Keywords" => keywords.extend(list(value)),
                "StartupWMClass" => startup_wm_class = Some(value.to_string()),
                "Categories" => categories = list(value).collect(),
                "MimeType" => mime_types = list(value).collect(),
                "Terminal" => terminal = value == "true",
                "NoDisplay" => no_display = value == "true",
                "Hidden" => hidden = value == "true",
                _ => {}
            }
        }
    }

    // Skip hidden or no-display entries
    if no_display || hidden {
        return None;
    }

    let name = name?;
    let exec = exec?;

    let icon_path = icon.as_deref().and_then(icons::lookup_icon);

    Some(Application {
        name,
        exec,
        icon,
        icon_path,
        description,
        desktop_file: path.clone(),
        startup_wm_class,
        categories,
        keywords,
        mime_types,
        terminal,
    })
}

/// Match a window's `app_id`/class against the application catalog.
///
/// Tries an exact (case-insensitive) `StartupWMClass` match first, then
/// falls back to comparing against the `Exec` command's first whitespace-
/// separated token (its binary name), also case-insensitive. Finally, it
/// compares against the desktop-file filename and stem.
pub fn match_app_id<'a>(apps: &'a [Application], app_id: &str) -> Option<&'a Application> {
    let app_id_lower = app_id.to_lowercase();

    apps.iter()
        .find(|a| {
            a.startup_wm_class
                .as_deref()
                .is_some_and(|c| c.to_lowercase() == app_id_lower)
        })
        .or_else(|| {
            apps.iter().find(|a| {
                a.exec
                    .split_whitespace()
                    .next()
                    .map(|bin| bin.to_lowercase() == app_id_lower)
                    .unwrap_or(false)
            })
        })
        .or_else(|| {
            apps.iter().find(|a| {
                a.desktop_file
                    .file_name()
                    .and_then(|filename| filename.to_str())
                    .is_some_and(|filename| filename.to_lowercase() == app_id_lower)
                    || a.desktop_file
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .is_some_and(|stem| stem.to_lowercase() == app_id_lower)
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, exec: &str, startup_wm_class: Option<&str>) -> Application {
        Application {
            name: name.to_string(),
            exec: exec.to_string(),
            icon: None,
            icon_path: None,
            description: None,
            desktop_file: PathBuf::from(format!("/usr/share/applications/{name}.desktop")),
            startup_wm_class: startup_wm_class.map(str::to_string),
            categories: Vec::new(),
            keywords: Vec::new(),
            mime_types: Vec::new(),
            terminal: false,
        }
    }

    #[test]
    fn an_app_launch_returns_its_id_and_a_command_none() {
        let service = ApplicationsService {
            apps: vec![app("true", "true %U", None)],
        };
        let path = PathBuf::from("/usr/share/applications/true.desktop");
        let id = Some("true.desktop".to_string());
        assert_eq!(
            service.launch(&Target::App("true.desktop".into())).unwrap(),
            id
        );
        assert_eq!(service.launch(&Target::Desktop(path)).unwrap(), id);
        assert_eq!(
            service.launch(&Target::Command("true".into())).unwrap(),
            None
        );
    }

    #[test]
    fn a_file_takes_the_place_of_the_field_code() {
        let command = |exec: &str, file: Option<&str>| {
            let command = app("x", exec, None).command(file.map(Path::new));
            command.map(|command| command.into_string().unwrap())
        };
        let file = Some("/d/it's %u %% %f");
        let (path, uri) = (
            r"'/d/it'\''s %u %% %f'",
            "'file:///d/it%27s%20%25u%20%25%25%20%25f'",
        );
        for (exec, wanted) in [
            ("x %f", format!("x {path}")),
            ("x --open=%F -y", format!("x --open={path} -y")),
            ("x %u", format!("x {uri}")),
            (
                "x %i %c \"a b\" %U 5%% %z",
                format!("x   \"a b\" {uri} 5% %z"),
            ),
        ] {
            assert_eq!(command(exec, file), Some(wanted), "{exec}");
            assert!(app("x", exec, None).takes_file());
        }
        for exec in [
            "x",
            "x %%f",
            "x %i",
            "x %",
            "sh -c \"x %f\"",
            "sh -c 'x %u'",
            "x `y %f`",
            "x \"\\\" %f\"",
            "x \\%f",
        ] {
            assert_eq!(command(exec, file), None, "{exec}");
            assert!(!app("x", exec, None).takes_file());
        }
        assert_eq!(command("x %U --a", None).as_deref(), Some("x  --a"));
        assert_eq!(
            command("sh -c \"x %f\"", None).as_deref(),
            Some("sh -c \"x \"")
        );
        assert_eq!(command("x 5%% é%", None).as_deref(), Some("x 5% é%"));
    }

    #[test]
    fn a_launch_gives_the_exact_file_to_the_application() {
        use std::os::unix::ffi::OsStringExt;

        let root = std::env::temp_dir().join(format!("gpuishell-open-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let service = ApplicationsService {
            apps: vec![app("touch", "touch %f", None)],
        };
        let bytes = OsString::from_vec(b"-a 'b' \"$(x)\" `y`\n%u %% \\ \xff\xc3".to_vec());
        let file = root.join(bytes);
        let target = Target::File {
            desktop_file: "/usr/share/applications/touch.desktop".into(),
            file: file.clone(),
        };
        assert_eq!(service.launch(&target).unwrap().unwrap(), "touch.desktop");
        assert!(!format!("{target:?}").contains("gpuishell-open"));
        let start = std::time::Instant::now();
        while !file.exists() && start.elapsed().as_secs() < 20 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(file.exists());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_launch_that_cannot_run_is_reported() {
        let mut failures = crate::jobs::failures();
        let service = ApplicationsService { apps: Vec::new() };
        let command = |script: &str| service.launch(&Target::Command(script.into())).unwrap();

        let missing = service.launch(&Target::App("gone.desktop".into()));
        assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::NotFound);
        let plain = ApplicationsService {
            apps: vec![app("plain", "true", None)],
        };
        let refused = plain.launch(&Target::File {
            desktop_file: "/usr/share/applications/plain.desktop".into(),
            file: "/x".into(),
        });
        assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::InvalidInput);
        command("exit 1");
        command("exit 126");
        command("exit 127");

        std::thread::sleep(std::time::Duration::from_millis(500));
        let reports = std::iter::from_fn(|| failures.try_recv().ok());
        assert_eq!(reports.filter(|what| *what == LAUNCH).count(), 4);
    }

    #[test]
    fn search_indices_agrees_with_search() {
        let mut firefox = app("Firefox", "firefox %u", None);
        firefox.description = Some("Web Browser".to_string());
        let service = ApplicationsService {
            apps: vec![
                firefox,
                app("Kitty", "kitty", None),
                app("GIMP", "gimp", None),
            ],
        };

        for query in ["", "fire", "FIRE", "web browser", "nope"] {
            let by_ref: Vec<&str> = service.search(query).iter().map(|a| &*a.name).collect();
            let by_index: Vec<&str> = service
                .search_indices(query)
                .into_iter()
                .map(|ix| &*service.all()[ix].name)
                .collect();
            assert_eq!(by_ref, by_index, "query {query:?}");
        }

        assert_eq!(service.search_indices(""), vec![0, 1, 2]);
        assert_eq!(service.search_indices("fire"), vec![0]);
        // Description is searched too, not just the name.
        assert_eq!(service.search_indices("browser"), vec![0]);
        assert!(service.search_indices("nope").is_empty());
    }

    #[test]
    fn matches_exact_startup_wm_class() {
        let apps = vec![app("Firefox", "firefox %u", Some("firefox"))];
        let matched = match_app_id(&apps, "firefox").unwrap();
        assert_eq!(matched.name, "Firefox");
    }

    #[test]
    fn startup_wm_class_match_is_case_insensitive() {
        let apps = vec![app("Firefox", "firefox %u", Some("Firefox"))];
        let matched = match_app_id(&apps, "firefox").unwrap();
        assert_eq!(matched.name, "Firefox");
    }

    #[test]
    fn falls_back_to_exec_basename_when_no_startup_wm_class() {
        let apps = vec![app("Kitty", "kitty", None)];
        let matched = match_app_id(&apps, "kitty").unwrap();
        assert_eq!(matched.name, "Kitty");
    }

    #[test]
    fn falls_back_to_desktop_filename_when_other_identifiers_do_not_match() {
        let mut helium = app("Helium Browser", "helium-browser --new-window", None);
        helium.desktop_file = PathBuf::from("/usr/share/applications/helium.desktop");
        let apps = vec![helium];
        let matched = match_app_id(&apps, "HELIUM").unwrap();
        assert_eq!(matched.name, "Helium Browser");
    }

    #[test]
    fn no_match_returns_none() {
        let apps = vec![app("Firefox", "firefox %u", Some("firefox"))];
        assert!(match_app_id(&apps, "totally-unrelated-app").is_none());
    }

    #[test]
    fn parses_the_searched_keys_of_a_desktop_file() {
        let dir = std::env::temp_dir().join(format!("gpuishell-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test-app.desktop");
        std::fs::write(
            &path,
            "[Desktop Entry]\nName=Test App\nExec=test-app\nStartupWMClass=test-app-wm\nCategories=System;TerminalEmulator;\nGenericName=Text Editor\nComment=A code editor\nKeywords=files;file management;\nMimeType=text/plain;image/png;\nTerminal=true\n",
        )
        .unwrap();

        let parsed = parse_desktop_file(&path).unwrap();
        assert_eq!(parsed.startup_wm_class.as_deref(), Some("test-app-wm"));
        assert_eq!(parsed.categories, ["System", "TerminalEmulator"]);
        assert_eq!(parsed.mime_types, ["text/plain", "image/png"]);
        assert!(parsed.terminal && !parsed.takes_file());
        assert_eq!(parsed.description.as_deref(), Some("Text Editor"));
        assert_eq!(
            parsed.keywords,
            ["A code editor", "files", "file management"]
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_user_entry_overrides_the_system_one() {
        let root = std::env::temp_dir().join(format!("gpuishell-apps-{}", std::process::id()));
        let (user, system) = (root.join("user"), root.join("system"));
        for (dir, exec) in [(&user, "mine"), (&system, "theirs")] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(
                dir.join("app.desktop"),
                format!("[Desktop Entry]\nName=App\nExec={exec}\n"),
            )
            .unwrap();
        }

        let apps = scan_dirs(vec![user, system]);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].exec, "mine");

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_hidden_user_entry_masks_the_system_one() {
        let root = std::env::temp_dir().join(format!("gpuishell-mask-{}", std::process::id()));
        let (user, system) = (root.join("user"), root.join("system"));
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(user.join("a.desktop"), "[Desktop Entry]\nHidden=true\n").unwrap();
        std::fs::write(user.join("b.desktop"), "[Desktop Entry]\nNoDisplay=true\n").unwrap();
        for id in ["a", "b", "c"] {
            std::fs::write(
                system.join(format!("{id}.desktop")),
                format!("[Desktop Entry]\nName={id}\nExec={id}\n"),
            )
            .unwrap();
        }

        let apps = scan_dirs(vec![user, system]);
        assert_eq!(
            apps.iter().map(|a| a.exec.as_str()).collect::<Vec<_>>(),
            ["c"]
        );

        std::fs::remove_dir_all(&root).unwrap();
    }
}
