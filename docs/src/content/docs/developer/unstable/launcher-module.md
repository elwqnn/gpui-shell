---
title: Adding a launcher module
description: Write a launcher module against the current, unstable Rust API.
---

> **Unstable.** The `Module` and `LauncherPage` API can still change before 1.0, and
> these modules live in-tree and are written in Rust. Pages describe declarative
> views (lists, grids, details, actions, navigation). For a list that a program
> in any language prints, write an [extension](/gpui-shell/reference/extensions/)
> instead.

We'll build a `Links` module: type `;l`, filter a list of saved links, press
Enter to open one.

```toml
[launcher.modules.links]
prefix = ";l"
links = [
  { name = "GPUi Shell", url = "https://github.com/andre-brandao/gpui-shell" },
  { name = "GPUI", url = "https://gpui.rs" },
]
```

## How a module works

The launcher owns the window, the input, the selection, the drawing and the
keys. A module is a **page**: a GPUI entity implementing `LauncherPage`,
picked by its prefix, and a `Module` whose `const DESCRIPTOR` says who it
is. The text after the prefix is its query.

1. `content(query, cx)` returns a `List`: `Section`s of `Item`s, drawn as
   one-line rows in the index, or as a two-column grid with `.grid(true)`.
   An item has a title, a muted subtitle on the same line, a lead (`icon`),
   keywords, a `Meta` (text, status dot, meter), an `Inspector` and an
   `ActionPanel`.
2. The launcher fuzzy-ranks items within their sections, highlights the
   matched letters and draws only the rows on screen. Because it filters,
   it doesn't call `content` again on every keystroke, only when the page
   calls `cx.notify()`. A list with `.filtering(false)` is asked again on
   every edit and keeps the page's order.
3. Enter runs the first action, Shift+Enter the second, and Tab (or a right
   click) opens every action in the inspector, filterable by typing. An action's
   `.shortcut("ctrl-r")` runs it directly. Each action returns an `Outcome`:
   `Close`, `Stay`, `Push(page)`, `Pop`, `PopToRoot`, `SetQuery(..)` or
   `Outcome::open::<M>(query)` to scope to another module.
4. A pushed page has its own search. Esc, or Backspace on an empty search,
   pops back with the input and selection restored.

When the page's own data changes (a service updated, a scan finished), it
calls `cx.notify()` and the launcher rebuilds its content, keeping the cursor
on the same item id. `content` must not notify.

Modules are built the first time their prefix is typed, so a module that
subscribes to a service in its constructor starts it only when someone opens
the module. The modules of the universal search (Applications, Commands,
Calculator, Config, Workspaces, Clipboard, Web Search, Shell) are also built at the first
text typed on the home.

## 1. Create the module

Each module is a directory in `crates/app/src/launcher/modules/`.

```rust
// crates/app/src/launcher/modules/links/config.rs
use serde::{Deserialize, Serialize};

use super::LinksModule;
use crate::launcher::page::Module;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    /// Shown in the list and matched against the query.
    pub name: String,
    /// Opened with `xdg-open`.
    pub url: String,
}

/// `[launcher.modules.links]`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LinksConfig {
    /// Prefix that opens the module.
    pub prefix: String,
    /// Other prefixes that open it; `[]` turns them off.
    pub aliases: Vec<String>,
    /// Saved links, in display order.
    pub links: Vec<Link>,
}

impl Default for LinksConfig {
    fn default() -> Self {
        Self {
            prefix: LinksModule::DESCRIPTOR.prefix.into(),
            aliases: LinksModule::DESCRIPTOR.default_aliases(),
            links: Vec::new(),
        }
    }
}
```

A module with no settings besides its keys uses `ModuleKeys<Self>` as its
config instead (see `calculator`).

```rust
// crates/app/src/launcher/modules/links/mod.rs
//! Links module for opening saved URLs.

pub mod config;

use gpui::{AppContext, Context};
use ui::IconName;

use self::config::Link;
use crate::config::ActiveConfig;
use crate::launcher::action::Action;
use crate::launcher::content::{Content, EmptyView, Item, List};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page};

impl Module for LinksModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "links", // also its [launcher.modules.links] table
        name: "Links",
        icon: IconName::Link,
        description: "Open a saved link",
        prefix: ";l",
        aliases: &[],
        fallback: false,
        search: None, // Some(Search { position, rows }) joins the universal search
        build: |_, cx| {
            let links = cx.config().launcher.modules.links.links.clone();
            Page::new(cx.new(|_| LinksModule { links }))
        },
        preview: None,
        keys: |c| (&c.links.prefix, &c.links.aliases),
        settings: |d| Field::nested(d.id, d.name, |c| &c.links, |c| &mut c.links),
    };
}

pub struct LinksModule {
    links: Vec<Link>,
}

impl LauncherPage for LinksModule {
    fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
        List::new()
            .empty(EmptyView::new("No links").description("Add some under [launcher.modules.links]"))
            .items(self.links.iter().map(|link| {
                Item::new(link.url.clone(), link.name.clone())
                    .icon(IconName::Link)
                    .action(Action::open(link.url.clone()))
                    .action(Action::copy(link.url.clone()).title("Copy URL"))
            }))
    }
}
```

That's the whole module. Matching, highlighting, clicks, the action menu,
the act zone (`Copy URL shift enter`, the `Open` button), the default
inspector (title and actions) and the empty state are the launcher's job.

## Building blocks

All of these live in `launcher::content` and `launcher::action`.

| Want | Use |
| --- | --- |
| A list with sections | `List::new().section(Section::new("Title").count(..).items(..))`, `Item::new(id, title)`; the count defaults to the matched items |
| Data at the end of a row | `Item::meta(Meta::text(..).dot(Color::Level(Level::Success)).meter(0.6))`, `.accent()` for "current" |
| A lead | `Item::icon(..)`: a lucide `IconName`, a `Glyph*` (drawn at 14), `Lead::Image(source)`, `Lead::Swatch(color)`, `Lead::Thumbnail { .. }` |
| The selected item's inspector | `Item::inspector(Inspector::new(title).hero(Hero::..).subtitle(..).fact(label, value).related(Related::new(title).rows(..)))`; a `RelatedRow` with `.action(..)` runs it on click; `action_rows(&panel)` lists the actions |
| A message when nothing matches | `List::empty(EmptyView::new(title).description(..))`, or `List::inspector(..)` |
| Facets in the scope row | `List::facets(Facets::new(value, cx, on_change).item(Facet::new(value, title, count)))`; ← → while the search is empty |
| A grid of thumbnails | `List::new().grid(true)`; the item's lead is the picture |
| Grouped actions | `ActionPanel::new().action(..).section("Title", [..])` on an item or a view |
| A custom action | `Action::new(title, \|window, cx\| ..)`, or `Action::listener(title, cx, \|this, window, cx\| ..)` to run on the page |
| Navigation | `Action::push(title, \|cx\| Page::new(cx))`, or return `Outcome::push(entity)` / `Outcome::Pop` |
| Copy or open | `Action::copy(text)`, `Action::open(url_or_path)` |
| Loading state, breadcrumb title, placeholder, count | `.loading(bool)`, `.title(..)`, `.placeholder(..)`, `.unit("provider")` or `.count(..)` |
| Filter and order items yourself | `.filtering(false)`; `content` gets each new query |
| A group in the universal search | `fn search(&mut self, query, cx) -> Option<Section>` on the page; the launcher ranks the items and cuts the section, unless it is `Section::exact()`. A ranked section is kept until the page notifies, so it must not depend on the query. `search: Some(Search { position, rows })` in the descriptor sets its order and row limit |
| A live preview of the module row on the home | `preview: Some(fn)` in the descriptor, a `fn(&ModuleMeta, &App) -> Inspector` that reads service state; start from `meta.inspector()` |
| Background work | `Content::load(cx, &self.latest, work, \|this, out, cx\| ..)` drops a result a newer load replaced; `Content::load_once` for one-off work |
| An option list | `Item::option(current)` in the index, `option_row(label, current, action)` in the inspector, `Filter<T>` for facets over an enum |
| Deep link from elsewhere | `launcher::open(LinksModule::DESCRIPTOR.id, cx)`, or `Outcome::open::<LinksModule>(query)` from an action |

The renderer lives in `ui::patterns::launcher`: `LauncherFrame`, `IndexRow`,
`ThumbCell`, `Inspector` with `render_inspector`, the `Hero` kinds and
`ActionBar`. The "Launcher" stories in `cargo run -p story` draw each state
from fixture data through it. A `;cfg`-style miniature of a shell surface
comes from `ui::patterns::preview`, which draws the shell's own builders at
a scale, never a look of its own.

References in-tree: `apps` (a pushed page), `services` (status hero, a second
page), `theme` (facets, grid), `wallpaper` (grid, thumbnails), `shell`
(`filtering(false)`) and `sysinfo` (metric hero).

## 2. Register it

1. **`launcher/modules/mod.rs`**: `pub mod links;` and
   `links::LinksModule::DESCRIPTOR` in `REGISTRY`, at the place it should
   take in the home's MODULES list.
2. **`launcher/config.rs`**: add `pub links: LinksConfig` to `ModulesConfig`,
   which makes `[launcher.modules.links]` load. `settings` needs an
   `Editable` impl for `LinksConfig` in `launcher/modules/config/sections.rs`
   (see `WallpaperConfig`).

Prefixes must be unique. Check `?` in the launcher for the ones taken.

## 3. Try it

```bash
cargo run -- --input ";l"
```

Before the PR:

- Add a row for the module to the table in `reference/launcher.md`, at its
  place in `REGISTRY`: the test `the_launcher_table_lists_every_module` fails
  without it.
- Give every config field a doc comment, and keep the config in a file named
  `config.rs`. On a pull request to `main`, the Claude Docs workflow
  (`claude-docs.yml`) updates the reference pages from the changed
  `config.rs` files.
