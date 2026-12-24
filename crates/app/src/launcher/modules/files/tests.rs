use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;

use gpui::{Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};

use tokio::sync::oneshot::error::TryRecvError;

use super::find::ROWS;
use super::*;
use crate::keybinds::shell_binds;
use crate::launcher::{Launcher, tests::open};

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str, files: &[&str]) -> Self {
        let name = format!("gpuishell-explorer-{}-{name}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        let temp = Self(dir.canonicalize().unwrap());
        for file in files {
            temp.file(file);
        }
        temp
    }

    fn file(&self, name: impl AsRef<Path>) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "text").unwrap();
    }

    fn find(&self, query: &str) -> Find {
        Find {
            query: query.into(),
            dir: Some(self.0.clone()),
            by_date: false,
            hidden: false,
            listing: None,
            walk: None,
            select: None,
        }
    }

    fn search(&self, query: &str) -> Find {
        let walk = files::walk(&self.0, false, || true).unwrap();
        Find {
            walk: Some((self.0.clone(), Arc::new(walk))),
            ..self.find(query)
        }
    }

    fn held(&self, name: &str, moves: bool) -> Held {
        let entry = files::entries([self.0.join(name)]).next().unwrap();
        Held {
            entry: Arc::new(entry),
            moves,
        }
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(find: Find) -> Rows {
    find.run(|| true).0
}

fn names(entries: &[Arc<Entry>]) -> Vec<&str> {
    entries.iter().map(|entry| entry.name.as_str()).collect()
}

#[test]
fn a_path_splits_at_its_last_slash() {
    let home = files::home().unwrap();
    let split = |query| typed_path(query).map(|(dir, name)| (dir, name.to_string()));
    let at = |dir: &Path, name: &str| Some((dir.to_path_buf(), name.to_string()));
    assert_eq!(split("~"), at(&home, ""));
    assert_eq!(split("~/"), at(&home, ""));
    assert_eq!(split("~/a/b"), at(&home.join("a"), "b"));
    assert_eq!(split("/"), at(Path::new("/"), ""));
    assert_eq!(split("/etc/pas"), at(Path::new("/etc"), "pas"));
    for query in ["", "a/b", "~a"] {
        assert_eq!(split(query), None, "{query}");
    }
}

#[test]
fn a_folder_lists_filters_and_then_searches_below() {
    let temp = Temp::new("list", &["a10", "a2", ".secret", "sub/a3", "sub/deep/b"]);
    let rows = run(temp.search(""));
    assert_eq!(names(&rows.here), ["sub", "a2", "a10"]);
    assert_eq!((rows.away.len(), rows.concealed), (0, 1));

    let rows = run(temp.search("a"));
    assert_eq!(names(&rows.here), ["a2", "a10"]);
    assert_eq!(names(&rows.away), ["a3"]);
    assert_eq!((rows.total, rows.concealed), (3, 0));

    assert_eq!(names(&run(temp.find(".sec")).here), [".secret"]);

    let typed = format!("{}/sub/a", temp.0.display());
    let rows = run(temp.search(&typed));
    assert_eq!(names(&rows.here), ["a3"]);
    assert!(rows.away.is_empty());
}

#[test]
fn a_folder_that_does_not_list_tells_why() {
    let temp = Temp::new("reason", &["file"]);
    for (name, why) in [
        ("gone/", "It does not exist"),
        ("file/", "It is not a folder"),
    ] {
        let rows = run(temp.find(&format!("{}/{name}", temp.0.display())));
        assert_eq!(rows.reason.as_deref(), Some(why));
        assert!(rows.here.is_empty());
    }
}

#[test]
fn a_new_folder_is_offered_only_for_a_free_name() {
    let temp = Temp::new("new", &["taken", ".hidden"]);
    let offered = |query: &str| run(temp.find(query)).new_folder;
    assert!(offered("free"));
    assert!(offered("take"));
    let long = "x".repeat(256);
    for query in ["", ".", "..", "a/b", "taken", ".hidden", "/free", &long] {
        assert!(!offered(query), "{query}");
    }
}

#[test]
fn a_list_stops_at_its_limit_but_shows_the_selected_entry() {
    let temp = Temp::new("limit", &[]);
    for ix in 0..ROWS + 50 {
        temp.file(ix.to_string());
    }
    let select = temp.0.join((ROWS + 20).to_string());
    let rows = run(Find {
        select: Some(select.clone()),
        ..temp.find("")
    });
    assert_eq!((rows.here.len(), rows.total), (ROWS, ROWS + 50));
    assert_eq!(rows.here[ROWS - 1].path, select);
}

#[test]
fn a_protected_entry_has_no_move_no_rename_and_no_trash() {
    let temp = Temp::new("protected", &["file"]);
    let entry = run(temp.find("")).here[0].clone();
    let titles = |protected| -> Vec<String> {
        let entry = Entry {
            protected,
            ..Entry::clone(&entry)
        };
        let actions = own_actions(&Arc::new(entry), false);
        actions.iter().map(|a| a.title.to_string()).collect()
    };
    let own = [
        "Open",
        "Open With…",
        "Copy Path",
        "Copy File",
        "Open in Terminal",
        "Copy To…",
    ];
    assert_eq!(titles(true), own);
    let more = ["Move To…", "Rename…", "Move to Trash"];
    assert_eq!(titles(false)[own.len()..], more);
}

#[test]
fn a_broken_link_does_not_open() {
    let temp = Temp::new("broken", &[]);
    symlink("gone", temp.0.join("link")).unwrap();
    let entry = &run(temp.find("")).here[0];
    let actions = own_actions(entry, true);
    let titles: Vec<_> = actions.iter().map(|a| a.title.to_string()).collect();
    assert_eq!(titles[..2], ["Show in Folder", "Copy Path"]);
    assert!(titles.iter().all(|title| !title.starts_with("Open With")));
}

#[test]
fn a_selected_hidden_entry_shows() {
    let temp = Temp::new("select", &["a", ".b", ".c"]);
    let rows = run(Find {
        select: Some(temp.0.join(".b")),
        ..temp.find("")
    });
    assert_eq!(names(&rows.here), [".b", "a"]);
    assert_eq!(rows.concealed, 1);
}

#[test]
fn a_renamed_entry_shows_even_when_the_filter_does_not_match_it() {
    let temp = Temp::new("renamed", &["a1", "new", "sub/a2", "sub/other"]);
    let renamed = |path: &str| {
        run(Find {
            select: Some(temp.0.join(path)),
            ..temp.search("a")
        })
    };
    let rows = renamed("new");
    assert_eq!(names(&rows.here), ["new", "a1"]);
    assert_eq!(names(&rows.away), ["a2"]);
    let rows = renamed("sub/other");
    assert_eq!(names(&rows.here), ["a1"]);
    assert_eq!(names(&rows.away), ["other", "a2"]);
}

#[test]
fn a_name_that_is_not_utf8_has_its_own_row() {
    let temp = Temp::new("bytes", &[]);
    for name in [b"a\xff", b"a\xfe"] {
        temp.file(OsStr::from_bytes(name));
    }
    let here = run(temp.find("a")).here;
    assert_eq!(here.len(), 2);
    assert_ne!(id(&here[0].path), id(&here[1].path));
}

fn press(key: &'static str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

fn explore<'a>(
    temp: &Temp,
    cx: &'a mut TestAppContext,
) -> (Entity<Launcher>, &'a mut VisualTestContext) {
    cx.update(ui::init);
    let (launcher, _, cx) = open(cx);
    let dir = temp.0.clone();
    launcher.update(cx, |this, cx| {
        let page = cx.new(|cx| FilesModule::new(Some(dir), None, cx));
        this.push(Page::new(page), None, cx);
    });
    cx.run_until_parked();
    (launcher, cx)
}

fn shown(launcher: &Entity<Launcher>, cx: &VisualTestContext) -> (String, String) {
    launcher.read_with(cx, |this, _| {
        let selected = this.selected_item().map(|item| item.title.to_string());
        let page = this.breadcrumb().pop().unwrap().to_string();
        (page, selected.unwrap_or_default())
    })
}

fn pair(page: &str, selected: &str) -> (String, String) {
    (page.into(), selected.into())
}

/// Hold an entry of `temp`, but leave out the start page: it lists the files of
/// the user.
fn hold_entry(temp: &Temp, name: &str, moves: bool, cx: &mut VisualTestContext) {
    let held = temp.held(name, moves);
    cx.update(|window, cx| {
        let outcome = hold(&held.entry, moves).run(window, cx);
        assert!(matches!(outcome, Outcome::Push(_)));
    });
    cx.run_until_parked();
}

/// The title of the first row, and what its actions are.
fn first_row(launcher: &Entity<Launcher>, cx: &VisualTestContext) -> (String, Vec<String>) {
    launcher.read_with(cx, |this, _| {
        let item = this.item(&this.entries[0]).unwrap();
        let actions = item.actions.iter().map(|a| a.title.to_string()).collect();
        (item.title.to_string(), actions)
    })
}

fn go_to(query: &str, cx: &mut VisualTestContext) {
    press("ctrl-a", cx);
    cx.simulate_input(query);
    cx.run_until_parked();
}

#[gpui::test]
fn a_held_entry_goes_to_the_folder_that_the_list_shows(cx: &mut TestAppContext) {
    let temp = Temp::new("held", &["a", "file", "sub/b"]);
    fs::create_dir(temp.0.join("sub/empty")).unwrap();
    let root = folder_name(&temp.0);
    let (launcher, cx) = explore(&temp, cx);
    press("down", cx);
    hold_entry(&temp, "file", false, cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "a"));
    let (title, actions) = first_row(&launcher, cx);
    assert_eq!(title, format!("Copy “file” to {}", tilde(&temp.0)));
    assert_eq!(actions[..2], ["Copy Here", "Cancel"]);
    assert_eq!(actions.iter().filter(|a| *a == "Copy Here").count(), 1);

    cx.simulate_input("a");
    cx.run_until_parked();
    assert_eq!(shown(&launcher, cx), pair(&root, "a"));

    let sub = temp.0.join("sub");
    go_to(&format!("{}/", sub.display()), cx);
    let (title, _) = first_row(&launcher, cx);
    assert!(title.starts_with(&format!("Copy “file” to {}", tilde(&sub))));
    assert_eq!(shown(&launcher, cx), pair(&root, "empty"));

    go_to(&format!("{}/gone/", temp.0.display()), cx);
    let (title, actions) = first_row(&launcher, cx);
    assert_eq!(title, "Choose a folder for “file”");
    assert_eq!(actions[0], "Cancel");
    assert!(!actions.contains(&"Copy Here".into()));

    go_to(&format!("{}/empty/", sub.display()), cx);
    let (title, _) = first_row(&launcher, cx);
    assert_eq!(shown(&launcher, cx), pair(&root, &title));
    press("shift-enter", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, ""));
}

#[gpui::test]
fn a_held_entry_with_a_long_name_still_names_its_folders(cx: &mut TestAppContext) {
    let name = "a long name of a holiday picture.png";
    let temp = Temp::new("long", &[name, "sub/b"]);
    let (launcher, cx) = explore(&temp, cx);
    hold_entry(&temp, name, false, cx);
    press("enter", cx);
    let sub = temp.0.join("sub");
    let (title, _) = first_row(&launcher, cx);
    assert_eq!(title, format!("Copy “a long name …” to {}", tilde(&sub)));
    launcher.read_with(cx, |this, cx| {
        let item = this.item(&this.entries[0]).unwrap();
        let inspector = item.inspector_or_default(cx);
        let facts = inspector.facts.iter().map(|f| (&*f.label, &*f.value));
        let (from, to) = (tilde(&temp.0), tilde(&sub));
        assert_eq!(facts.collect::<Vec<_>>(), [("From", &*from), ("To", &*to)]);
        assert_eq!(inspector.title, name);
    });
}

#[gpui::test]
fn a_notice_tells_why_the_folder_does_not_open(cx: &mut TestAppContext) {
    let temp = Temp::new("closed", &["file"]);
    let (launcher, cx) = explore(&temp, cx);
    let subtitles = |cx: &VisualTestContext| -> Vec<Option<SharedString>> {
        launcher.read_with(cx, |this, cx| {
            let items = this.entries.iter().map(|entry| this.item(entry).unwrap());
            items
                .map(|item| item.inspector_or_default(cx).subtitle)
                .collect()
        })
    };
    hold_entry(&temp, "file", false, cx);
    cx.update(|_, cx| {
        cx.update_global::<Files, _>(|files, _| files.begin(Path::new("/to")).map(drop))
    });
    go_to(&format!("{}/gone/", temp.0.display()), cx);
    let why = Some("This folder does not open. It does not exist".into());
    assert_eq!(subtitles(cx), std::slice::from_ref(&why));
    cx.update(|_, cx| {
        let held = temp.held("file", false);
        cx.update_global::<Files, _>(|files, _| files.held = Some(held));
    });
    cx.run_until_parked();
    assert_eq!(subtitles(cx), [None, why]);
}

#[gpui::test]
fn a_move_stays_out_of_its_own_folder(cx: &mut TestAppContext) {
    let temp = Temp::new("move", &["file", "sub/b"]);
    let (launcher, cx) = explore(&temp, cx);
    hold_entry(&temp, "file", true, cx);
    let (title, _) = first_row(&launcher, cx);
    assert_eq!(title, "Choose a folder for “file”");
    press("enter", cx);
    let (title, actions) = first_row(&launcher, cx);
    let sub = tilde(&temp.0.join("sub"));
    assert_eq!(title, format!("Move “file” to {sub}"));
    assert_eq!(actions[0], "Move Here");
}

#[gpui::test]
fn the_start_page_takes_a_held_entry_only_for_a_typed_path(cx: &mut TestAppContext) {
    let temp = Temp::new("start", &["file"]);
    let (_, cx) = explore(&temp, cx);
    let held = temp.held("file", false);
    let page = cx.new(|cx| FilesModule::new(None, None, cx));
    page.update(cx, |page, _| {
        for (query, target) in [("", None), ("a", None), ("/", Some(PathBuf::from("/")))] {
            page.rows = Some(Rows {
                query: query.into(),
                ..Default::default()
            });
            assert_eq!(page.target(&held), target, "{query}");
        }
    });
}

#[gpui::test]
fn a_held_entry_does_not_go_to_the_folder_before(cx: &mut TestAppContext) {
    let temp = Temp::new("before", &["file", "sub/b"]);
    let (launcher, cx) = explore(&temp, cx);
    hold_entry(&temp, "file", false, cx);
    launcher.update_in(cx, |this, window, cx| {
        let query = format!("{}/sub/", temp.0.display());
        this.input
            .update(cx, |input, cx| input.set_value(query, cx));
        this.sync(cx);
        this.refresh(cx);
        for title in ["Copy Here", "Cancel"] {
            let item = this.item(&this.entries[0]).unwrap();
            let action = item.actions.iter().find(|a| a.title == title).unwrap();
            action.clone().run(window, cx);
        }
        let files = cx.global::<Files>();
        assert!(files.held.is_some() && files.work.is_none());
    });
}

#[test]
fn one_copy_runs_at_a_time() {
    let temp = Temp::new("one", &["file"]);
    let held = temp.held("file", false);
    let mut files = Files {
        held: Some(held.clone()),
        ..Default::default()
    };
    let (_, title, mut stopped) = files.begin(Path::new("/to")).unwrap();
    assert_eq!(title, "Copying “file” to /to");
    assert!(files.held.is_none());

    files.held = Some(held);
    assert!(files.begin(Path::new("/to")).is_none());
    assert!(files.held.is_some());

    assert!(
        stopped
            .try_recv()
            .is_err_and(|err| err == TryRecvError::Empty)
    );
    files.end();
    assert!(files.begin(Path::new("/to")).is_some());
}

#[gpui::test]
fn the_running_work_shows_and_stops(cx: &mut TestAppContext) {
    let temp = Temp::new("work", &["file"]);
    let root = folder_name(&temp.0);
    let (launcher, cx) = explore(&temp, cx);
    hold_entry(&temp, "file", false, cx);
    let (_, title, mut stopped) = cx.update(|_, cx| {
        cx.update_global::<Files, _>(|files, _| files.begin(Path::new("/to")).unwrap())
    });
    cx.run_until_parked();
    assert_eq!(first_row(&launcher, cx).0, title);
    assert_eq!(shown(&launcher, cx), pair(&root, "file"));
    press("up", cx);
    press("enter", cx);
    assert_eq!(stopped.try_recv(), Err(TryRecvError::Empty));
    press("enter", cx);
    assert_eq!(stopped.try_recv(), Err(TryRecvError::Closed));
}

#[gpui::test]
fn the_end_of_a_work_keeps_the_selected_row(cx: &mut TestAppContext) {
    let temp = Temp::new("end", &["a", "b"]);
    let root = folder_name(&temp.0);
    let (launcher, cx) = explore(&temp, cx);
    cx.update(|_, cx| changed(Some(temp.0.join("a")), cx));
    cx.run_until_parked();
    press("down", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "b"));
    cx.update(|_, cx| cx.update_global::<Files, _>(|files, _| files.end()));
    cx.run_until_parked();
    assert_eq!(shown(&launcher, cx), pair(&root, "b"));
}

#[gpui::test]
fn the_grid_holds_for_each_page_and_keeps_the_selected_row(cx: &mut TestAppContext) {
    let temp = Temp::new("grid", &["a", "sub/b", "sub/c"]);
    let (launcher, cx) = explore(&temp, cx);
    press("enter", cx);
    press("down", cx);
    press("ctrl-g", cx);
    assert_eq!(shown(&launcher, cx), pair("sub", "c"));
    launcher.read_with(cx, |this, _| assert!(this.columns() > 1));
    press("backspace", cx);
    launcher.read_with(cx, |this, _| assert!(this.columns() > 1));
    press("ctrl-g", cx);
    launcher.read_with(cx, |this, _| assert_eq!(this.columns(), 1));
}

#[gpui::test]
fn the_keys_move_between_folders(cx: &mut TestAppContext) {
    let temp = Temp::new("keys", &["one/inner", "two/deep/last", "file"]);
    let root = folder_name(&temp.0);
    let (launcher, cx) = explore(&temp, cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "one"));

    cx.simulate_input("tw");
    cx.run_until_parked();
    assert_eq!(shown(&launcher, cx), pair(&root, "two"));
    press("enter", cx);
    assert_eq!(shown(&launcher, cx), pair("two", "deep"));
    press("backspace", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "two"));
    launcher.read_with(cx, |this, _| assert_eq!(this.query(), "tw"));

    press("enter", cx);
    press("alt-up", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "two"));
    launcher.read_with(cx, |this, _| assert_eq!(this.query(), ""));
}

#[gpui::test]
fn enter_does_not_open_a_row_of_the_query_before(cx: &mut TestAppContext) {
    let temp = Temp::new("stale", &["one/inner", "two/inner"]);
    let root = folder_name(&temp.0);
    let (launcher, cx) = explore(&temp, cx);
    launcher.update_in(cx, |this, window, cx| {
        this.input
            .update(cx, |input, cx| input.set_value("two", cx));
        this.sync(cx);
        this.refresh(cx);
        assert_eq!(this.selected_item().unwrap().title, "one");
        let actions = this.current_actions().unwrap().clone();
        let outcome = actions.get(0).unwrap().run(window, cx);
        assert!(matches!(outcome, Outcome::Stay));
    });
    cx.run_until_parked();
    assert_eq!(shown(&launcher, cx), pair(&root, "two"));
}

#[gpui::test]
fn a_new_name_and_a_new_folder_show_in_the_page_below(cx: &mut TestAppContext) {
    let temp = Temp::new("change", &["a", "b", "c"]);
    let root = folder_name(&temp.0);
    let (launcher, cx) = explore(&temp, cx);
    press("down", cx);
    press("f2", cx);
    assert_eq!(shown(&launcher, cx), pair("Rename", ""));
    cx.simulate_input("z");
    cx.run_until_parked();
    press("enter", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "z"));
    assert!(temp.0.join("z").is_file() && !temp.0.join("b").exists());

    cx.simulate_input("new");
    cx.run_until_parked();
    assert_eq!(shown(&launcher, cx), pair(&root, "Create folder “new”"));
    press("enter", cx);
    assert_eq!(shown(&launcher, cx), pair("new", ""));
    assert!(temp.0.join("new").is_dir());
    press("backspace", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "new"));
}

#[gpui::test]
fn no_shell_key_takes_a_shortcut(cx: &mut TestAppContext) {
    let temp = Temp::new("shortcuts", &["file"]);
    let (launcher, cx) = explore(&temp, cx);
    hold_entry(&temp, "file", false, cx);
    let keys: Vec<Keystroke> = launcher.read_with(cx, |this, _| {
        let actions = this.current_actions().unwrap();
        let actions = (0..).map_while(|ix| actions.get(ix));
        actions.filter_map(|a| a.shortcut.clone()).collect()
    });
    assert_eq!(keys.len(), 11);
    cx.update(|window, cx| {
        for key in keys {
            let keymap = cx.key_bindings();
            let stack = window.context_stack();
            assert!(!shell_binds(&keymap.borrow(), &key, &stack), "{key:?}");
        }
    });
}

#[gpui::test]
fn the_universal_search_gets_one_row(cx: &mut TestAppContext) {
    let (_, _, cx) = open(cx);
    let page = cx.new(|cx| FilesModule::new(None, None, cx));
    page.update(cx, |page, cx| {
        let section = page.search(" plan ", cx).unwrap();
        let titles: Vec<_> = section.items.iter().map(|i| i.title.to_string()).collect();
        assert_eq!(titles, ["Search files for “plan”"]);
        assert!(!page.pending && page.rows.is_none());
    });
}

#[gpui::test]
fn the_hidden_files_show_and_hide(cx: &mut TestAppContext) {
    let temp = Temp::new("hidden", &[".a", ".b"]);
    let root = folder_name(&temp.0);
    let (launcher, cx) = explore(&temp, cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "Show 2 hidden items"));
    press("enter", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, ".a"));
    press("ctrl-h", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "Show 2 hidden items"));
}

#[gpui::test]
fn a_reload_during_a_search_keeps_the_selected_row(cx: &mut TestAppContext) {
    let temp = Temp::new("reload", &["match", "sub/matching"]);
    let root = folder_name(&temp.0);
    let (launcher, cx) = explore(&temp, cx);
    cx.simulate_input("match");
    cx.run_until_parked();
    press("down", cx);
    let selected = shown(&launcher, cx);
    assert_eq!(selected, pair(&root, "matching"));
    press("ctrl-t", cx);
    assert_eq!(shown(&launcher, cx), selected);

    press("f2", cx);
    cx.simulate_input("matched");
    cx.run_until_parked();
    press("enter", cx);
    assert_eq!(shown(&launcher, cx), pair(&root, "matched"));
}

#[gpui::test]
fn a_name_with_a_line_break_shows_in_its_field(cx: &mut TestAppContext) {
    let temp = Temp::new("break", &["a\nb"]);
    let (launcher, cx) = explore(&temp, cx);
    press("f2", cx);
    assert_eq!(shown(&launcher, cx), pair("Rename", ""));
    launcher.read_with(cx, |this, _| assert_eq!(this.query(), "a\nb"));
}
