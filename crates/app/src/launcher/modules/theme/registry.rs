//! The registries page: every scheme provider, what is cached, how fresh it
//! is and the action that clones or pulls it. The state lives on the theme
//! module; this page observes it.

use gpui::{Context, Entity, SharedString};
use ui::{Color, IconName, Level, format};

use super::{Registry, Source, ThemeModule};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{Content, EmptyView, Inspector, Item, List, Meta, Section};
use crate::launcher::page::LauncherPage;

pub struct RegistryPage {
    module: Entity<ThemeModule>,
}

/// A provider's state, worded for the row, the tag and the detail.
struct Status {
    label: &'static str,
    level: Level,
    detail: SharedString,
}

impl RegistryPage {
    pub fn new(module: Entity<ThemeModule>, cx: &mut Context<Self>) -> Self {
        cx.observe(&module, |_, _, cx| cx.notify()).detach();
        Self { module }
    }

    fn item(
        &self,
        registry: &Registry,
        fetching: bool,
        error: Option<SharedString>,
        cx: &Context<Self>,
    ) -> Item {
        let provider = registry.provider;
        let status = status(registry, fetching, error.as_ref());
        let (verb, icon) = if registry.cached {
            ("Update", IconName::Refresh)
        } else {
            ("Download", IconName::Download)
        };

        let mut actions = ActionPanel::new()
            .action(
                Action::listener(verb, cx, move |this, _, cx| {
                    this.module
                        .update(cx, |module, cx| module.fetch(provider, cx));
                    Outcome::Stay
                })
                .icon(icon),
            )
            .action(Action::open(github_url(provider.repo)).title("Open on GitHub"));
        if let Some(error) = &error {
            actions = actions.action(Action::copy(error.clone()).title("Copy Error"));
        }

        Item::new(provider.id, provider.name)
            .icon(Source::Registry.icon())
            .keywords(provider.repo)
            .meta(Meta::text(status.label).dot(Color::Level(status.level)))
            .inspector(inspector(registry, &status))
            .actions(actions)
    }
}

impl LauncherPage for RegistryPage {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let module = self.module.read(cx);
        let items: Vec<Item> = module
            .registries
            .iter()
            .map(|registry| {
                let id = registry.provider.id;
                let fetching = module.fetching.contains(id);
                let error = module.fetch_errors.get(id).cloned();
                self.item(registry, fetching, error, cx)
            })
            .collect();
        let schemes: usize = module.registries.iter().map(|r| r.schemes).sum();

        List::new()
            .title("Registries")
            .placeholder("Search registries…")
            .unit("registry")
            .loading(!module.fetching.is_empty())
            .empty(EmptyView::new("No registries"))
            .section(
                Section::new("Scheme registries")
                    .count(format!("{schemes} schemes"))
                    .items(items),
            )
    }
}

fn status(registry: &Registry, fetching: bool, error: Option<&SharedString>) -> Status {
    let repo = registry.provider.repo;
    match (fetching, error, registry.cached) {
        (true, _, true) => Status {
            label: "Updating…",
            level: Level::Muted,
            detail: "Pulling the latest schemes".into(),
        },
        (true, _, false) => Status {
            label: "Cloning…",
            level: Level::Muted,
            detail: format!("Cloning {repo}").into(),
        },
        (false, Some(error), _) => Status {
            label: "Failed",
            level: Level::Error,
            detail: error.clone(),
        },
        (false, None, true) => {
            let mut detail = format!("{} schemes", registry.schemes);
            if let Some(updated) = registry.updated {
                detail.push_str(&format!(" · updated {}", format::relative_ago(updated)));
            }
            Status {
                label: "Downloaded",
                level: Level::Success,
                detail: detail.into(),
            }
        }
        (false, None, false) => Status {
            label: "Not downloaded",
            level: Level::Muted,
            detail: format!("Not downloaded · {repo}").into(),
        },
    }
}

fn inspector(registry: &Registry, status: &Status) -> Inspector {
    let provider = registry.provider;
    Inspector::new(provider.name)
        .tag(status.label, status.level)
        .subtitle(status.detail.clone())
        .fact("Schemes", registry.schemes.to_string())
        .fact(
            "Updated",
            registry
                .updated
                .map_or("never".to_string(), format::relative_ago),
        )
        .fact("Repository", provider.repo)
        .fact("Branch", provider.branch)
}

fn github_url(repo: &str) -> String {
    format!("https://github.com/{repo}")
}
