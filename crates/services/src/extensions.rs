//! Launcher extensions, schema 1: a folder with a manifest and a program that
//! prints rows as JSON, a widget, or both. The manifest and the rows are
//! untrusted, so one bad value refuses it all.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

use crate::process;

const MANIFEST: &str = "extension.toml";
const SCHEMA: i64 = 1;
const MAX_FOLDERS: usize = 32;
const MAX_MANIFEST: usize = 16 * 1024;
const MAX_NAME: usize = 40;
const TIME: Duration = Duration::from_secs(10);
const MAX_OUTPUT: usize = 1024 * 1024;
const MAX_ROWS: usize = 1000;
const MAX_ACTIONS: usize = 8;
const MAX_ARGS: usize = 64;
/// Bytes of a string that an action opens, copies or runs.
const MAX_VALUE: usize = 8 * 1024;
const SHOWN_CHARS: usize = 500;
const ERROR_CHARS: usize = 200;

/// A folder of the extensions folder.
#[derive(Debug, Clone)]
pub struct Extension {
    /// The name of the folder.
    pub id: String,
    /// Or why the shell refuses it.
    pub manifest: Result<Manifest, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    exec: String,
    /// Empty without a [list](Self::has_list).
    #[serde(default)]
    pub prefix: String,
    widget: Option<String>,
    #[serde(default)]
    pub icon: String,
    /// Seconds that a list stays fresh.
    #[serde(default)]
    pub refresh: u64,
    /// The folder and the program, with their links resolved.
    #[serde(skip)]
    dir: PathBuf,
    #[serde(skip)]
    program: PathBuf,
    #[serde(skip)]
    widget_file: Option<PathBuf>,
}

impl Manifest {
    /// False for an extension that is only a widget.
    pub fn has_list(&self) -> bool {
        !self.exec.is_empty()
    }

    /// The `.svelte` file, with its links resolved.
    pub fn widget(&self) -> Option<&Path> {
        self.widget_file.as_deref()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    items: Vec<Row>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub id: String,
    #[serde(deserialize_with = "title")]
    pub title: String,
    #[serde(default, deserialize_with = "line")]
    pub subtitle: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default, deserialize_with = "line")]
    pub keywords: String,
    #[serde(default)]
    pub meta: RowMeta,
    #[serde(default)]
    pub actions: Vec<RowAction>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RowMeta {
    #[serde(deserialize_with = "line")]
    pub text: String,
    pub level: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "RawAction")]
pub struct RowAction {
    pub title: String,
    pub effect: Effect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// An `http` or `https` link.
    Open(String),
    Copy(String),
    /// A program and its arguments.
    Run(String, Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAction {
    #[serde(deserialize_with = "title")]
    title: String,
    open: Option<String>,
    copy: Option<String>,
    run: Option<Vec<String>>,
}

impl TryFrom<RawAction> for RowAction {
    type Error = String;

    fn try_from(raw: RawAction) -> Result<Self, String> {
        let effect = match (raw.open, raw.copy, raw.run) {
            (Some(link), None, None) if is_link(&link) => Effect::Open(link),
            (Some(_), None, None) => return Err("`open` takes an http or https link".into()),
            (None, Some(text), None) if is_copy(&text) => Effect::Copy(text),
            (None, Some(_), None) => {
                return Err("`copy` is longer than 8 KiB or holds a control character".into());
            }
            (None, None, Some(argv)) => run_effect(argv)?,
            _ => return Err("an action takes one of `open`, `copy` and `run`".into()),
        };
        let title = raw.title;
        Ok(Self { title, effect })
    }
}

/// Printable ASCII only: other characters can make a link read as another one.
fn is_link(text: &str) -> bool {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    rest.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '['))
        && text.len() <= MAX_VALUE
        && text.bytes().all(|byte| byte.is_ascii_graphic())
}

/// A paste into a terminal can act on a control character.
fn is_copy(text: &str) -> bool {
    text.len() <= MAX_VALUE && !text.contains(|c: char| c.is_control() && c != '\n' && c != '\t')
}

fn run_effect(argv: Vec<String>) -> Result<Effect, String> {
    if argv.len() > MAX_ARGS {
        return Err(format!("`run` has more than {MAX_ARGS} strings"));
    }
    if argv
        .iter()
        .any(|arg| arg.len() > MAX_VALUE || arg.contains('\0'))
    {
        return Err("a string of `run` is longer than 8 KiB or holds a NUL".into());
    }
    let mut argv = argv.into_iter();
    // A name with a `/` in it would depend on the folder the shell runs in.
    match argv.next() {
        Some(program)
            if !program.is_empty()
                && program.chars().all(|c| visible(c) == Some(c))
                && (program.starts_with('/') || !program.contains('/')) =>
        {
            Ok(Effect::Run(program, argv.collect()))
        }
        _ => Err("`run` starts with a program name or an absolute path".into()),
    }
}

/// `text` on one line, cut.
pub(crate) fn shown(text: &str, chars: usize) -> String {
    text.chars().take(chars).filter_map(visible).collect()
}

/// What `c` becomes in a text from outside the shell: a space for a control
/// character or one that turns the order around, nothing for one with no width.
/// U+200C and U+200D stay: emoji and some scripts need them.
pub fn visible(c: char) -> Option<char> {
    match c {
        '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}' => None,
        '\u{2060}'..='\u{2065}' | '\u{206a}'..='\u{206f}' => None,
        // The soft hyphen and the Hangul fillers.
        '\u{ad}' | '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}' => None,
        // Tags. Without them, the flag of Scotland is a black flag.
        '\u{e0000}'..='\u{e007f}' => None,
        '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => Some(' '),
        c if c.is_control() => Some(' '),
        c => Some(c),
    }
}

fn line<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    String::deserialize(from).map(|text| shown(&text, SHOWN_CHARS))
}

fn title<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    let title = line(from)?;
    if title.trim().is_empty() {
        return Err(D::Error::custom("a title is empty"));
    }
    Ok(title)
}

/// The extensions in `root`, by folder name. `native` holds each prefix and
/// alias of the built-in modules.
pub fn scan(root: &Path, native: &[&str]) -> Vec<Extension> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(err) => {
            if err.kind() != ErrorKind::NotFound {
                tracing::warn!("Failed to read {}: {err}", root.display());
            }
            return Vec::new();
        }
    };
    let mut folders: Vec<(String, PathBuf)> = entries
        .flatten()
        .map(|entry| (entry.file_name().to_string_lossy().into(), entry.path()))
        .filter(|(name, path): &(String, _)| !name.starts_with('.') && path.is_dir())
        .collect();
    folders.sort();
    if folders.len() > MAX_FOLDERS {
        tracing::warn!("Only the first {MAX_FOLDERS} extensions load");
        folders.truncate(MAX_FOLDERS);
    }

    let mut taken: Vec<String> = Vec::new();
    let extensions = folders.into_iter().map(|(name, path)| {
        let manifest = load(&name, &path).and_then(|manifest| {
            if !manifest.has_list() {
                return Ok(manifest);
            }
            let taken_now: Vec<&str> = taken.iter().map(String::as_str).collect();
            match prefix_clash(&manifest.prefix, native, &taken_now) {
                Some(clash) => Err(clash),
                None => Ok(manifest),
            }
        });
        if let Ok(manifest) = &manifest {
            taken.push(manifest.prefix.clone());
        }
        Extension {
            id: shown(&name, SHOWN_CHARS),
            manifest: manifest.map_err(|err| shown(&err, SHOWN_CHARS)),
        }
    });
    extensions.collect()
}

fn load(name: &str, folder: &Path) -> Result<Manifest, String> {
    if !is_id(name) {
        return Err("The folder name takes 1 to 32 of a-z, 0-9 and -".into());
    }
    let read = || {
        let path = folder.join(MANIFEST);
        // To open a pipe would wait for its writer.
        if !fs::metadata(&path)?.is_file() {
            return Err(ErrorKind::InvalidInput.into());
        }
        let mut text = String::new();
        let limit = MAX_MANIFEST as u64 + 1;
        File::open(&path)?.take(limit).read_to_string(&mut text)?;
        Ok(text)
    };
    let text = read().map_err(|err: std::io::Error| format!("{MANIFEST}: {err}"))?;
    let mut manifest = parse_manifest(&text).map_err(|err| format!("{MANIFEST}: {err}"))?;

    let resolve = |path: &Path| {
        path.canonicalize()
            .map_err(|err| format!("{}: {err}", path.display()))
    };
    let dir = resolve(folder)?;
    let file = |name: &str, bits: u32, what: &str| {
        let path = resolve(&dir.join(name))?;
        if !path.starts_with(&dir) {
            return Err(format!("{name} is a link out of the folder"));
        }
        let fits = |meta: fs::Metadata| {
            meta.is_file() && (bits == 0 || meta.permissions().mode() & bits != 0)
        };
        if !fs::metadata(&path).is_ok_and(fits) {
            return Err(format!("{name} is not {what}"));
        }
        Ok(path)
    };
    if manifest.has_list() {
        manifest.program = file(&manifest.exec, 0o111, "an executable file")?;
    }
    if let Some(widget) = &manifest.widget {
        manifest.widget_file = Some(file(widget, 0, "a file")?);
    }
    manifest.dir = dir;
    Ok(manifest)
}

fn is_id(name: &str) -> bool {
    (1..=32).contains(&name.len()) && !name.starts_with('-') && name.bytes().all(is_id_byte)
}

fn is_id_byte(byte: u8) -> bool {
    matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-')
}

/// The rules of the manifest that its text alone can break.
fn parse_manifest(text: &str) -> Result<Manifest, String> {
    if text.len() > MAX_MANIFEST {
        return Err("The file is larger than 16 KiB".into());
    }
    let mut table: toml::Table = toml::from_str(text).map_err(|err| err.message().to_string())?;
    // First: a later schema can have keys that this one does not know.
    match table.remove("schema").map(|schema| schema.as_integer()) {
        Some(Some(SCHEMA)) => {}
        Some(_) => return Err(format!("The only `schema` is {SCHEMA}")),
        None => return Err(format!("`schema = {SCHEMA}` is missing")),
    }
    // Without `widget`, a missing key fails its own rule below.
    let has = |key| table.contains_key(key);
    let only_widget = has("widget") && !has("exec") && !has("prefix");
    let mut manifest: Manifest = table
        .try_into()
        .map_err(|err: toml::de::Error| err.message().to_string())?;

    manifest.name = shown(manifest.name.trim(), MAX_NAME + 1);
    if !(1..=MAX_NAME).contains(&manifest.name.chars().count()) {
        return Err(format!("`name` takes 1 to {MAX_NAME} characters"));
    }
    if let Some(widget) = &manifest.widget
        && (!is_inside(widget) || Path::new(widget).extension() != Some("svelte".as_ref()))
    {
        return Err("`widget` takes the path of a .svelte file inside the folder".into());
    }
    if only_widget {
        return Ok(manifest);
    }
    if !is_inside(&manifest.exec) {
        return Err("`exec` takes a path inside the folder".into());
    }
    let prefix = manifest.prefix.strip_prefix(';').unwrap_or_default();
    if !(1..=16).contains(&prefix.len()) || !prefix.bytes().all(is_id_byte) {
        return Err("`prefix` takes a ; then 1 to 16 of a-z, 0-9 and -".into());
    }
    Ok(manifest)
}

fn is_inside(path: &str) -> bool {
    let mut parts = Path::new(path).components().peekable();
    parts.peek().is_some() && parts.all(|part| matches!(part, Component::Normal(_)))
}

/// Why an extension cannot have `prefix`: it is taken, or a native prefix that
/// opens its module at once would wait for one more character.
pub fn prefix_clash(prefix: &str, native: &[&str], taken: &[&str]) -> Option<String> {
    if native.contains(&prefix) {
        return Some(format!("A built-in module has the prefix {prefix}"));
    }
    if taken.contains(&prefix) {
        return Some(format!("Another extension has the prefix {prefix}"));
    }
    let waits = |of: &str| {
        native
            .iter()
            .any(|other| other.len() > of.len() && other.starts_with(of))
    };
    let held = native
        .iter()
        .find(|of| !of.is_empty() && prefix.starts_with(**of) && !waits(of))?;
    Some(format!(
        "The prefix {prefix} starts with the built-in {held}"
    ))
}

/// Run the program of an extension and read its rows. The error is one line to
/// show, never to log: it can hold what the program printed.
pub async fn list(manifest: &Manifest) -> Result<Vec<Row>, String> {
    let exec = &manifest.exec;
    let run = process::run_in(&manifest.dir, &manifest.program, TIME, MAX_OUTPUT).await;
    let rows = match run {
        Err(err) => Err(format!("{exec}: {err}")),
        Ok(output) if output.status.success() => {
            parse_output(&output.stdout).map_err(|err| format!("{exec}: {err}"))
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let mut lines = stderr.lines().rev().map(str::trim);
            let last = lines.find(|line| !line.is_empty()).map(String::from);
            Err(last.unwrap_or_else(|| format!("{exec} ended with {}", output.status)))
        }
    };
    rows.map_err(|err| shown(&err, ERROR_CHARS))
}

fn parse_output(json: &[u8]) -> Result<Vec<Row>, String> {
    let rows = serde_json::from_slice::<Output>(json)
        .map_err(|err| err.to_string())?
        .items;
    if rows.len() > MAX_ROWS {
        return Err(format!("There are more than {MAX_ROWS} rows"));
    }
    let mut ids = HashSet::new();
    for row in &rows {
        if row.id.is_empty() || !ids.insert(&row.id) {
            return Err(format!("The id {:?} is empty or not unique", row.id));
        }
        if row.actions.len() > MAX_ACTIONS {
            return Err(format!("A row has more than {MAX_ACTIONS} actions"));
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::process::Command;

    use super::*;

    const EXAMPLE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/extensions/projects"
    );
    const GOOD: &str = "schema = 1\nname = 'Test'\nexec = 'run'\nprefix = ';test'";

    fn scratch(name: &str) -> PathBuf {
        let name = format!("gpuishell-extensions-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `install` writes the program: an open write handle here can reach the
    /// child of another test, and the kernel then refuses to start the file.
    fn extension(root: &Path, id: &str, manifest: &str, script: &str) -> PathBuf {
        let dir = root.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(MANIFEST), manifest).unwrap();
        fs::write(dir.join("source"), format!("#!/bin/sh\n{script}\n")).unwrap();
        let mut install = Command::new("install");
        install.current_dir(&dir).args(["-m755", "source", "run"]);
        assert!(install.status().unwrap().success());
        dir
    }

    fn only(root: &Path) -> Result<Manifest, String> {
        let mut found = scan(root, &[]);
        assert_eq!(found.len(), 1);
        found.remove(0).manifest
    }

    fn row(more: &str) -> String {
        format!(r#"{{"items":[{{"id":"a","title":"A"{more}}}]}}"#)
    }

    fn action(json: &str) -> Result<Effect, String> {
        let output = row(&format!(r#","actions":[{{"title":"Do",{json}}}]"#));
        let mut rows = parse_output(output.as_bytes())?;
        Ok(rows.remove(0).actions.remove(0).effect)
    }

    #[test]
    fn the_example_and_the_docs_parse() {
        let example = fs::read_to_string(Path::new(EXAMPLE).join(MANIFEST)).unwrap();
        let doc = include_str!("../../../docs/src/content/docs/reference/extensions.md");
        let block = |language: &str| {
            let (_, rest) = doc.split_once(&format!("```{language}\n")).unwrap();
            rest.split_once("```").unwrap().0
        };
        assert_eq!(example, block("toml"));
        let manifest = parse_manifest(&example).unwrap();
        assert_eq!((manifest.name.as_str(), manifest.refresh), ("Projects", 60));

        let rows = parse_output(block("json").as_bytes()).unwrap();
        let effects = rows[0].actions.iter().map(|action| &action.effect);
        assert!(matches!(
            effects.collect::<Vec<_>>()[..],
            [Effect::Run(..), Effect::Copy(_), Effect::Open(_)]
        ));
    }

    #[test]
    fn a_bad_manifest_is_refused() {
        assert!(parse_manifest(GOOD).is_ok());
        let long = "x".repeat(MAX_NAME + 1);
        for (from, to) in [
            ("schema = 1", ""),
            ("schema = 1", "schema = 2\nconfirm = true"),
            ("schema = 1", "schema = '1'"),
            ("schema = 1", "schema = 1\nalias = ';t'"),
            ("schema = 1", "schema = 1\nrefresh = -1"),
            ("name = 'Test'", ""),
            ("exec = 'run'", ""),
            ("prefix = ';test'", ""),
            ("exec = 'run'", "widget = 'W.svelte'"),
            ("prefix = ';test'", "widget = 'W.svelte'"),
            ("schema = 1", "schema = 1\nwidget = ''"),
            ("schema = 1", "schema = 1\nwidget = 'W.js'"),
            ("schema = 1", "schema = 1\nwidget = '../W.svelte'"),
            ("schema = 1", "schema = 1\nwidget = '/W.svelte'"),
            ("'Test'", "' '"),
            ("'Test'", &format!("'{long}'")),
            ("'run'", "''"),
            ("'run'", "'/bin/sh'"),
            ("'run'", "'../run'"),
            ("'run'", "'bin/../../run'"),
            ("';test'", "'test'"),
            ("';test'", "';'"),
            ("';test'", "';Test'"),
            ("';test'", "';a b'"),
            ("';test'", "';12345678901234567'"),
        ] {
            let text = GOOD.replacen(from, to, 1);
            assert_ne!(text, GOOD);
            assert!(parse_manifest(&text).is_err(), "{text}");
        }
        let newer = parse_manifest(&GOOD.replace("= 1", "= 2\nnew = 1"));
        assert_eq!(newer.unwrap_err(), "The only `schema` is 1");
        assert!(parse_manifest(&format!("{GOOD}\n#{}", "x".repeat(MAX_MANIFEST))).is_err());
    }

    #[test]
    fn one_bad_value_refuses_the_whole_list() {
        assert!(parse_output(row("").as_bytes()).is_ok());
        assert!(parse_output(br#"{"items":[]}"#).is_ok());
        let good = r#"{"id":"b","title":"B"}"#;
        for bad in [
            r#"{"id":"a"}"#,
            r#"{"id":"a","title":" "}"#,
            r#"{"id":"","title":"A"}"#,
            r#"{"id":"b","title":"A"}"#,
            r#"{"id":"a","title":"A","confirm":true}"#,
            r#"{"id":"a","title":"A","meta":{"color":"red"}}"#,
            r#"{"id":"a","title":"A","title":"B"}"#,
            r#"{"id":"a","title":"A","actions":[{"title":"Do"}]}"#,
        ] {
            let output = format!(r#"{{"items":[{good},{bad}]}}"#);
            assert!(parse_output(output.as_bytes()).is_err(), "{bad}");
        }
        for bad in ["", "[]", "{}", r#"{"items":[],"next":1}"#] {
            assert!(parse_output(bad.as_bytes()).is_err(), "{bad}");
        }
        assert!(parse_output((row("") + "{}").as_bytes()).is_err());

        let rows = |count: usize| {
            let rows: Vec<_> = (0..count)
                .map(|ix| format!(r#"{{"id":"{ix}","title":"A"}}"#))
                .collect();
            parse_output(format!(r#"{{"items":[{}]}}"#, rows.join(",")).as_bytes())
        };
        assert_eq!(rows(1000).unwrap().len(), 1000);
        assert!(rows(1001).is_err());
        let actions = |count| {
            let actions = vec![r#"{"title":"Do","copy":"x"}"#; count].join(",");
            parse_output(row(&format!(r#","actions":[{actions}]"#)).as_bytes())
        };
        assert!(actions(8).is_ok() && actions(9).is_err());
    }

    #[test]
    fn an_action_takes_only_what_it_can_do() {
        let run = |program: &str, args: &[&str]| {
            Effect::Run(
                program.into(),
                args.iter().map(|arg| arg.to_string()).collect(),
            )
        };
        for (json, effect) in [
            (
                r#""open":"https://a.example/b?c""#,
                Effect::Open("https://a.example/b?c".into()),
            ),
            (r#""copy":"a\n\tb""#, Effect::Copy("a\n\tb".into())),
            (r#""run":["ls","-l","a b;c"]"#, run("ls", &["-l", "a b;c"])),
            (r#""run":["/bin/ls"]"#, run("/bin/ls", &[])),
        ] {
            assert_eq!(action(json), Ok(effect), "{json}");
        }

        let long = "a".repeat(MAX_VALUE);
        for json in [
            r#""open":"file:///etc/passwd""#,
            r#""open":"javascript:alert(1)""#,
            r#""open":"/etc/passwd""#,
            r#""open":"--help""#,
            r#""open":"https://""#,
            r#""open":"https:///etc/passwd""#,
            r#""open":" https://a.example""#,
            r#""open":"https://a.example/b c""#,
            r#""open":"https://a.example/\n""#,
            r#""open":"https://a.example/\u202egpj.exe""#,
            r#""open":["https://a.example"]"#,
            r#""open":"https://a.example","copy":"x""#,
            r#""copy":"x","run":["ls"]"#,
            r#""copy":1"#,
            r#""copy":"a\rb""#,
            r#""copy":"a\u001b[31mb""#,
            r#""copy":"a\u0000b""#,
            r#""copy":"a\u009bb""#,
            r#""copy":"x","confirm":true"#,
            r#""run":"ls -l""#,
            r#""run":[]"#,
            r#""run":[""]"#,
            r#""run":["./ls"]"#,
            r#""run":["bin/ls"]"#,
            r#""run":["../ls"]"#,
            r#""run":["ls\nx"]"#,
            r#""run":["ls\u200b"]"#,
            r#""run":["ls","a\u0000b"]"#,
            &format!(r#""open":"https://{long}""#),
            &format!(r#""copy":"{long}a""#),
            &format!(r#""run":["ls","{long}a"]"#),
            &format!(r#""run":["ls"{}]"#, r#","a""#.repeat(64)),
        ] {
            assert!(action(json).is_err(), "{json:.80}");
        }
    }

    #[test]
    fn a_shown_text_is_one_short_line() {
        let long = "x".repeat(600);
        let rows = parse_output(
            row(&format!(
                r#","subtitle":"a\nb\u001b[31m\u202ec","keywords":"{long}""#
            ))
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(rows[0].subtitle, "a b [31m c");
        assert_eq!(rows[0].keywords.len(), SHOWN_CHARS);

        let marks = r#","subtitle":"\u200f\u05e9\u05dc\u05d5\u05dd\u200e!","keywords":"a\u200db""#;
        let rows = parse_output(row(marks).as_bytes()).unwrap();
        assert_eq!(rows[0].subtitle, "\u{5e9}\u{5dc}\u{5d5}\u{5dd}!");
        assert_eq!(rows[0].keywords, "a\u{200d}b");

        let blanks = r#","keywords":"a\u00ad\u115f\u1160\u3164\uffa0\u2764\ufe0f\u200db""#;
        let rows = parse_output(row(blanks).as_bytes()).unwrap();
        assert_eq!(rows[0].keywords, "a\u{2764}\u{fe0f}\u{200d}b");
    }

    #[test]
    fn a_scan_keeps_a_refused_extension_with_its_error() {
        let root = scratch("scan");
        let with = |prefix: &str| GOOD.replace(";test", prefix);
        let real = extension(&root.join(".real"), "linked", &with(";linked"), "");
        symlink(real, root.join("linked")).unwrap();
        extension(&root, "a", &with(";same"), "");
        extension(&root, "b", &with(";same"), "");
        extension(&root, "c", &with(";clipx"), "");
        extension(&root, "Bad Name", &with(";name"), "");
        extension(&root, "bad-key", &format!("{GOOD}\nkey = 1"), "");
        fs::create_dir(root.join("empty")).unwrap();
        fs::write(root.join("file"), "").unwrap();
        let outside = extension(&root, "outside", &with(";out"), "");
        fs::remove_file(outside.join("run")).unwrap();
        symlink("/bin/sh", outside.join("run")).unwrap();
        let mode = extension(&root, "mode", &with(";mode"), "");
        fs::set_permissions(mode.join("run"), fs::Permissions::from_mode(0o644)).unwrap();

        let found = scan(&root, &[";clip", ";c"]);
        let shown: Vec<_> = found
            .iter()
            .map(|extension| {
                let manifest = extension.manifest.as_ref();
                (
                    extension.id.as_str(),
                    manifest.map_or_else(String::clone, |manifest| manifest.prefix.clone()),
                )
            })
            .collect();
        let expected = [
            ("Bad Name", "The folder name takes"),
            ("a", ";same"),
            ("b", "Another extension has the prefix ;same"),
            ("bad-key", "extension.toml: unknown field `key`"),
            ("c", "The prefix ;clipx starts with the built-in ;clip"),
            ("empty", "extension.toml: "),
            ("linked", ";linked"),
            ("mode", "run is not an executable file"),
            ("outside", "run is a link out of the folder"),
        ];
        assert_eq!(shown.len(), expected.len(), "{shown:?}");
        for ((id, text), (expected_id, start)) in shown.iter().zip(expected) {
            assert_eq!(*id, expected_id);
            assert!(text.starts_with(start), "{id}: {text}");
        }
        assert!(scan(&root.join("none"), &[]).is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_widget_needs_no_list_but_a_file_of_its_folder() {
        let root = scratch("widget");
        let only_widget = "schema = 1\nname = 'Test'\nwidget = 'W.svelte'";
        let both = format!("{GOOD}\nwidget = 'W.svelte'");
        let extension = |id: &str, manifest: &str| {
            let dir = extension(&root, id, manifest, "");
            fs::write(dir.join("W.svelte"), "").unwrap();
            dir
        };
        let a = extension("a", only_widget);
        extension("b", only_widget);
        extension("both", &both);
        let gone = extension("gone", only_widget);
        fs::remove_file(gone.join("W.svelte")).unwrap();
        let out = extension("out", only_widget);
        fs::remove_file(out.join("W.svelte")).unwrap();
        symlink(a.join("W.svelte"), out.join("W.svelte")).unwrap();
        let folder = extension("folder", only_widget);
        fs::remove_file(folder.join("W.svelte")).unwrap();
        fs::create_dir(folder.join("W.svelte")).unwrap();

        let found = scan(&root, &[]);
        let manifests: Vec<_> = found.iter().map(|e| e.manifest.as_ref()).collect();
        let [a_only, b_only, with_list, folder, gone, out] = manifests[..] else {
            panic!("{found:?}");
        };
        for only in [a_only, b_only] {
            assert!(!only.unwrap().has_list());
        }
        assert!(with_list.unwrap().has_list());
        let file = a.canonicalize().unwrap().join("W.svelte");
        assert_eq!(a_only.unwrap().widget(), Some(&*file));
        assert!(with_list.unwrap().widget().is_some());
        assert_eq!(folder.unwrap_err(), "W.svelte is not a file");
        assert!(gone.unwrap_err().contains("No such file"));
        assert_eq!(out.unwrap_err(), "W.svelte is a link out of the folder");
        fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_program_runs_in_its_folder_and_an_error_is_one_line() {
        let root = scratch("list");
        let script = r#"read -r line; printf '{"items":[{"id":"a","title":"%s|%s|%s"}]}' "$(pwd -P)" "$#" "$line""#;
        let dir = extension(&root, "test", GOOD, script);
        let rows = list(&only(&root).unwrap()).await.unwrap();
        let folder = dir.canonicalize().unwrap();
        assert_eq!(rows[0].title, format!("{}|0|", folder.display()));

        for (script, error) in [
            (
                "echo first >&2; printf 'the \\033reason\\n\\n' >&2; exit 1",
                "the  reason",
            ),
            ("exit 3", "run ended with exit status: 3"),
            ("echo nothing", "run: expected ident at line 1 column 2"),
            ("yes", "run: the program wrote more than 1048576 bytes"),
        ] {
            extension(&root, "test", GOOD, script);
            assert_eq!(list(&only(&root).unwrap()).await.unwrap_err(), error);
        }

        let manifest = only(&root).unwrap();
        fs::remove_file(dir.join("run")).unwrap();
        let error = list(&manifest).await.unwrap_err();
        assert!(error.starts_with("run: No such file"), "{error}");
        fs::remove_dir_all(root).unwrap();
    }

    /// Runs the shipped example on a fake home, where `python3` is.
    #[tokio::test]
    async fn the_example_lists_the_repositories_of_a_tree() {
        let python = Command::new("python3").arg("--version").output();
        if python.is_err() {
            return;
        }
        let root = scratch("example");
        // The limit is for a file with no end.
        let run = format!(r#"HOME="$PWD/home" exec '{EXAMPLE}/projects.py'"#);
        let script = format!("ulimit -v 4000000\n{run}");
        let code = extension(&root, "test", GOOD, &script).join("home/code");
        let repository = |path: &str, head: &str, remote: &str| {
            let git = code.join(path).join(".git");
            for folder in ["objects", "refs"] {
                fs::create_dir_all(git.join(folder)).unwrap();
            }
            fs::write(git.join("HEAD"), head).unwrap();
            // `git status` would run the filter and the monitor.
            let trap =
                "[core]\nfsmonitor = touch trap; false\n[filter \"x\"]\nclean = touch trap\n";
            let config = format!("{trap}[remote \"origin\"]\nurl = {remote}\n");
            fs::write(git.join("config"), config).unwrap();
        };
        let main = "ref: refs/heads/main\n";
        repository("a/one", main, "git@git.example:owner/one.git");
        repository(
            "a/b/two",
            "0123456789abcdef0123456789abcdef01234567\n",
            "/srv/two",
        );
        repository(
            "three",
            "ref: refs/heads/fix/it\n",
            "https://me:secret@git.example/o/three",
        );
        repository("three/inside", main, "https://git.example/o/inside");
        repository(".hidden/four", main, "https://git.example/o/four");
        repository("a/b/c/five", main, "https://git.example/o/five");
        repository("web", main, "http://me:secret@git.example:3000/o/web.git");
        repository("bad\nname", main, "https://git.example/o/bad");
        repository("a/ ", main, "https://git.example/o/space");
        for name in ["pipe", "zero"] {
            repository(name, main, "https://git.example/o/endless");
            fs::remove_file(code.join(name).join(".git/HEAD")).unwrap();
        }
        for name in ["main", "common", "config", "long"] {
            repository(&format!("git/{name}"), main, "https://git.example/o/git");
        }
        fs::create_dir(code.join("git/main/.git/refs/heads")).unwrap();
        for link in ["main/.git/refs/heads/main", "common/.git/commondir"] {
            symlink("/dev/zero", code.join("git").join(link)).unwrap();
        }
        symlink("/dev/zero", code.join("zero/.git/HEAD")).unwrap();
        fs::remove_file(code.join("git/config/.git/config")).unwrap();
        for path in ["pipe/.git/HEAD", "git/config/.git/config"] {
            let pipe = Command::new("mkfifo").arg(code.join(path)).status();
            assert!(pipe.unwrap().success());
        }
        repository("git/long", main, &format!("{}:o", "a.".repeat(30_000)));
        let locked = code.join("locked");
        fs::create_dir(&locked).unwrap();
        let lock = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
        lock(0o000);

        let rows = list(&only(&root).unwrap()).await;
        lock(0o755);
        let rows = rows.unwrap();
        let shown: Vec<_> = rows
            .iter()
            .map(|row| (row.id.as_str(), row.title.as_str(), row.meta.text.as_str()))
            .collect();
        let expected = [
            ("a/b/two", "two", "01234567"),
            ("a/one", "one", "main"),
            ("git/common", "common", "main"),
            ("git/config", "config", "main"),
            ("git/long", "long", "main"),
            ("git/main", "main", "main"),
            ("pipe", "pipe", ""),
            ("three", "three", "fix/it"),
            ("web", "web", "main"),
            ("zero", "zero", ""),
        ];
        assert_eq!(shown, expected);
        let link = |row: &Row| row.actions.get(3).map(|action| action.effect.clone());
        let open = |link: &str| Some(Effect::Open(link.into()));
        let links = [
            None,
            open("https://git.example/owner/one"),
            open("https://git.example/o/git"),
            None,
            None,
            open("https://git.example/o/git"),
            open("https://git.example/o/endless"),
            open("https://git.example/o/three"),
            open("http://git.example:3000/o/web"),
            open("https://git.example/o/endless"),
        ];
        assert_eq!(rows.iter().map(link).collect::<Vec<_>>(), links);
        for path in ["a/one", "three"] {
            assert!(!code.join(path).join("trap").exists());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
