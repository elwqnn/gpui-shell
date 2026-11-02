//! What a page shows: items in sections, as rows or as a two-column grid,
//! each with the [`Inspector`] of the selected item. Plain data, rebuilt
//! whenever the page notifies; the launcher owns ranking, drawing,
//! selection and keys.

use std::rc::Rc;

use gpui::{App, Context, SharedString, Window};
pub use ui::patterns::{Fact, Hero, Lead, Meta};

use super::action::{Action, ActionPanel};

pub type Inspector = ui::patterns::Inspector<Action>;
pub type Related = ui::patterns::Related<Action>;
pub type RelatedRow = ui::patterns::RelatedRow<Action>;

/// What every page carries besides its items.
#[derive(Clone, Default)]
pub(super) struct Chrome {
    /// The page's name in the breadcrumb, in place of the row it was opened from.
    pub title: Option<SharedString>,
    pub placeholder: Option<SharedString>,
    pub loading: bool,
    /// Right of the query, in place of "n results".
    pub count: Option<SharedString>,
    pub unit: Option<&'static str>,
    /// Run when no item is selected, or the view has none.
    pub actions: ActionPanel,
    /// Shown when no item is selected.
    pub inspector: Option<Inspector>,
}

pub struct List {
    pub(super) chrome: Chrome,
    pub(super) sections: Vec<Section>,
    /// The launcher fuzzy-ranks items against the search; off, the page
    /// filters in `content` and its order is kept.
    pub(super) filtering: bool,
    pub(super) empty: Option<EmptyView>,
    /// Boxed: it is rare and would otherwise dominate the body's size.
    pub(super) facets: Option<Box<Facets>>,
    /// Two thumbnail cells per row instead of one line.
    pub(super) grid: bool,
}

pub type Content = List;

impl Default for List {
    fn default() -> Self {
        Self::new()
    }
}

impl List {
    pub fn new() -> Self {
        Self {
            chrome: Chrome::default(),
            sections: Vec::new(),
            filtering: true,
            empty: None,
            facets: None,
            grid: false,
        }
    }

    pub fn grid(mut self, grid: bool) -> Self {
        self.grid = grid;
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.chrome.title = Some(title.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.chrome.placeholder = Some(placeholder.into());
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.chrome.loading = loading;
        self
    }

    /// The whole count text, such as "5 in history".
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.chrome.count = Some(count.into());
        self
    }

    /// What the count counts, singular: "5 providers" for "provider".
    pub fn unit(mut self, unit: &'static str) -> Self {
        self.chrome.unit = Some(unit);
        self
    }

    pub fn actions(mut self, actions: ActionPanel) -> Self {
        self.chrome.actions = actions;
        self
    }

    pub fn inspector(mut self, inspector: Inspector) -> Self {
        self.chrome.inspector = Some(inspector);
        self
    }

    /// Add to the last section.
    pub fn item(mut self, item: Item) -> Self {
        match self.sections.last_mut() {
            Some(section) => section.items.push(item),
            None => self.sections.push(Section::untitled().item(item)),
        }
        self
    }

    pub fn items(self, items: impl IntoIterator<Item = Item>) -> Self {
        items.into_iter().fold(self, Self::item)
    }

    pub fn section(mut self, section: Section) -> Self {
        self.sections.push(section);
        self
    }

    pub fn filtering(mut self, filtering: bool) -> Self {
        self.filtering = filtering;
        self
    }

    /// Shown in the inspector when nothing matches.
    pub fn empty(mut self, empty: EmptyView) -> Self {
        self.empty = Some(empty);
        self
    }

    /// Facets in the scope row; ← → cycle them while the search is empty.
    pub fn facets(mut self, facets: Facets) -> Self {
        self.facets = Some(Box::new(facets));
        self
    }
}

pub struct Section {
    pub(super) title: Option<SharedString>,
    /// In place of the item count, such as "11/13 running".
    pub(super) count: Option<SharedString>,
    pub(super) items: Vec<Item>,
}

impl Section {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: Some(title.into()),
            ..Self::untitled()
        }
    }

    pub fn untitled() -> Self {
        Self {
            title: None,
            count: None,
            items: Vec::new(),
        }
    }

    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    pub fn item(mut self, item: Item) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = Item>) -> Self {
        self.items.extend(items);
        self
    }
}

/// A row, or a grid cell whose picture is the lead.
#[derive(Clone)]
pub struct Item {
    /// Stable across rebuilds, so the selection survives them.
    pub id: SharedString,
    pub title: SharedString,
    /// Muted text after the title on the same line.
    pub subtitle: Option<SharedString>,
    pub icon: Lead,
    /// Searched by the matcher but never shown.
    pub keywords: Option<SharedString>,
    pub meta: Meta,
    pub actions: ActionPanel,
    pub inspector: Option<Inspector>,
}

impl Item {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            icon: Lead::None,
            keywords: None,
            meta: Meta::default(),
            actions: ActionPanel::default(),
            inspector: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<Lead>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn keywords(mut self, keywords: impl Into<SharedString>) -> Self {
        self.keywords = Some(keywords.into());
        self
    }

    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta = meta;
        self
    }

    pub fn action(mut self, action: Action) -> Self {
        self.actions = self.actions.action(action);
        self
    }

    pub fn actions(mut self, actions: ActionPanel) -> Self {
        self.actions = actions;
        self
    }

    pub fn inspector(mut self, inspector: Inspector) -> Self {
        self.inspector = Some(inspector);
        self
    }

    /// The inspector, or one made of the title and the actions.
    pub(super) fn inspector_or_default(&self) -> Inspector {
        if let Some(inspector) = &self.inspector {
            return inspector.clone();
        }
        let mut inspector = Inspector::new(self.title.clone());
        if let Some(subtitle) = &self.subtitle {
            inspector = inspector.subtitle(subtitle.clone());
        }
        if matches!(self.icon, Lead::Image(_)) {
            inspector = inspector.hero(Hero::App(self.icon.clone()));
        }
        if !self.actions.is_empty() {
            inspector = inspector.related(action_rows(&self.actions));
        }
        inspector
    }
}

/// The actions as inspector rows, each with its keys.
pub fn action_rows(actions: &ActionPanel) -> Related {
    Related::new("Actions").rows(actions.iter().enumerate().map(|(ix, action)| {
        let mut row = RelatedRow::new(action.title.clone()).action(action.clone());
        if let Some(icon) = action.icon {
            row = row.lead(icon);
        }
        if let Some(keys) = action.keys(ix) {
            row = row.meta(Meta::text(keys));
        }
        row
    }))
}

#[derive(Clone)]
pub struct EmptyView {
    pub(super) title: SharedString,
    pub(super) description: Option<SharedString>,
}

impl EmptyView {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }
}

type OnChange = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

/// One filter out of several, in the scope row.
#[derive(Clone)]
pub struct Facets {
    pub(super) value: SharedString,
    pub(super) items: Vec<Facet>,
    pub(super) on_change: OnChange,
}

impl Facets {
    pub fn new<V: 'static>(
        value: impl Into<SharedString>,
        cx: &Context<V>,
        on_change: impl Fn(&mut V, SharedString, &mut Window, &mut Context<V>) + 'static,
    ) -> Self {
        let page = cx.weak_entity();
        Self {
            value: value.into(),
            items: Vec::new(),
            on_change: Rc::new(move |value, window, cx| {
                page.update(cx, |page, cx| on_change(page, value, window, cx))
                    .ok();
            }),
        }
    }

    pub fn item(mut self, item: Facet) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = Facet>) -> Self {
        self.items.extend(items);
        self
    }

    pub(super) fn selected(&self) -> usize {
        self.items
            .iter()
            .position(|item| item.value == self.value)
            .unwrap_or(0)
    }

    /// The value `step` facets away, wrapping.
    pub(super) fn step(&self, step: isize) -> Option<SharedString> {
        let len = self.items.len() as isize;
        if len == 0 {
            return None;
        }
        let next = (self.selected() as isize + step).rem_euclid(len) as usize;
        Some(self.items[next].value.clone())
    }
}

#[derive(Clone)]
pub struct Facet {
    pub(super) value: SharedString,
    pub(super) title: SharedString,
    pub(super) count: SharedString,
}

impl Facet {
    pub fn new(
        value: impl Into<SharedString>,
        title: impl Into<SharedString>,
        count: usize,
    ) -> Self {
        Self {
            value: value.into(),
            title: title.into(),
            count: count.to_string().into(),
        }
    }
}

/// Time since `time` in the meta's short form: `now`, `4 m`, `2 h`, `1 d`.
pub fn age(time: std::time::SystemTime) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(time)
        .unwrap_or_default()
        .as_secs();
    match secs {
        0..60 => "now".to_string(),
        60..3600 => format!("{} m", secs / 60),
        3600..86400 => format!("{} h", secs / 3600),
        _ => format!("{} d", secs / 86400),
    }
}

/// [`age`] as a fact: `just now`, `4 m ago`.
pub fn age_ago(time: std::time::SystemTime) -> String {
    match age(time).as_str() {
        "now" => "just now".to_string(),
        short => format!("{short} ago"),
    }
}
