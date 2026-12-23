//! Extensions: a module for each folder that the user adds to the
//! configuration. `services::extensions` holds the rules, this the last lists.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Context, Global, SharedString};
use services::extensions::{self, Effect, Extension, Manifest, Row, RowAction};
use services::process;
use services::widgets::Widget;
use ui::patterns::WIDGET_CARDS;
use ui::{IconName, Level, format};

use crate::config::{Config, extensions_dir};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::config::ModulesConfig;
use crate::launcher::content::{Content, EmptyView, Inspector, Item, List, Meta, Section};
use crate::launcher::modules::REGISTRY;
use crate::launcher::page::{LauncherPage, ModuleMeta, Page};

/// Before a folder name, so that it never is the id of a built-in module.
const ID: &str = "ext:";
/// A longer text at the end of a row would leave no room for its title.
const META_CHARS: usize = 24;
const PROGRAM_CHARS: usize = 200;

#[derive(Default)]
struct Extensions {
    found: Vec<Extension>,
    /// By extension id.
    lists: HashMap<String, Listing>,
}

impl Global for Extensions {}

#[derive(Default)]
struct Listing {
    /// The last good list and when it came.
    last: Option<(Instant, Vec<Row>)>,
    /// Why the run after it failed.
    error: Option<SharedString>,
    running: bool,
}

/// The extensions, each refused if its prefix clashes with one of `config`.
pub fn find(config: &ModulesConfig) -> Vec<Extension> {
    let Ok(dir) = extensions_dir() else {
        return Vec::new();
    };
    let metas: Vec<ModuleMeta> = REGISTRY.iter().map(|d| d.meta(config)).collect();
    let native: Vec<&str> = metas.iter().flat_map(ModuleMeta::prefixes).collect();
    extensions::scan(&dir, &native)
}

/// Look for the extensions again. It starts no program.
pub fn refresh(cx: &mut App) {
    let found = find(&Config::global(cx).launcher.modules);
    set_found(found, cx);
}

fn set_found(found: Vec<Extension>, cx: &mut App) {
    let extensions = cx.default_global::<Extensions>();
    let loads = |id: &String| found.iter().any(|e| e.id == *id && e.manifest.is_ok());
    extensions.lists.retain(|id, _| loads(id));
    extensions.found = found;
}

/// What the last [`refresh`] found.
fn found(cx: &App) -> &[Extension] {
    let extensions = cx.try_global::<Extensions>();
    extensions.map_or(&[], |extensions| &extensions.found)
}

/// The modules of the launcher.
pub fn metas(cx: &App) -> Vec<ModuleMeta> {
    let has_page = |e: &&Extension| e.manifest.as_ref().map_or(true, Manifest::has_list);
    found(cx).iter().filter(has_page).map(meta).collect()
}

/// The cards of the launcher, each with its name.
pub fn widgets(cx: &App) -> Vec<(Widget, SharedString)> {
    let widget = |extension: &Extension| {
        let manifest = extension.manifest.as_ref().ok()?;
        let widget = Widget {
            id: extension.id.clone(),
            file: manifest.widget()?.to_path_buf(),
        };
        Some((widget, manifest.name.clone().into()))
    };
    let widgets = found(cx).iter().filter_map(widget);
    widgets.take(WIDGET_CARDS).collect()
}

fn meta(extension: &Extension) -> ModuleMeta {
    let id = &extension.id;
    let build = |meta: &ModuleMeta, cx: &mut App| {
        let id = meta.id.strip_prefix(ID).unwrap_or_default().to_string();
        Page::new(cx.new(|cx| ExtensionPage::new(id, cx)))
    };
    let base = ModuleMeta {
        id: format!("{ID}{id}").into(),
        prefix: SharedString::default(),
        aliases: Vec::new(),
        name: id.clone().into(),
        icon: IconName::CircleAlert,
        description: SharedString::default(),
        build,
        preview: None,
    };
    match &extension.manifest {
        Ok(manifest) => ModuleMeta {
            prefix: manifest.prefix.clone().into(),
            name: manifest.name.clone().into(),
            icon: icon(&manifest.icon, IconName::Layers),
            description: format!("Extension from the folder {id}").into(),
            ..base
        },
        // It has no prefix to show.
        Err(error) => ModuleMeta {
            description: error.clone().into(),
            preview: Some(|meta, _| {
                Inspector::new(meta.name.clone()).subtitle(meta.description.clone())
            }),
            ..base
        },
    }
}

fn icon(name: &str, default: IconName) -> IconName {
    name.parse().unwrap_or(default)
}

/// Run the program of `id`, unless it runs now. The run goes on when the
/// launcher closes, for the next time it opens.
fn run(id: &str, cx: &mut App) {
    let extensions = cx.default_global::<Extensions>();
    let found = extensions.found.iter().find(|e| e.id == id);
    let Some(Ok(manifest)) = found.map(|extension| extension.manifest.clone()) else {
        return;
    };
    let listing = extensions.lists.entry(id.to_string()).or_default();
    if std::mem::replace(&mut listing.running, true) {
        return;
    }
    let work = tokio::spawn(async move { extensions::list(&manifest).await });
    let id = id.to_string();
    cx.spawn(async move |cx| {
        let done = work.await.unwrap_or_else(|err| Err(err.to_string()));
        cx.update(|cx| store(&id, done, cx));
    })
    .detach();
}

fn store(id: &str, done: Result<Vec<Row>, String>, cx: &mut App) {
    // The folder can be gone by now.
    let Some(listing) = cx.default_global::<Extensions>().lists.get_mut(id) else {
        return;
    };
    listing.running = false;
    match done {
        Ok(rows) => {
            listing.last = Some((Instant::now(), rows));
            listing.error = None;
        }
        Err(error) => listing.error = Some(error.into()),
    }
}

struct ExtensionPage {
    id: String,
    /// When and why an action started nothing. A newer list hides it.
    not_started: Option<(Instant, SharedString)>,
}

impl ExtensionPage {
    fn new(id: String, cx: &mut Context<Self>) -> Self {
        cx.observe_global::<Extensions>(|_, cx| cx.notify())
            .detach();
        if is_old(&id, cx) {
            run(&id, cx);
        }
        Self {
            id,
            not_started: None,
        }
    }

    fn item(&self, row: &Row, default: IconName, cx: &Context<Self>) -> Item {
        let mut meta = Meta::default();
        if !row.meta.text.is_empty() {
            meta = Meta::text(format::truncate(&row.meta.text, META_CHARS));
        }
        if let Some(level) = level(&row.meta.level) {
            meta = meta.dot(level);
        }
        let actions = row.actions.iter().map(|action| self.action(action, cx));
        let mut item = Item::new(format!("row:{}", row.id), row.title.clone())
            .icon(icon(&row.icon, default))
            .keywords(row.keywords.clone())
            .meta(meta)
            .actions(actions.fold(ActionPanel::new(), ActionPanel::action))
            .action(Self::reload("Reload", cx));
        if !row.subtitle.is_empty() {
            item = item.subtitle(row.subtitle.clone());
        }
        item
    }

    fn action(&self, action: &RowAction, cx: &Context<Self>) -> Action {
        let title = action.title.clone();
        match &action.effect {
            Effect::Open(link) => Action::open(link.clone()).title(title),
            Effect::Copy(text) => Action::copy(text.clone()).title(title),
            Effect::Run(program, args) => {
                let (program, args) = (program.clone(), args.clone());
                Action::listener(title, cx, move |page: &mut Self, _, cx| {
                    page.start(&program, &args, cx)
                })
                .icon(IconName::Play)
            }
        }
    }

    fn start(&mut self, program: &str, args: &[String], cx: &mut Context<Self>) -> Outcome {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match process::spawn_silent(program, &args) {
            Ok(()) => Outcome::Close,
            Err(err) => {
                let program = format::truncate(program, PROGRAM_CHARS);
                let error = format!("{program}: {err}").into();
                self.not_started = Some((Instant::now(), error));
                cx.notify();
                Outcome::Stay
            }
        }
    }

    fn reload(title: &'static str, cx: &Context<Self>) -> Action {
        Action::listener(title, cx, |page, _, cx| {
            page.not_started = None;
            run(&page.id, cx);
            cx.notify();
            Outcome::Stay
        })
        .icon(IconName::Refresh)
        .shortcut("ctrl-r")
    }
}

fn is_old(id: &str, cx: &App) -> bool {
    let Some(extensions) = cx.try_global::<Extensions>() else {
        return false;
    };
    let found = extensions.found.iter().find(|e| e.id == id);
    let Some(Ok(manifest)) = found.map(|extension| &extension.manifest) else {
        return false;
    };
    let last = extensions.lists.get(id).and_then(|l| l.last.as_ref());
    last.is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(manifest.refresh))
}

/// `None` draws no dot.
fn level(name: &str) -> Option<Level> {
    match name {
        "accent" => Some(Level::Accent),
        "success" => Some(Level::Success),
        "warning" => Some(Level::Warning),
        "error" => Some(Level::Error),
        "muted" => Some(Level::Muted),
        _ => None,
    }
}

fn error_item(id: &'static str, title: &'static str, error: &SharedString) -> Item {
    Item::new(id, title)
        .subtitle(error.clone())
        .icon(IconName::CircleAlert)
}

fn copy_error(error: &SharedString) -> Action {
    Action::copy(error.clone()).title("Copy Error")
}

impl LauncherPage for ExtensionPage {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let this = &*self;
        let Some(extensions) = cx.try_global::<Extensions>() else {
            return List::new();
        };
        let Some(extension) = extensions.found.iter().find(|e| e.id == this.id) else {
            return List::new();
        };
        let manifest = match &extension.manifest {
            Ok(manifest) => manifest,
            Err(error) => {
                let title = format!("The extension {} did not load", this.id);
                return List::new().empty(EmptyView::new(title).description(error.clone()));
            }
        };

        let none = Listing::default();
        let listing = extensions.lists.get(&this.id).unwrap_or(&none);
        let mut errors = Section::untitled().notice();
        let is_newer = |since: &Instant| listing.last.as_ref().is_some_and(|(at, _)| at > since);
        if let Some((since, error)) = &this.not_started
            && !is_newer(since)
        {
            errors = errors.item(
                error_item("not-started", "Could not start", error)
                    .action(copy_error(error))
                    .action(Self::reload("Reload", cx)),
            );
        }
        if let Some(error) = &listing.error {
            errors = errors.item(
                error_item("not-updated", "Could not update", error)
                    .action(Self::reload("Retry", cx))
                    .action(copy_error(error)),
            );
        }
        let default = icon(&manifest.icon, IconName::Layers);
        let rows = listing.last.iter().flat_map(|(_, rows)| rows);
        let items: Vec<Item> = rows.map(|row| this.item(row, default, cx)).collect();
        List::new()
            .placeholder(format!("Search {}…", manifest.name))
            .unit("item")
            .loading(listing.running)
            .actions(ActionPanel::new().action(Self::reload("Reload", cx)))
            .section(errors)
            .section(Section::untitled().items(items))
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;

    use gpui::{Entity, Keystroke, TestAppContext, VisualTestContext};

    use super::*;

    /// A good extension that never starts here, a refused one, and a widget.
    fn found(test: &str) -> Vec<Extension> {
        let root = std::env::temp_dir().join(format!("gpuishell-{test}-{}", std::process::id()));
        for (id, schema) in [("good", 1), ("newer", 2)] {
            let dir = root.join(id);
            fs::create_dir_all(&dir).unwrap();
            let keys = "name = 'Good'\nexec = 'run'\nprefix = ';good'\nicon = 'zap'\nrefresh = 600";
            fs::write(
                dir.join("extension.toml"),
                format!("schema = {schema}\n{keys}"),
            )
            .unwrap();
            fs::write(dir.join("run"), "").unwrap();
            fs::set_permissions(dir.join("run"), Permissions::from_mode(0o755)).unwrap();
        }
        let widget = root.join("widget");
        fs::create_dir_all(&widget).unwrap();
        let keys = "schema = 1\nname = 'Card'\nwidget = 'W.svelte'";
        fs::write(widget.join("extension.toml"), keys).unwrap();
        fs::write(widget.join("W.svelte"), "").unwrap();
        let found = extensions::scan(&root, &[]);
        assert!(found[2].manifest.is_ok());
        fs::remove_dir_all(root).unwrap();
        found
    }

    #[gpui::test]
    fn only_a_good_extension_with_a_widget_has_a_card(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert!(widgets(cx).is_empty());
            let found = found("widgets");
            let card = found[2].clone();
            set_found(found, cx);
            let cards = widgets(cx);
            assert_eq!(cards.len(), 1);
            assert_eq!((&*cards[0].0.id, &*cards[0].1), ("widget", "Card"));
            assert!(cards[0].0.file.ends_with("widget/W.svelte"));

            set_found(vec![card; WIDGET_CARDS + 1], cx);
            assert_eq!(widgets(cx).len(), WIDGET_CARDS);
        });
    }

    fn rows(items: &str) -> Vec<Row> {
        let table: toml::Table = toml::from_str(items).unwrap();
        table["items"].clone().try_into().unwrap()
    }

    fn titles(page: &Entity<ExtensionPage>, cx: &mut VisualTestContext) -> Vec<String> {
        page.update(cx, |page, cx| {
            let sections = page.content("no match", cx).sections;
            assert!(sections[0].exact && !sections[1].exact);
            let items = sections.iter().flat_map(|section| section.items.iter());
            items.map(|item| item.title.to_string()).collect()
        })
    }

    #[test]
    fn a_prefix_keeps_the_default_prefixes_as_they_are() {
        let config = ModulesConfig::default();
        let metas: Vec<ModuleMeta> = REGISTRY.iter().map(|d| d.meta(&config)).collect();
        let native: Vec<&str> = metas.iter().flat_map(ModuleMeta::prefixes).collect();
        let clash = |prefix| extensions::prefix_clash(prefix, &native, &[";taken"]);
        for refused in [";clip", ";c", ";clipx", ";svcs", ";taken"] {
            assert!(clash(refused).is_some(), "{refused}");
        }
        for accepted in [";proj", ";ssh", ";takenx"] {
            assert_eq!(clash(accepted), None, "{accepted}");
        }
    }

    #[gpui::test]
    fn an_extension_is_a_module_and_a_refused_one_shows_why(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|_, cx| set_found(found("module"), cx));
        let metas = cx.update(|_, cx| metas(cx));
        let ids: Vec<_> = metas.iter().map(|meta| meta.id.as_ref()).collect();
        assert_eq!(ids, ["ext:good", "ext:newer"]);
        assert_eq!((&*metas[0].prefix, &*metas[0].name), (";good", "Good"));
        assert_eq!(metas[0].icon, IconName::Zap);
        assert_eq!(metas[1].prefixes().count(), 0);
        assert_eq!(&*metas[1].name, "newer");
        assert!(metas[1].description.contains("The only `schema` is 1"));

        let page = cx.update(|_, cx| cx.new(|cx| ExtensionPage::new("newer".into(), cx)));
        page.update(cx, |page, cx| {
            let content = page.content("", cx);
            assert!(content.sections.is_empty() && content.empty.is_some());
        });
        cx.update(|_, cx| assert!(cx.global::<Extensions>().lists.is_empty()));
    }

    #[gpui::test]
    fn a_failed_run_keeps_the_last_list_under_its_error(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|_, cx| {
            set_found(found("failed-run"), cx);
            let lists = &mut cx.global_mut::<Extensions>().lists;
            lists.insert("good".into(), Listing::default());
            let items = r#"
                [[items]]
                id = "a"
                title = "A"
                meta = { text = "m", level = "warning" }
                actions = [
                    { title = "Go", run = ["gpuishell-no-such-program"] },
                    { title = "Take", copy = "it" },
                ]
                [[items]]
                id = "b"
                title = "B"
                icon = "no-such-icon"
                meta = { level = "loud" }
            "#;
            store("good", Ok(rows(items)), cx);
        });
        let page = cx.update(|_, cx| cx.new(|cx| ExtensionPage::new("good".into(), cx)));
        assert_eq!(titles(&page, cx), ["A", "B"]);

        let items = page.update(cx, |page, cx| {
            page.content("", cx).sections[1].items.clone()
        });
        let names = |item: &Item| -> Vec<String> {
            let actions = item.actions.iter();
            actions.map(|action| action.title.to_string()).collect()
        };
        assert_eq!(names(&items[0]), ["Go", "Take", "Reload"]);
        assert_eq!(names(&items[1]), ["Reload"]);
        assert_eq!(items[0].meta.dot, Some(Level::Warning));
        assert!(items[1].meta.is_empty());

        cx.update(|_, cx| store("good", Err("no network".into()), cx));
        assert_eq!(titles(&page, cx), ["Could not update", "A", "B"]);

        let go = items[0].actions.get(0).unwrap().clone();
        let outcome = cx.update(|window, cx| go.run(window, cx));
        assert!(matches!(outcome, Outcome::Stay));
        assert_eq!(titles(&page, cx)[0], "Could not start");
        let take = items[0].actions.get(1).unwrap().clone();
        cx.update(|window, cx| take.run(window, cx));
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("it"));

        // The page reloads: a run that goes on is not started again.
        let error = page.update(cx, |page, cx| {
            page.content("", cx).sections[0].items[0].clone()
        });
        let key = Keystroke::parse("ctrl-r").unwrap();
        let reload = error.actions.iter().find(|action| action.matches(&key));
        let reload = reload.unwrap().clone();
        cx.update(|window, cx| {
            let lists = &mut cx.global_mut::<Extensions>().lists;
            lists.get_mut("good").unwrap().running = true;
            reload.run(window, cx)
        });
        assert_eq!(titles(&page, cx), ["Could not update", "A", "B"]);

        cx.update(|window, cx| go.run(window, cx));
        assert_eq!(titles(&page, cx)[0], "Could not start");
        cx.update(|_, cx| store("good", Ok(rows("items = []")), cx));
        assert_eq!(titles(&page, cx), [""; 0]);
        cx.update(|_, cx| set_found(Vec::new(), cx));
        cx.update(|_, cx| assert!(cx.global::<Extensions>().lists.is_empty()));
    }
}
