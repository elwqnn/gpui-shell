//! The launcher module API.
//!
//! A module is a root [`LauncherPage`], picked by its prefix. A page is a
//! GPUI entity that describes its [`Content`]; actions can push more pages on
//! top, and Esc pops them.

use std::rc::Rc;

use gpui::{App, Context, Entity, EntityId, SharedString, Subscription};
use ui::IconName;

use super::Launcher;
use super::config::ModulesConfig;
use super::content::{Content, Inspector, Section};
use super::modules::config::schema::Field;

/// How the launcher knows a module before the module is ever built. A built-in
/// gets it from its [`Descriptor`]; one found at run time makes its own.
#[derive(Clone)]
pub struct ModuleMeta {
    pub id: SharedString,
    pub prefix: SharedString,
    pub aliases: Vec<String>,
    pub name: SharedString,
    pub icon: IconName,
    pub description: SharedString,
    pub build: Build,
    pub preview: Option<Preview>,
}

impl ModuleMeta {
    /// The prefix and its aliases; empty ones never match.
    pub fn prefixes(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.prefix.as_ref())
            .chain(self.aliases.iter().map(String::as_str))
            .filter(|prefix| !prefix.is_empty())
    }

    /// The base of a module row's inspector on the home.
    pub fn inspector(&self) -> Inspector {
        let inspector = Inspector::new(self.name.clone())
            .subtitle(self.description.clone())
            .fact("Prefix", self.prefix.clone());
        let aliases: Vec<&str> = self
            .aliases
            .iter()
            .map(String::as_str)
            .filter(|alias| *alias != self.prefix.as_ref())
            .collect();
        if aliases.is_empty() {
            inspector
        } else {
            inspector.fact("Aliases", aliases.join(" "))
        }
    }
}

pub trait LauncherPage: Sized + 'static {
    /// What the page shows for `query`. Called again whenever the page
    /// notifies, and on every search edit unless the content is a list or
    /// grid the launcher filters. Never per frame; must not notify.
    fn content(&mut self, query: &str, cx: &mut Context<Self>) -> Content;

    /// The module's group in the universal search, ranked and cut by the
    /// launcher unless the section is exact. A ranked section is kept until
    /// the page notifies, so it must not depend on `query`.
    fn search(&mut self, _query: &str, _cx: &mut Context<Self>) -> Option<Section> {
        None
    }
}

/// A built page behind a trait object, so the launcher can stack pages of
/// different types.
trait PageHandle {
    fn content(&self, query: &str, cx: &mut App) -> Content;
    fn search(&self, query: &str, cx: &mut App) -> Option<Section>;
    fn entity_id(&self) -> EntityId;
    fn observe(&self, cx: &mut Context<Launcher>) -> Subscription;
}

impl<P: LauncherPage> PageHandle for Entity<P> {
    fn content(&self, query: &str, cx: &mut App) -> Content {
        self.update(cx, |page, cx| page.content(query, cx))
    }

    fn search(&self, query: &str, cx: &mut App) -> Option<Section> {
        self.update(cx, |page, cx| page.search(query, cx))
    }

    fn entity_id(&self) -> EntityId {
        Entity::entity_id(self)
    }

    fn observe(&self, cx: &mut Context<Launcher>) -> Subscription {
        cx.observe(self, |launcher, page, cx| {
            launcher.page_notified(page.entity_id(), cx)
        })
    }
}

#[derive(Clone)]
pub struct Page(Rc<dyn PageHandle>);

impl Page {
    pub fn new<P: LauncherPage>(page: Entity<P>) -> Self {
        Self(Rc::new(page))
    }

    pub(super) fn content(&self, query: &str, cx: &mut App) -> Content {
        self.0.content(query, cx)
    }

    pub(super) fn search(&self, query: &str, cx: &mut App) -> Option<Section> {
        self.0.search(query, cx)
    }

    pub(super) fn entity_id(&self) -> EntityId {
        self.0.entity_id()
    }

    /// Rebuild the content when the page notifies.
    pub(super) fn observe(&self, cx: &mut Context<Launcher>) -> Subscription {
        self.0.observe(cx)
    }
}

/// One function can build many modules: it tells them apart by the id.
pub type Build = fn(&ModuleMeta, &mut App) -> Page;

pub type Preview = fn(&ModuleMeta, &App) -> Inspector;

/// A built-in module's id, also its `[launcher.modules.<id>]` table.
pub type ModuleId = &'static str;

/// A built-in module: who it is, its default keys and how to build it. The
/// list is [`super::modules::REGISTRY`].
pub struct Descriptor {
    pub id: ModuleId,
    pub name: &'static str,
    pub icon: IconName,
    pub description: &'static str,
    pub prefix: &'static str,
    /// Other default prefixes; `[]` in config turns them off.
    pub aliases: &'static [&'static str],
    /// Its universal search rows go under "Fallbacks", not in a group.
    pub fallback: bool,
    pub search: Option<Search>,
    pub build: Build,
    /// Built from service state, so the module itself is not built.
    pub preview: Option<Preview>,
    /// Its prefix and aliases as configured.
    pub keys: fn(&ModulesConfig) -> (&str, &[String]),
    /// Its `;cfg` page under `[launcher.modules]`.
    pub settings: fn(&Descriptor) -> Field<ModulesConfig>,
}

/// A module's group in the universal search.
#[derive(Clone, Copy)]
pub struct Search {
    pub position: u8,
    pub rows: usize,
}

impl Descriptor {
    pub fn default_aliases(&self) -> Vec<String> {
        self.aliases.iter().map(|a| a.to_string()).collect()
    }

    pub fn meta(&self, config: &ModulesConfig) -> ModuleMeta {
        let (prefix, aliases) = (self.keys)(config);
        ModuleMeta {
            id: self.id.into(),
            prefix: prefix.to_string().into(),
            aliases: aliases.to_vec(),
            name: self.name.into(),
            icon: self.icon,
            description: self.description.into(),
            build: self.build,
            preview: self.preview,
        }
    }
}

/// The page type a [`Descriptor`] builds.
pub trait Module: 'static {
    const DESCRIPTOR: Descriptor;
}
