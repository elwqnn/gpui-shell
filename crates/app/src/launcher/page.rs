//! The launcher module API.
//!
//! A module is a root [`LauncherPage`], picked by its prefix. A page is a
//! GPUI entity that describes its [`Content`]; actions can push more pages on
//! top, and Esc pops them.

use std::rc::Rc;

use gpui::{App, AppContext, Context, Entity, EntityId, SharedString, Subscription};
use ui::IconName;

use super::Launcher;
use super::content::{Content, Inspector, Section};

/// How the launcher knows a module before the module is ever built.
#[derive(Clone)]
pub struct ModuleMeta {
    pub id: &'static str,
    pub prefix: SharedString,
    pub aliases: Vec<String>,
    pub name: &'static str,
    pub icon: IconName,
    pub description: &'static str,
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
        let inspector = Inspector::new(self.name)
            .subtitle(self.description)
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

type BuildModule = dyn Fn(&mut App) -> Page;
pub type Preview = fn(&ModuleMeta, &App) -> Inspector;

/// A module the launcher builds on first use.
pub struct ModuleDescriptor {
    pub meta: ModuleMeta,
    build: Box<BuildModule>,
    pub(super) preview: Option<Preview>,
}

impl ModuleDescriptor {
    pub fn new<P: LauncherPage>(
        meta: ModuleMeta,
        build: impl Fn(&mut Context<P>) -> P + 'static,
    ) -> Self {
        Self {
            meta,
            build: Box::new(move |cx| Page::new(cx.new(&build))),
            preview: None,
        }
    }

    /// Built from service state, so the module itself is not built.
    pub fn preview(mut self, preview: Preview) -> Self {
        self.preview = Some(preview);
        self
    }

    pub(super) fn build(&self, cx: &mut App) -> Page {
        (self.build)(cx)
    }
}
