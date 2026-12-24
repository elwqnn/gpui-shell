use std::rc::Rc;
use std::time::SystemTime;

use gpui::{App, AppContext, Context, SharedString, Window};
pub use ui::patterns::{Fact, Hero, Lead, Meta};
use ui::patterns::{GRID_COLUMNS, wide_columns};
use ui::{Color, IconName, step_selection};

use super::action::{Action, ActionPanel};
use crate::config::ActiveConfig;

pub type Inspector = ui::patterns::Inspector<Action>;
type Inspect = Rc<dyn Fn(&App) -> Inspector>;
pub type Related = ui::patterns::Related<Action>;
pub type RelatedRow = ui::patterns::RelatedRow<Action>;

/// The radio mark of an option: filled and "current" while chosen, a ring
/// otherwise. [`Item::option`] and [`option_row`] draw every option list with it.
fn option_mark(current: bool) -> (Lead, Meta) {
    let lead = if current {
        Lead::Glyph(IconName::GlyphCircle, Some(Color::Accent))
    } else {
        Lead::glyph(IconName::GlyphRing)
    };
    (lead, Meta::chosen(current, "current"))
}

/// An option as an inspector row: "Use" picks it while not chosen.
pub fn option_row(label: &str, current: bool, action: Action) -> RelatedRow {
    let (lead, meta) = option_mark(current);
    RelatedRow::new(label.to_string())
        .lead(lead)
        .meta(if current { meta } else { Meta::text("Use") })
        .action(action)
}

#[derive(Clone, Default)]
pub(super) struct Chrome {
    pub title: Option<SharedString>,
    pub placeholder: Option<SharedString>,
    pub loading: bool,
    pub count: Option<SharedString>,
    pub unit: Option<&'static str>,
    /// Run when no item is selected, or the view has none.
    pub actions: ActionPanel,
    pub inspector: Option<Inspector>,
}

pub struct List {
    pub(super) chrome: Chrome,
    pub(super) sections: Vec<Section>,
    /// The launcher fuzzy-ranks items against the search; off, the page
    /// filters in `content` and its order is kept.
    pub(super) filtering: bool,
    pub(super) by_name: bool,
    pub(super) empty: Option<EmptyView>,
    /// Boxed: it is rare and would otherwise dominate the body's size.
    pub(super) facets: Option<Box<Facets>>,
    /// The cells in a row of the grid, 1 in a list.
    pub(super) columns: usize,
    /// Selected once, when the launcher takes this content.
    pub(super) select: Option<SharedString>,
}

pub type Content = List;

impl Default for List {
    fn default() -> Self {
        Self::new()
    }
}

impl List {
    /// Run `work` on the background executor and hand its output to the page,
    /// unless a newer load on `key` started meanwhile or the page is gone.
    pub fn load<V: 'static, T: Send + 'static>(
        cx: &mut Context<V>,
        key: &services::Latest,
        work: impl Future<Output = T> + Send + 'static,
        then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
    ) {
        let page = cx.weak_entity();
        let work = cx.background_spawn(work);
        crate::task::spawn_latest(cx, key, work, move |output, cx| {
            page.update(cx, |page, cx| then(page, output, cx)).ok();
        });
    }

    /// [`Self::load`] for work that nothing supersedes.
    pub fn load_once<V: 'static, T: Send + 'static>(
        cx: &mut Context<V>,
        work: impl Future<Output = T> + Send + 'static,
        then: impl FnOnce(&mut V, T, &mut Context<V>) + 'static,
    ) {
        Self::load(cx, &services::Latest::new(), work, then);
    }

    pub fn new() -> Self {
        Self {
            chrome: Chrome::default(),
            sections: Vec::new(),
            filtering: true,
            by_name: false,
            empty: None,
            facets: None,
            columns: 1,
            select: None,
        }
    }

    /// Move the selection to the item with this id, if there is one.
    pub fn select(mut self, id: Option<SharedString>) -> Self {
        self.select = id;
        self
    }

    pub fn grid(mut self, grid: bool) -> Self {
        self.columns = if grid { GRID_COLUMNS } else { 1 };
        self
    }

    /// A grid with as many columns as the window has room for. It replaces [`Self::grid`].
    pub fn wide_grid(mut self, grid: bool, cx: &App) -> Self {
        let width = super::launcher_size(&cx.config().launcher, cx).width;
        self.columns = if grid { wide_columns(width) } else { 1 };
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

    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.chrome.count = Some(count.into());
        self
    }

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

    pub fn item(mut self, item: Item) -> Self {
        match self.sections.last_mut() {
            Some(section) => Rc::make_mut(&mut section.items).push(item),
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

    /// The keywords are other names of the items: one that is the search ranks
    /// right below a title that is. The section with the best row leads.
    pub fn by_name(mut self) -> Self {
        self.by_name = true;
        self
    }

    pub fn empty(mut self, empty: EmptyView) -> Self {
        self.empty = Some(empty);
        self
    }

    pub fn facets(mut self, facets: Facets) -> Self {
        self.facets = Some(Box::new(facets));
        self
    }
}

/// Shared, so the launcher keeps a module's search group without a copy.
#[derive(Clone)]
pub struct Section {
    pub(super) title: Option<SharedString>,
    pub(super) count: Option<SharedString>,
    pub(super) items: Rc<Vec<Item>>,
    pub(super) limit: Option<usize>,
    /// Shown as given, never ranked or filtered.
    pub(super) exact: bool,
    /// Its rows are not results: a search that matches starts below them.
    pub(super) notice: bool,
    /// Its items stay rows in a grid.
    pub(super) full_rows: bool,
    /// Its titles are copied text, where any word can be, so it ranks as low
    /// as a description.
    pub(super) text: bool,
    /// Rows from this index on show only when no section above has a row.
    pub(super) alone_from: Option<usize>,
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
            items: Rc::default(),
            limit: None,
            exact: false,
            notice: false,
            full_rows: false,
            text: false,
            alone_from: None,
        }
    }

    pub fn exact(mut self) -> Self {
        self.exact = true;
        self
    }

    /// An exact section for an error above the results.
    pub fn notice(mut self) -> Self {
        self.notice = true;
        self.exact()
    }

    /// Keep the items as rows in a grid. It changes nothing in a list.
    pub fn full_rows(mut self) -> Self {
        self.full_rows = true;
        self
    }

    pub fn text(mut self) -> Self {
        self.text = true;
        self
    }

    pub(super) fn limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    pub(super) fn alone(mut self, item: Item) -> Self {
        self.alone_from = Some(self.items.len());
        self.item(item)
    }

    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    pub fn item(mut self, item: Item) -> Self {
        Rc::make_mut(&mut self.items).push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = Item>) -> Self {
        Rc::make_mut(&mut self.items).extend(items);
        self
    }
}

#[derive(Clone)]
pub struct Item {
    /// Stable across rebuilds, so the selection survives them.
    pub id: SharedString,
    pub title: SharedString,
    pub subtitle: Option<SharedString>,
    pub icon: Lead,
    /// Searched by the matcher but never shown.
    pub keywords: Option<SharedString>,
    /// Added to the score of a match.
    pub(super) bonus: u32,
    pub meta: Meta,
    pub actions: ActionPanel,
    inspect: Option<Inspect>,
}

impl Item {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            icon: Lead::None,
            keywords: None,
            bonus: 0,
            meta: Meta::default(),
            actions: ActionPanel::default(),
            inspect: None,
        }
    }

    /// Draws the row as an option of a "current option" list.
    pub fn option(self, current: bool) -> Self {
        let (lead, meta) = option_mark(current);
        self.icon(lead).meta(meta)
    }

    /// The one row of every history list: the entry, its lead and when it
    /// was last seen.
    pub fn recent(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        lead: impl Into<Lead>,
        at: Option<SystemTime>,
    ) -> Self {
        Self::new(id, title).icon(lead).meta(Meta::since(at))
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

    pub fn bonus(mut self, bonus: u32) -> Self {
        self.bonus = bonus;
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

    pub fn inspector(self, inspector: Inspector) -> Self {
        self.inspect(move |_| inspector.clone())
    }

    /// Built only for the selected item.
    pub fn inspect(mut self, build: impl Fn(&App) -> Inspector + 'static) -> Self {
        self.inspect = Some(Rc::new(build));
        self
    }

    pub(super) fn inspector_or_default(&self, cx: &App) -> Inspector {
        if let Some(inspect) = &self.inspect {
            return inspect(cx);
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

/// The title of [`action_rows`], which the action menu leaves out: they
/// repeat the item's own actions.
pub const ACTION_ROWS: &str = "Actions";

pub fn action_rows(actions: &ActionPanel) -> Related {
    action_rows_in(actions, 0..actions.iter().count())
}

/// [`action_rows`] in `order`; each row keeps the keys of its place in the panel.
pub fn action_rows_in(actions: &ActionPanel, order: impl IntoIterator<Item = usize>) -> Related {
    Related::new(ACTION_ROWS).rows(order.into_iter().filter_map(|ix| {
        let action = actions.get(ix)?;
        let mut row = RelatedRow::new(action.title.clone()).action(action.clone());
        if let Some(icon) = action.icon {
            row = row.lead(icon);
        }
        if let Some(keys) = action.keys(ix) {
            row = row.meta(Meta::text(keys));
        }
        Some(row)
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

    /// The inspector beside an empty list: the same title and description.
    pub fn inspector(self) -> Inspector {
        let inspector = Inspector::new(self.title);
        match self.description {
            Some(description) => inspector.subtitle(description),
            None => inspector,
        }
    }
}

type OnChange = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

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

    pub(super) fn step(&self, forward: bool) -> Option<SharedString> {
        let next = step_selection(Some(self.selected()), self.items.len(), forward, |_| true)?;
        Some(self.items[next].value.clone())
    }
}

/// A facet chip set over `T`: everything, or one `T`.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter<T> {
    #[default]
    All,
    Only(T),
}

impl<T: Copy + PartialEq + Into<&'static str> + 'static> Filter<T> {
    pub fn keeps(self, value: T) -> bool {
        match self {
            Filter::All => true,
            Filter::Only(wanted) => wanted == value,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Only(value) => value.into(),
        }
    }

    /// "All" then a chip per option, counted by `count`; a pick goes to `set`.
    pub fn facets<V: 'static>(
        self,
        options: impl IntoIterator<Item = T>,
        count: impl Fn(Self) -> usize,
        cx: &Context<V>,
        set: impl Fn(&mut V, Self, &mut Context<V>) + 'static,
    ) -> Facets {
        // Each chip's value is its index, so a pick needs no label lookup.
        let mut selected = 0;
        let (filters, items): (Vec<Self>, Vec<Facet>) = std::iter::once(Filter::All)
            .chain(options.into_iter().map(Filter::Only))
            .enumerate()
            .map(|(i, f)| {
                if f == self {
                    selected = i;
                }
                (f, Facet::new(i.to_string(), f.label(), count(f)))
            })
            .unzip();
        Facets::new(selected.to_string(), cx, move |page, value, _, cx| {
            if let Some(&filter) = value.parse().ok().and_then(|i: usize| filters.get(i)) {
                set(page, filter, cx);
            }
        })
        .items(items)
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
