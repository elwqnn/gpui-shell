//! The launcher module API.
//!
//! A module is a root [`LauncherPage`], picked by its prefix. A page is a
//! GPUI entity that describes its [`Content`]; actions can push more pages on
//! top, and Esc pops them.

use std::rc::Rc;

use gpui::{App, AppContext, Context, Entity, EntityId, SharedString, Subscription};
use ui::IconName;

use super::Launcher;
use super::content::Content;

/// How the launcher knows a module: everything help, routing and the footer
/// need before the module is ever built.
#[derive(Clone)]
pub struct ModuleMeta {
    pub id: &'static str,
    pub prefix: SharedString,
    pub name: &'static str,
    /// The module's curved glyph, for the scope chip.
    pub icon: IconName,
    pub description: &'static str,
    /// Owns queries without a prefix.
    pub default: bool,
    pub in_help: bool,
}

pub trait LauncherPage: Sized + 'static {
    /// What the page shows for `query`. Called again whenever the page
    /// notifies, and on every search edit unless the content is a list or
    /// grid the launcher filters. Never per frame; must not notify.
    fn content(&mut self, query: &str, cx: &mut Context<Self>) -> Content;
}

/// A built page behind a trait object, so the launcher can stack pages of
/// different types.
trait PageHandle {
    fn content(&self, query: &str, cx: &mut App) -> Content;
    fn entity_id(&self) -> EntityId;
    fn observe(&self, cx: &mut Context<Launcher>) -> Subscription;
}

impl<P: LauncherPage> PageHandle for Entity<P> {
    fn content(&self, query: &str, cx: &mut App) -> Content {
        self.update(cx, |page, cx| page.content(query, cx))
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

    pub(super) fn entity_id(&self) -> EntityId {
        self.0.entity_id()
    }

    /// Rebuild the content when the page notifies.
    pub(super) fn observe(&self, cx: &mut Context<Launcher>) -> Subscription {
        self.0.observe(cx)
    }
}

type BuildModule = dyn Fn(&mut App) -> Page;

/// A module the launcher builds on first use.
pub struct ModuleDescriptor {
    pub meta: ModuleMeta,
    build: Box<BuildModule>,
}

impl ModuleDescriptor {
    pub fn new<P: LauncherPage>(
        meta: ModuleMeta,
        build: impl Fn(&mut Context<P>) -> P + 'static,
    ) -> Self {
        Self {
            meta,
            build: Box::new(move |cx| Page::new(cx.new(&build))),
        }
    }

    pub(super) fn build(&self, cx: &mut App) -> Page {
        (self.build)(cx)
    }
}
