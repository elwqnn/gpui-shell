mod config;
pub use config::WebConfig;

use gpui::{AppContext, Context};
use ui::{IconName, Level, format};

use self::config::WebProviderConfig;
use crate::config::ActiveConfig;
use crate::launcher::action::{Action, ActionPanel};
use crate::launcher::content::{
    Content, Fact, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page, Search};

const TRY_WITH: usize = 3;

impl Module for WebSearchModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "web",
        name: "Web Search",
        icon: IconName::GlyphEye,
        description: "Search the web (!g, !yt, !gh, !nix, !ddg)",
        prefix: "!",
        aliases: &[],
        fallback: true,
        search: Some(Search {
            position: 5,
            rows: 1,
        }),
        build: |meta, cx| {
            let config = &cx.config().launcher.modules.web;
            let module = WebSearchModule {
                providers: config.providers.clone(),
                prefix: meta.prefix.to_string(),
            };
            Page::new(cx.new(|_| module))
        },
        preview: None,
        keys: |c| (&c.web.prefix, &c.web.aliases),
        settings: |d| Field::nested(d.id, d.name, |c| &c.web, |c| &mut c.web),
    };
}

pub struct WebSearchModule {
    providers: Vec<WebProviderConfig>,
    prefix: String,
}

impl WebSearchModule {
    /// The provider a leading shebang picks, else the default one. Unlike a
    /// module prefix, a shebang is a word: it needs a space or the end after it.
    fn split<'a>(&self, query: &'a str) -> (Option<usize>, &'a str) {
        let query = query.trim();
        for (ix, provider) in self.providers.iter().enumerate() {
            if let Some(rest) = query.strip_prefix(provider.shebang.as_str())
                && (rest.is_empty() || rest.starts_with(' '))
            {
                return (Some(ix), rest.trim());
            }
        }
        (self.default_provider(), query)
    }

    fn default_provider(&self) -> Option<usize> {
        let default = self.providers.iter().position(|p| p.default);
        default.or((!self.providers.is_empty()).then_some(0))
    }

    fn actions(provider: &WebProviderConfig, search: &str) -> ActionPanel {
        if search.is_empty() {
            return ActionPanel::new();
        }
        let url = url(provider, search);
        ActionPanel::new()
            .action(Action::open(url.clone()).title(format!("Search {}", provider.name)))
            .action(Action::copy(url).title("Copy URL").icon(IconName::Copy))
    }

    fn inspector(&self, ix: usize, search: &str) -> Inspector {
        let provider = &self.providers[ix];
        let (before, _) = provider
            .url
            .split_once("{query}")
            .unwrap_or((&provider.url, ""));
        let shown = before
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("www.");
        let full = url(provider, search);
        let mut inspector = Inspector::new(provider.name.clone())
            .hero(Hero::Provider {
                icon: provider.icon(),
                query: if search.is_empty() {
                    "Type a query".into()
                } else {
                    search.to_string().into()
                },
                url: shown.to_string().into(),
                url_query: url_encode(search).into(),
                note: "Opens in your browser".into(),
            })
            .subtitle(if search.is_empty() {
                format!("Searches {}", provider.name)
            } else {
                format!("Searches “{search}” in your browser")
            })
            .fact("Shebang", format!("{}{}", self.prefix, provider.shebang))
            .fact("Opens with", "xdg-open")
            .fact("URL", full.trim_start_matches("https://").to_string())
            .fact("Default", format::yes_no(provider.default));
        if provider.default {
            inspector = inspector.tag("default", Level::Muted);
        }
        if !search.is_empty() {
            let others = self
                .providers
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != ix)
                .take(TRY_WITH)
                .map(|(_, other)| {
                    RelatedRow::new(format!("{}{} {search}", self.prefix, other.shebang))
                        .lead(Lead::Icon(other.icon()))
                        .meta(Meta::text(other.name.clone()))
                        .action(
                            Action::open(url(other, search))
                                .title(format!("Search {}", other.name)),
                        )
                });
            inspector = inspector.related(Related::new("Try with").rows(others));
        }
        inspector
    }
}

impl WebSearchModule {
    fn fallback(&self, ix: usize, search: &str) -> Item {
        let provider = &self.providers[ix];
        let title = format!("Search the web for “{search}”");
        let shebang = format!("{}{}", self.prefix, provider.shebang);
        let mut inspector = self.inspector(ix, search);
        inspector.title = title.clone().into();
        inspector.subtitle = Some(format!("{} opens in your browser.", provider.name).into());
        inspector.tag = None;
        inspector.facts = vec![
            Fact::new("Provider", provider.name.clone()),
            Fact::new("Shebang", shebang.clone()),
            Fact::new("Opens with", "xdg-open"),
            Fact::new(
                "URL",
                url(provider, search)
                    .trim_start_matches("https://")
                    .to_string(),
            ),
        ];
        if let Some(others) = inspector.related.first_mut() {
            others.title = "Other providers".into();
        }
        let actions = ActionPanel::new()
            .action(Action::open(url(provider, search)).title("Search the Web"))
            .action(
                Action::copy(url(provider, search))
                    .title("Copy URL")
                    .icon(IconName::Copy),
            );
        Item::new("fallback:web", title)
            .icon(Lead::glyph(IconName::GlyphEye))
            .meta(Meta::text(shebang))
            .actions(actions)
            .inspector(inspector)
    }
}

fn url(provider: &WebProviderConfig, search: &str) -> String {
    provider.url.replace("{query}", &url_encode(search))
}

impl LauncherPage for WebSearchModule {
    fn search(&mut self, query: &str, _cx: &mut Context<Self>) -> Option<Section> {
        let ix = self.default_provider()?;
        Some(
            Section::new("Fallbacks")
                .exact()
                .item(self.fallback(ix, query.trim())),
        )
    }

    fn content(&mut self, query: &str, _cx: &mut Context<Self>) -> Content {
        let (picked, search) = self.split(query);
        let mut order: Vec<usize> = (0..self.providers.len()).collect();
        if let Some(picked) = picked {
            order.retain(|ix| *ix != picked);
            order.insert(0, picked);
        }
        List::new()
            .filtering(false)
            .placeholder("Search the web…")
            .unit("provider")
            .section(Section::new("Providers").items(order.into_iter().map(|ix| {
                let provider = &self.providers[ix];
                Item::new(provider.shebang.clone(), provider.name.clone())
                    .icon(Lead::Icon(provider.icon()))
                    .meta(Meta::text(format!("{}{}", self.prefix, provider.shebang)))
                    .actions(Self::actions(provider, search))
                    .inspector(self.inspector(ix, search))
            })))
    }
}

pub(crate) fn url_encode(s: &str) -> String {
    let mut encoded = String::new();
    for c in s.chars() {
        match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => encoded.push(c),
            ' ' => encoded.push_str("%20"),
            _ => {
                let mut buf = [0; 4];
                for byte in c.encode_utf8(&mut buf).bytes() {
                    encoded.push_str(&format!("%{byte:02X}"));
                }
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_escapes_spaces_and_unicode() {
        assert_eq!(url_encode("rust gpui"), "rust%20gpui");
        assert_eq!(url_encode("é&"), "%C3%A9%26");
    }
}
