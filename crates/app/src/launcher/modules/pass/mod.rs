//! Pass module: the passwords of the `pass` store. A password goes from `pass`
//! to `wl-copy` in a pipe, never through the memory of the shell, and no name
//! goes to a log or a notice.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use gpui::{App, AppContext, Context};
use services::{Latest, LocalSlot, clipboard, process};
use ui::{IconName, format};

use super::clipboard::{NOT_PASTED, Typed, paste_into};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{Content, EmptyView, Item, Lead, List, Section};
use crate::launcher::matcher::Ranker;
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page};
use crate::state::AppState;
use crate::task::spawn_latest;

const MAX_DEPTH: usize = 8;
/// The user can have to type a passphrase.
const PASS_TIME: Duration = Duration::from_secs(120);

impl Module for PassModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "pass",
        name: "Passwords",
        icon: IconName::Lock,
        description: "Copy, paste or generate a password with pass",
        prefix: ";pass",
        aliases: &[],
        fallback: false,
        // No name of an entry shows outside the module.
        search: None,
        build: |_, cx| Page::new(cx.new(PassModule::new)),
        preview: None,
        keys: |c| c.pass.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.pass, |c| &mut c.pass),
    };
}

pub struct PassModule {
    /// `None` while it loads, or what is missing.
    entries: Option<Result<Vec<Item>, &'static str>>,
    ranker: Ranker,
}

impl PassModule {
    fn new(cx: &mut Context<Self>) -> Self {
        Content::load_once(
            cx,
            async { load(&store()) },
            |this: &mut Self, names, cx| {
                this.entries = Some(names.map(|names| names.into_iter().map(entry).collect()));
                cx.notify();
            },
        );
        Self {
            entries: None,
            ranker: Ranker::default(),
        }
    }
}

impl LauncherPage for PassModule {
    fn content(&mut self, query: &str, _cx: &mut Context<Self>) -> Content {
        let list = List::new()
            .filtering(false)
            .placeholder("Search passwords…");
        let entries = match &self.entries {
            None => return list.loading(true),
            Some(Err(missing)) => {
                let empty = EmptyView::new("Passwords are unavailable").description(*missing);
                return list.empty(empty);
            }
            Some(Ok(entries)) => entries,
        };
        let ranked = self.ranker.rank(query, entries);
        let list = list
            .count(format::plural(ranked.len(), "password"))
            .empty(
                EmptyView::new("No matching passwords")
                    .description("Type a new name to generate one"),
            )
            .section(Section::untitled().items(ranked.iter().map(|r| entries[r.index].clone())));
        let name = query.trim();
        if entry_file(Path::new(""), name).is_none() || entries.iter().any(|e| e.title == name) {
            return list;
        }
        let owned = name.to_string();
        list.section(
            Section::new("New").item(
                Item::new("generate", format!("Generate {name}"))
                    .icon(Lead::glyph(IconName::Plus))
                    .action(
                        Action::new("Generate and Copy", move |_, cx| {
                            deliver(owned.clone(), true, false, cx)
                        })
                        .icon(IconName::Plus),
                    ),
            ),
        )
    }
}

fn entry(name: String) -> Item {
    let (copied, pasted) = (name.clone(), name.clone());
    Item::new(name.clone(), name)
        .icon(Lead::glyph(IconName::Lock))
        .actions(
            ActionPanel::new()
                .action(
                    Action::new("Copy Password", move |_, cx| {
                        deliver(copied.clone(), false, false, cx)
                    })
                    .icon(IconName::Copy),
                )
                .action(
                    Action::new("Paste Password", move |_, cx| {
                        deliver(pasted.clone(), false, true, cx)
                    })
                    .icon(IconName::Clipboard),
                ),
        )
}

/// Copy the password of `name` once the launcher is closed, so a passphrase
/// prompt can get the keys.
fn deliver(name: String, generate: bool, paste: bool, cx: &mut App) -> Outcome {
    // Now: during the prompt, the launcher can open over another window.
    let target = crate::launcher::opened_over(cx).cloned();
    crate::launcher::after_close(cx, move |cx| {
        let work = tokio::spawn(async move {
            let store = store();
            if generate {
                let made = async {
                    let command = generate_command(&store, &name)?;
                    process::succeed(command, PASS_TIME).await.map_err(reason)
                };
                made.await.map_err(|why| ("Nothing was generated", why))?;
            }
            copy(&store, &name)
                .await
                .map_err(|why| ("Nothing was copied", why))
        });
        spawn_latest(cx, &Latest::new(), work, move |copied, cx| {
            let copied = copied.unwrap_or(Err(("Nothing was copied", "the task ended".into())));
            match copied {
                Err((title, why)) => notice(title, why, cx),
                Ok(_) if !paste => {}
                Ok(false) => notice(
                    NOT_PASTED,
                    "The clipboard did not show it in time".into(),
                    cx,
                ),
                Ok(true) => {
                    let Some(target) = target else {
                        return notice(NOT_PASTED, "No window had the focus".into(), cx);
                    };
                    let pasting = paste_into(target, cx);
                    spawn_latest(cx, &Latest::new(), pasting, |typed, cx| match typed {
                        Typed::Done => {}
                        Typed::NotFocused => {
                            notice(NOT_PASTED, "The window lost the focus".into(), cx)
                        }
                        Typed::Failed(why) => notice(NOT_PASTED, why, cx),
                    });
                }
            }
        });
    });
    Outcome::Close
}

fn notice(title: &str, why: String, cx: &App) {
    AppState::notification(cx).post_local(LocalSlot::ActionFailed, title.into(), why);
}

async fn copy(store: &Path, name: &str) -> Result<bool, String> {
    let secret = process::produce(show_command(store, name)?, PASS_TIME).await;
    let copied = clipboard::copy_secret_line(secret.map_err(reason)?).await;
    copied.map_err(|err| err.to_string())
}

fn reason(err: io::Error) -> String {
    match err.kind() {
        io::ErrorKind::NotFound => "pass is not installed".into(),
        io::ErrorKind::TimedOut => "pass did not end in 2 minutes".into(),
        _ => format!("pass failed: {err}"),
    }
}

fn show_command(store: &Path, name: &str) -> Result<Command, String> {
    // For a folder, `pass show` prints a tree and exits with 0.
    match entry_file(store, name).is_some_and(|file| file.is_file()) {
        true => Ok(pass(store, "show", name)),
        false => Err("The entry does not exist".into()),
    }
}

/// `pass` with no terminal overwrites an entry with no question, so this check
/// is the only guard.
fn generate_command(store: &Path, name: &str) -> Result<Command, String> {
    let file = entry_file(store, name).ok_or("The name is not valid")?;
    match file.symlink_metadata() {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(pass(store, "generate", name)),
        _ => Err("The entry exists already".into()),
    }
}

/// `pass` gets the store too, so that it works on the file that was checked.
fn pass(store: &Path, verb: &str, name: &str) -> Command {
    let mut command = Command::new("pass");
    command
        .args([verb, "--", name])
        .env("PASSWORD_STORE_DIR", store);
    command
}

/// The file of `name`, when it can only be an entry that the list shows.
fn entry_file(store: &Path, name: &str) -> Option<PathBuf> {
    let mut file = store.to_path_buf();
    for part in name.split('/') {
        if !shown(part) {
            return None;
        }
        file.push(part);
    }
    file.as_mut_os_string().push(".gpg");
    Some(file)
}

fn shown(part: &str) -> bool {
    !part.is_empty() && !part.starts_with('.') && !part.contains(char::is_control)
}

fn store() -> PathBuf {
    let set = |key| std::env::var_os(key).filter(|value| !value.is_empty());
    match set("PASSWORD_STORE_DIR") {
        Some(dir) => dir.into(),
        None => PathBuf::from(set("HOME").unwrap_or_default()).join(".password-store"),
    }
}

/// The names of the entries, or what is missing.
fn load(store: &Path) -> Result<Vec<String>, &'static str> {
    if process::output("pass", &["version"]).is_err() {
        return Err("pass is not installed");
    }
    if !store.is_dir() {
        return Err("There is no password store: run pass init");
    }
    let mut names = Vec::new();
    scan(store, "", MAX_DEPTH, &mut names);
    names.sort_unstable();
    Ok(names)
}

fn scan(dir: &Path, folder: &str, depth: usize, names: &mut Vec<String>) {
    let Ok(files) = dir.read_dir() else {
        return;
    };
    for file in files.flatten() {
        let (path, name) = (file.path(), file.file_name());
        let Some(name) = name.to_str().filter(|name| shown(name)) else {
            continue;
        };
        if path.is_dir() {
            if depth > 0 {
                scan(&path, &format!("{folder}{name}/"), depth - 1, names);
            }
        } else if let Some(name) = name.strip_suffix(".gpg") {
            names.push(format!("{folder}{name}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;
    use std::process::Stdio;

    use super::*;

    /// A folder that a test owns, with its own gpg home once it needs one.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let dir = format!("gpuishell-pass-{name}-{}", std::process::id());
            let dir = std::env::temp_dir().join(dir);
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("store")).expect("a folder");
            Self(dir)
        }

        fn store(&self) -> PathBuf {
            self.0.join("store")
        }

        fn file(&self, name: &str) -> PathBuf {
            let file = self.store().join(name);
            fs::create_dir_all(file.parent().expect("a parent")).expect("a folder");
            fs::write(&file, name).expect("a file");
            file
        }

        fn with_gpg(&self, mut command: Command) -> Command {
            command.env("GNUPGHOME", self.0.join("gpg"));
            command
        }

        fn run(&self, program: &str, args: &[&str], input: &str) {
            let mut command = self.with_gpg(Command::new(program));
            let mut child = command
                .args(args)
                .env("PASSWORD_STORE_DIR", self.store())
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("the dev shell has it");
            let mut stdin = child.stdin.take().expect("a pipe");
            let _ = stdin.write_all(input.as_bytes());
            drop(stdin);
            assert!(child.wait().expect("ends").success(), "{program} {args:?}");
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            if self.0.join("gpg").exists() {
                self.run("gpgconf", &["--kill", "all"], "");
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn no_name_shows_outside_the_module() {
        assert!(PassModule::DESCRIPTOR.search.is_none());
        assert!(PassModule::DESCRIPTOR.preview.is_none());
    }

    #[test]
    fn the_list_holds_only_the_entries() {
        let temp = Temp::new("list");
        for file in [
            "mail.gpg",
            "web/a b.gpg",
            "web/shop/x.gpg",
            ".gpg-id",
            ".git/index.gpg",
            "web/.hidden.gpg",
            "notes.txt",
            "gpg",
        ] {
            temp.file(file);
        }
        fs::create_dir(temp.store().join("folder.gpg")).expect("a folder");
        let mut names = Vec::new();
        scan(&temp.store(), "", MAX_DEPTH, &mut names);
        names.sort_unstable();
        assert_eq!(names, ["mail", "web/a b", "web/shop/x"]);
        for name in &names {
            assert!(show_command(&temp.store(), name).is_ok());
        }
    }

    #[test]
    fn a_folder_is_no_entry() {
        let temp = Temp::new("folder");
        temp.file("web/a.gpg");
        fs::create_dir(temp.store().join("dir.gpg")).expect("a folder");
        for name in ["web", "web/", "dir", "", "b", "../store/web/a"] {
            assert!(show_command(&temp.store(), name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn generate_takes_only_a_new_name_in_the_store() {
        let temp = Temp::new("names");
        let file = temp.file("existing.gpg");
        temp.file("web/a.gpg");
        let link = temp.store().join("link.gpg");
        std::os::unix::fs::symlink("nowhere", link).expect("a link");
        let outside = file.with_extension("").display().to_string();
        for name in [
            "existing",
            "/existing",
            "web/a",
            "web//a",
            "./existing",
            "web/../existing",
            "../store/existing",
            "link",
            "",
            "/",
            "web/",
            ".git/x",
            "a\nb",
            "a\0b",
            &outside,
        ] {
            assert!(generate_command(&temp.store(), name).is_err(), "{name:?}");
        }
        assert_eq!(fs::read_to_string(file).expect("is there"), "existing.gpg");
        for name in ["new", "web/new", "new/a b", "-f", "existing/new"] {
            let command = generate_command(&temp.store(), name).expect(name);
            assert_eq!(
                command.get_args().collect::<Vec<_>>(),
                ["generate", "--", name]
            );
        }
    }

    #[tokio::test]
    async fn a_password_goes_from_pass_to_the_next_program() {
        let temp = Temp::new("gpg");
        let store = temp.store();
        let gpg = temp.0.join("gpg");
        fs::create_dir(&gpg).expect("a folder");
        temp.run("chmod", &["700", &gpg.display().to_string()], "");
        let key = [
            "--batch",
            "--passphrase",
            "",
            "--quick-gen-key",
            "test@test.invalid",
        ];
        temp.run("gpg", &key, "");
        temp.run("pass", &["init", "test@test.invalid"], "");
        temp.run(
            "pass",
            &["insert", "-m", "web/a"],
            "s3cret $x\r\nuser: me\n",
        );

        let show = async |name: &str| {
            let command = temp.with_gpg(show_command(&store, name).expect("exists"));
            let from = process::produce(command, PASS_TIME).await?;
            let mut cat = process::first_line_to(from, "cat", &[]);
            Ok::<_, io::Error>(cat.stdout(Stdio::piped()).output()?.stdout)
        };
        assert_eq!(show("web/a").await.expect("opens"), b"s3cret $x");

        for name in ["new/b", "-f"] {
            let command = temp.with_gpg(generate_command(&store, name).expect("is new"));
            process::succeed(command, PASS_TIME)
                .await
                .expect("makes it");
            assert_eq!(show(name).await.expect("opens").len(), 25);
            assert!(generate_command(&store, name).is_err());
        }

        temp.file("broken.gpg");
        assert!(show("broken").await.is_err());
        let gone = temp.with_gpg(pass(&store, "show", "gone"));
        assert!(process::produce(gone, PASS_TIME).await.is_err());
    }
}
