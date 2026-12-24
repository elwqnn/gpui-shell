pub mod action;
pub mod cards;
pub mod config;
pub mod content;
mod matcher;
pub mod modules;
pub mod page;
mod route;
mod widgets;

use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EntityId, FocusHandle, Focusable, Global,
    KeyUpEvent, MouseButton, MouseMoveEvent, Pixels, Point, SharedString, Size, Subscription, Task,
    Window, div, layer_shell::Anchor, point, prelude::*, px,
};
use services::Latest;
use ui::patterns::{
    ActionBar, ActionHint, Facets as FacetsView, IndexRow, LauncherFrame, MenuEntry, MenuView,
    ScopeChip, ThumbCell, cell_gap, cell_height, render_inspector, scope_count,
};
use ui::{
    ActiveTheme, IconName, SectionLabel, TextField, ThumbnailCache, VariableList,
    VariableListScrollHandle, motion, step_selection, text_field,
};

use self::action::{Action, ActionPanel, CONFIRM_FOR, Outcome, Press, Presses};
use self::content::{Content, EmptyView, Inspector, Item, Lead, List, Meta, Section};
use self::matcher::Ranker;
use self::modules::{REGISTRY, apps, extension};
use self::page::{Module, ModuleId, ModuleMeta, Page};
use self::widgets::Widgets;
use crate::config::{Config, ConfigSignals};
use crate::keybinds::{
    Cancel, Confirm, CursorDown, CursorUp, PageDown, PageUp, SecondaryConfirm, ToggleActions,
};
use crate::state::{AppState, watch_task};
use crate::windows::{Placement, ShellWindows, SurfaceKind};

/// Rows to jump on Page Up/Down.
const ROWS_PER_PAGE: usize = 7;
const PLACEHOLDER: &str = "Search apps, modules and settings…";

/// `module` is `None` on the home.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Route {
    module: Option<usize>,
    query: String,
}

/// A matched item, in display order.
struct Entry {
    section: usize,
    index: usize,
    highlights: Vec<usize>,
    detail_highlights: Vec<usize>,
}

enum Row {
    Header(usize, SharedString),
    /// Entries drawn side by side; one in a list.
    Items(Range<usize>),
}

/// A page pushed over the module, with what to restore when it pops.
struct Pushed {
    page: Page,
    _observe: Subscription,
    input: String,
    selected: Option<SharedString>,
    crumb: SharedString,
}

struct ActionMenu {
    field: Entity<TextField>,
    /// The filter `selected` was reset for.
    seen: String,
    selected: usize,
    _observe: Subscription,
}

pub struct Launcher {
    fit: crate::windows::WindowFit,
    input: Entity<TextField>,
    focus_handle: FocusHandle,
    list: VariableListScrollHandle,
    metas: Vec<ModuleMeta>,
    /// Built on first route, so modules nobody opens never start their services.
    modules: Vec<Option<Page>>,
    subscriptions: Vec<Subscription>,
    stack: Vec<Pushed>,
    scope: Option<usize>,
    /// Committed input the query was taken from, so it is parsed once per
    /// edit and an IME preedit never reaches the search.
    routed_input: String,
    route: Route,
    body: Option<Content>,
    entries: Vec<Entry>,
    rows: Vec<Row>,
    /// The row each entry is drawn in.
    entry_rows: Vec<usize>,
    selected: usize,
    /// The page notified, or a search it filters itself changed.
    dirty: bool,
    /// The next rebuild starts at the top instead of keeping the selection.
    reset_selection: bool,
    /// Selected on the next rebuild, after a pop.
    restore: Option<SharedString>,
    menu: Option<ActionMenu>,
    ranker: Ranker,
    /// `?`: the home lists only the modules.
    modules_first: bool,
    /// Each module's ranked search group, kept until the module notifies or a
    /// setting changes.
    searched: Vec<Option<Section>>,
    /// Modules with a group in the home body; only their notifies rebuild it.
    home_groups: Vec<usize>,
    /// Only the rows of an `alone` section show: nothing matched.
    unmatched: bool,
    /// Bumped with each new body, so its rows cascade in once.
    cascade: usize,
    /// When the current body's rows first drew.
    cascade_since: Option<Instant>,
    presses: Presses,
    /// Drops the timer of an earlier first press.
    confirm_timer: Latest,
    /// The last place the pointer was seen.
    pointer: Option<Point<Pixels>>,
    /// `None` with no card to show.
    widgets: Option<Widgets>,
    _settings: Task<()>,
}

impl Launcher {
    fn new(start: Option<Start>, window: &Window, cx: &mut Context<Self>) -> Self {
        // Only the selected row looks selected until the pointer moves.
        motion::hold_hover(window, cx);
        let config = &Config::global(cx).launcher.modules;
        let built_in = REGISTRY.iter().map(|d| d.meta(config));
        let metas: Vec<ModuleMeta> = built_in.chain(extension::metas(cx)).collect();
        let route = Route {
            module: None,
            query: String::new(),
        };

        let input = cx.new(|cx| TextField::new(cx).query());
        let observe = cx.observe(&input, |this, _, cx| this.sync(cx));
        let this = cx.weak_entity();
        // Ahead of the text keys, so an item's alt-left or ctrl-x still runs.
        let shortcuts = cx.intercept_keystrokes(move |event, window, cx| {
            this.update(cx, |this, _| this.presses.key_down(&event.keystroke.key))
                .ok();
            let m = event.keystroke.modifiers;
            if !(m.control || m.alt || m.platform || is_function_key(&event.keystroke.key))
                || crate::keybinds::shell_binds(
                    &cx.key_bindings().borrow(),
                    &event.keystroke,
                    &window.context_stack(),
                )
            {
                return;
            }
            let ran = this
                .update(cx, |this, cx| {
                    this.focus_handle.contains_focused(window, cx)
                        && this.run_shortcut(&event.keystroke, window, cx)
                })
                .unwrap_or(false);
            if ran {
                cx.stop_propagation();
            }
        });

        // Any page can show a setting or hide what a service mode turns off.
        let revision = ConfigSignals::global(cx).revision.clone();
        let opened = revision.get();
        let settings = watch_task(cx, revision.signal(), move |this, now, cx| {
            if now != opened {
                this.searched.fill(None);
                this.invalidate(false, cx);
            }
        });

        let mut launcher = Launcher {
            input,
            focus_handle: cx.focus_handle(),
            list: VariableListScrollHandle::new(0),
            modules: vec![None; metas.len()],
            searched: vec![None; metas.len()],
            home_groups: Vec::new(),
            unmatched: false,
            metas,
            subscriptions: vec![observe, shortcuts],
            stack: Vec::new(),
            scope: None,
            routed_input: String::new(),
            route,
            body: None,
            entries: Vec::new(),
            rows: Vec::new(),
            entry_rows: Vec::new(),
            selected: 0,
            dirty: true,
            reset_selection: true,
            restore: None,
            menu: None,
            ranker: Ranker::default(),
            modules_first: false,
            cascade: 0,
            cascade_since: None,
            fit: Default::default(),
            presses: Presses::default(),
            confirm_timer: Latest::new(),
            pointer: None,
            widgets: Widgets::open(cx),
            _settings: settings,
        };
        if let Some(start) = start {
            launcher.apply(start, cx);
        }
        launcher
    }

    fn apply(&mut self, start: Start, cx: &mut Context<Self>) {
        match start {
            Start::Input(input) => self.set_input(input, cx),
            Start::Module(id) => self.open(id, String::new(), cx),
        }
    }

    pub fn set_input(&mut self, input: String, cx: &mut Context<Self>) {
        match route::scope(&input, &self.metas, true) {
            Some((module, rest)) => self.enter(Some(module), rest, cx),
            None => self.enter(None, input, cx),
        }
    }

    /// Scope to a module by id, so a deep link survives a prefix change.
    pub fn open(&mut self, id: &str, query: String, cx: &mut Context<Self>) {
        let module = self.metas.iter().position(|meta| meta.id == id);
        self.enter(module, query, cx);
    }

    fn enter(&mut self, scope: Option<usize>, text: String, cx: &mut Context<Self>) {
        self.pop_to_root(cx);
        self.scope = scope;
        self.set_text(text, cx);
        self.take_help(cx);
        self.routed_input = String::from("\0");
        self.reroute(cx);
    }

    fn set_text(&mut self, text: String, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_value(text, cx));
    }

    fn take_help(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).committed();
        if self.scope.is_none() && text.trim() == "?" {
            self.set_text(String::new(), cx);
            self.set_modules_first(true);
        } else if !text.is_empty() {
            self.set_modules_first(false);
        }
    }

    fn set_modules_first(&mut self, on: bool) {
        if self.modules_first != on {
            self.modules_first = on;
            // A keystroke toggles this, and typing must not replay the cascade.
            self.reset_body();
        }
    }

    fn ensure_module(&mut self, ix: usize, cx: &mut Context<Self>) -> Option<Page> {
        if self.modules.get(ix).is_some_and(Option::is_none) {
            let page = (self.metas[ix].build)(&self.metas[ix], cx);
            self.subscriptions.push(page.observe(cx));
            self.modules[ix] = Some(page);
        }
        self.modules.get(ix)?.clone()
    }

    fn build_root(&mut self, cx: &mut Context<Self>) {
        if let Some(ix) = self.route.module {
            self.ensure_module(ix, cx);
        }
    }

    fn current_page(&self) -> Option<&Page> {
        match self.stack.last() {
            Some(pushed) => Some(&pushed.page),
            None => self.modules.get(self.route.module?)?.as_ref(),
        }
    }

    fn at_home(&self) -> bool {
        self.stack.is_empty() && self.route.module.is_none()
    }

    /// The home with no query, where the cards are.
    fn at_cards(&self) -> bool {
        self.at_home() && !self.modules_first && self.query().is_empty()
    }

    fn shown_widgets(&self) -> Option<&Widgets> {
        self.widgets.as_ref().filter(|_| self.at_cards())
    }

    /// The search the current page sees: the input without the module
    /// prefix, or all of it on a pushed page.
    fn query(&self) -> &str {
        if self.stack.is_empty() {
            &self.route.query
        } else {
            &self.routed_input
        }
    }

    fn route_for_input(&self) -> Route {
        Route {
            module: self.scope,
            query: self.routed_input.trim().to_string(),
        }
    }

    pub(crate) fn page_notified(&mut self, page: EntityId, cx: &mut Context<Self>) {
        if let Some(ix) = self
            .modules
            .iter()
            .position(|module| module.as_ref().map(Page::entity_id) == Some(page))
        {
            self.searched[ix] = None;
        }
        let rebuilds_home = self.at_home()
            && self
                .home_groups
                .iter()
                .any(|&ix| self.modules[ix].as_ref().map(Page::entity_id) == Some(page));
        if rebuilds_home || self.current_page().map(Page::entity_id) == Some(page) {
            self.dirty = true;
            cx.notify();
        } else if self.at_home() {
            // Module previews in the inspector read live state.
            cx.notify();
        }
    }

    /// Re-route after an edit. Cheap when the text did not change.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).committed();
        if text == self.routed_input {
            return;
        }
        if self.stack.is_empty()
            && self.scope.is_none()
            && let Some((module, rest)) = route::scope(&text, &self.metas, false)
        {
            self.scope = Some(module);
            self.set_text(rest, cx);
        }
        if self.stack.is_empty() {
            self.take_help(cx);
        }
        self.reroute(cx);
    }

    fn reroute(&mut self, cx: &mut Context<Self>) {
        self.routed_input = self.input.read(cx).committed();
        cx.notify();

        if self.stack.is_empty() {
            let route = self.route_for_input();
            if route == self.route && self.body.is_some() {
                return;
            }
            let module_changed = route.module != self.route.module;
            self.route = route;
            if module_changed || self.body.is_none() {
                self.build_root(cx);
                // Whoever else emptied the body already started its cascade.
                if module_changed {
                    self.clear_body();
                } else {
                    self.reset_body();
                }
                self.invalidate(true, cx);
                return;
            }
        }

        if !self.at_home() && self.body.as_ref().is_some_and(|body| body.filtering) {
            self.rank();
            self.select_first();
        } else {
            self.invalidate(true, cx);
        }
    }

    fn clear_scope(&mut self, cx: &mut Context<Self>) {
        self.scope = None;
        self.routed_input = String::from("\0");
        self.clear_body();
        self.reroute(cx);
    }

    fn invalidate(&mut self, reset_selection: bool, cx: &mut Context<Self>) {
        self.dirty = true;
        self.reset_selection |= reset_selection;
        cx.notify();
    }

    /// A new body whose rows cascade in.
    fn clear_body(&mut self) {
        self.cascade += 1;
        self.cascade_since = None;
        self.reset_body();
    }

    fn reset_body(&mut self) {
        self.body = None;
        self.entries.clear();
        self.rows.clear();
        self.entry_rows.clear();
        self.menu = None;
    }

    /// Ask the page for its content again if it changed since the last time.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let reset = std::mem::take(&mut self.reset_selection);
        let keep = match self.restore.take() {
            Some(id) => Some(id),
            None if !reset => self.selected_item().map(|item| item.id.clone()),
            None => None,
        };

        let query = self.query().to_string();
        let mut body = match self.current_page().cloned() {
            Some(page) => page.content(&query, cx),
            None => self.home_content(&query, cx),
        };
        let wanted = body.select.take();
        if let (Some(pushed), Some(title)) = (self.stack.last_mut(), &body.chrome.title) {
            pushed.crumb = title.clone();
        }
        self.body = Some(body);
        let placeholder = self.placeholder();
        self.input
            .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
        self.rank();

        if let Some(pos) = keep.and_then(|id| self.position(&id)) {
            self.selected = pos;
        }
        let wanted = wanted.and_then(|id| self.position(&id));
        if let Some(pos) = wanted {
            self.select(pos);
            self.scroll_to_selected();
        } else if reset {
            self.select_first();
        } else {
            self.selected = self.selected.min(self.entries.len().saturating_sub(1));
            self.scroll_to_selected();
        }
    }

    fn position(&self, id: &SharedString) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| self.item(entry).is_some_and(|item| item.id == *id))
    }

    /// Rank every section's items against the query and lay them out in
    /// rows.
    fn rank(&mut self) {
        self.entries.clear();
        self.rows.clear();
        self.entry_rows.clear();
        self.unmatched = false;
        let query = self.query().to_string();
        let Some(body) = &self.body else {
            self.list.reset(0);
            return;
        };

        self.ranker.by_name = body.by_name;
        let ranked =
            self.ranker
                .rank_sections(&query, &body.sections, body.filtering, self.at_home());

        for (section_ix, mut ranked) in ranked {
            let section = &body.sections[section_ix];
            if let Some(from) = section.alone_from {
                self.unmatched = self.entries.is_empty();
                if !self.unmatched {
                    ranked.truncate(from);
                }
            }
            ranked.truncate(section.limit.unwrap_or(usize::MAX));
            if ranked.is_empty() {
                continue;
            }
            if section.title.is_some() {
                let count = section
                    .count
                    .clone()
                    .unwrap_or_else(|| ranked.len().to_string().into());
                self.rows.push(Row::Header(section_ix, count));
            }
            let start = self.entries.len();
            self.entries.extend(ranked.into_iter().map(|r| Entry {
                section: section_ix,
                index: r.index,
                highlights: r.highlights,
                detail_highlights: r.detail_highlights,
            }));
            let end = self.entries.len();
            let columns = if section.full_rows { 1 } else { body.columns };
            for row_start in (start..end).step_by(columns) {
                let row_end = (row_start + columns).min(end);
                self.entry_rows
                    .extend(std::iter::repeat_n(self.rows.len(), row_end - row_start));
                self.rows.push(Row::Items(row_start..row_end));
            }
        }
        self.list.reset(self.rows.len());
    }

    /// Leaving a row cancels its action that waits for a second press.
    fn select(&mut self, ix: usize) {
        if ix != self.selected {
            self.presses.reset();
        }
        self.selected = ix;
    }

    fn select_first(&mut self) {
        self.presses.reset();
        self.selected = self.first_result().unwrap_or(0);
        self.menu = None;
        self.list.scroll_to_item(0);
    }

    /// The first row that a search found, past the notices.
    fn first_result(&self) -> Option<usize> {
        let sections = &self.body.as_ref()?.sections;
        let mut entries = self.entries.iter();
        (!self.query().trim().is_empty())
            .then(|| entries.position(|entry| !sections[entry.section].notice))?
    }

    fn item(&self, entry: &Entry) -> Option<&Item> {
        self.body
            .as_ref()?
            .sections
            .get(entry.section)?
            .items
            .get(entry.index)
    }

    fn selected_item(&self) -> Option<&Item> {
        self.item(self.entries.get(self.selected)?)
    }

    fn columns(&self) -> usize {
        self.body.as_ref().map_or(1, |body| body.columns)
    }

    /// The selected item's actions, or the view's when it has none.
    fn current_actions(&self) -> Option<&ActionPanel> {
        self.selected_item()
            .map(|item| &item.actions)
            .filter(|actions| !actions.is_empty())
            .or_else(|| Some(&self.body.as_ref()?.chrome.actions))
    }

    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh(cx);
        let action = self
            .current_actions()
            .and_then(|actions| actions.get(ix))
            .cloned();
        if let Some(action) = action {
            self.run(&action, window, cx);
        }
    }

    fn run(&mut self, action: &Action, window: &mut Window, cx: &mut Context<Self>) {
        let item = self.selected_item().map(|item| item.id.clone());
        let by_key = window.last_input_was_keyboard();
        let press = self.presses.press(item.as_ref(), action, by_key);
        if press == Press::Ignore {
            return;
        }
        if press == Press::Ask {
            let this = cx.weak_entity();
            let timer = cx.background_executor().timer(CONFIRM_FOR);
            crate::task::spawn_latest(cx, &self.confirm_timer, timer, move |_, cx| {
                this.update(cx, |this, cx| {
                    this.presses.reset();
                    cx.notify();
                })
                .ok();
            });
            cx.notify();
            return;
        }
        self.menu = None;
        let outcome = action.run(window, cx);
        self.apply_outcome(outcome, window, cx);
    }

    /// What `action` of the selected item is called now.
    fn action_title(&self, action: &Action) -> SharedString {
        let item = self.selected_item().map(|item| &item.id);
        self.presses.title(item, action)
    }

    fn apply_outcome(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        match outcome {
            Outcome::Close => close(window, cx),
            Outcome::Stay => cx.notify(),
            Outcome::Push(page) => self.push(page, None, cx),
            Outcome::PushWithInput(page, input) => self.push(page, Some(input), cx),
            Outcome::Pop => self.pop(cx),
            Outcome::PopToRoot => self.pop_to_root(cx),
            Outcome::SetQuery(text) => self.set_input(text, cx),
            Outcome::Open(id, query) => self.open(&id, query, cx),
        }
    }

    fn push(&mut self, page: Page, input: Option<String>, cx: &mut Context<Self>) {
        let observe = page.observe(cx);
        let crumb = self
            .selected_item()
            .map(|item| item.title.clone())
            .unwrap_or_default();
        self.stack.push(Pushed {
            page,
            _observe: observe,
            input: self.input.read(cx).committed(),
            selected: self.selected_item().map(|item| item.id.clone()),
            crumb,
        });
        let text = input.unwrap_or_default();
        self.input.update(cx, |input, cx| {
            input.set_value(text.clone(), cx);
            input.select_all(cx);
        });
        self.routed_input = text;
        self.clear_body();
        self.invalidate(true, cx);
    }

    fn pop(&mut self, cx: &mut Context<Self>) {
        if let Some(top) = self.stack.pop() {
            self.restore_below(top, cx);
        }
    }

    fn pop_to_root(&mut self, cx: &mut Context<Self>) {
        if !self.stack.is_empty() {
            let bottom = self.stack.swap_remove(0);
            self.stack.clear();
            self.restore_below(bottom, cx);
        }
    }

    fn restore_below(&mut self, popped: Pushed, cx: &mut Context<Self>) {
        self.set_text(popped.input.clone(), cx);
        self.routed_input = popped.input;
        self.restore = popped.selected;
        self.clear_body();
        self.invalidate(false, cx);
    }

    /// False when the key is left to the text field: a caret move.
    fn navigate(&mut self, key: NavKey, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.refresh(cx);
        if self.menu.is_some() {
            return self.navigate_menu(key, window, cx);
        }

        let grid = self.columns() > 1;
        let count = self.entries.len();
        match key {
            NavKey::Enter => {
                self.activate(0, window, cx);
                return true;
            }
            NavKey::Left | NavKey::Right => {
                let left = key == NavKey::Left;
                let row =
                    self.entry_rows
                        .get(self.selected)
                        .and_then(|&row| match &self.rows[row] {
                            Row::Items(range) if grid => Some(range.clone()),
                            _ => None,
                        });
                let facets = self.body.as_ref().and_then(|b| b.facets.as_deref());
                let empty = self.input.read(cx).value().is_empty();
                match sideways(left, self.selected, row, empty && facets.is_some()) {
                    Sideways::Select(ix) => self.select(ix),
                    Sideways::Facet(step) => {
                        if let Some(facets) = facets
                            && let Some(value) = facets.step(step > 0)
                        {
                            let on_change = facets.on_change.clone();
                            on_change(value, window, cx);
                        }
                    }
                    Sideways::Cursor => return false,
                    Sideways::Stay => {}
                }
            }
            _ if count == 0 => {}
            // A list wraps; a grid stops at its edges.
            NavKey::Up | NavKey::Down if !grid => {
                let forward = key == NavKey::Down;
                let next = step_selection(Some(self.selected), count, forward, |_| true);
                self.select(next.unwrap_or(0));
            }
            NavKey::Up => _ = self.move_row(false),
            NavKey::Down => _ = self.move_row(true),
        }
        self.scroll_to_selected();
        cx.notify();
        true
    }

    /// Move to the same column in the next or previous row of items. False at the edge.
    fn move_row(&mut self, down: bool) -> bool {
        let Some(&row) = self.entry_rows.get(self.selected) else {
            return false;
        };
        let Row::Items(current) = &self.rows[row] else {
            return false;
        };
        let column = self.selected - current.start;
        let mut rows: Box<dyn Iterator<Item = &Row>> = if down {
            Box::new(self.rows[row + 1..].iter())
        } else {
            Box::new(self.rows[..row].iter().rev())
        };
        if let Some(Row::Items(target)) = rows.find(|row| matches!(row, Row::Items(_))) {
            let ix = (target.start + column).min(target.end - 1);
            drop(rows);
            self.select(ix);
            return true;
        }
        false
    }

    fn page(&mut self, down: bool, cx: &mut Context<Self>) {
        self.refresh(cx);
        let count = self.entries.len();
        if count == 0 || self.menu.is_some() {
            return;
        }
        if !(0..ROWS_PER_PAGE).all(|_| self.move_row(down)) {
            self.select(if down { count - 1 } else { 0 });
        }
        self.scroll_to_selected();
        cx.notify();
    }

    fn scroll_to_selected(&self) {
        let Some(&row) = self.entry_rows.get(self.selected) else {
            return;
        };
        // The first entry brings its section header along.
        let row = if self.selected == 0 { 0 } else { row };
        self.list.scroll_to_item(row);
    }

    /// Backspace on an empty query steps back; false leaves it to the field.
    fn backspace(&mut self, cx: &mut Context<Self>) -> bool {
        if self.menu.is_some() || !self.input.read(cx).value().is_empty() {
            return false;
        }
        if !self.stack.is_empty() {
            self.pop(cx);
        } else if self.scope.is_some() {
            self.clear_scope(cx);
        } else if self.modules_first {
            self.set_modules_first(false);
            self.reroute(cx);
        } else {
            return false;
        }
        true
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.presses.reset();
        if self.menu.take().is_some() {
            cx.notify();
        } else if !self.input.read(cx).value().is_empty() {
            self.set_text(String::new(), cx);
            self.sync(cx);
        } else if !self.stack.is_empty() {
            self.pop(cx);
        } else if self.scope.is_some() {
            self.clear_scope(cx);
        } else if self.modules_first {
            self.set_modules_first(false);
            self.reroute(cx);
        } else {
            close(window, cx);
        }
    }

    fn toggle_menu(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
        self.menu = match self.menu {
            Some(_) => None,
            None => (!self.menu_actions(cx).is_empty()).then(|| {
                let field = cx.new(|cx| TextField::new(cx).bare().placeholder("Search actions…"));
                let _observe = cx.observe(&field, |this, field, cx| {
                    let filter = field.read(cx).committed();
                    if let Some(menu) = &mut this.menu
                        && menu.seen != filter
                    {
                        menu.seen = filter;
                        menu.selected = 0;
                        this.presses.reset();
                        cx.notify();
                    }
                });
                ActionMenu {
                    field,
                    seen: String::new(),
                    selected: 0,
                    _observe,
                }
            }),
        };
        cx.notify();
    }

    /// The menu's entries: section, keys and action. The inspector's
    /// related rows follow the item's actions, so the keyboard reaches them.
    fn menu_actions(&self, cx: &App) -> Vec<(Option<SharedString>, Option<SharedString>, Action)> {
        let filter = self
            .menu
            .as_ref()
            .map(|menu| menu.field.read(cx).committed().to_lowercase())
            .unwrap_or_default();
        let own = self
            .current_actions()
            .into_iter()
            .flat_map(|actions| &actions.sections)
            .flat_map(|section| section.actions.iter().map(|a| (section.title.clone(), a)))
            .enumerate()
            .map(|(ix, (section, action))| (section, action.menu_keys(ix), action.clone()));
        let related = self
            .inspector(cx)
            .related
            .into_iter()
            .filter(|related| related.title != content::ACTION_ROWS)
            .flat_map(|related| {
                let title = related.title;
                // Their shortcuts are not the item's, so none is shown.
                related
                    .rows
                    .into_iter()
                    .filter_map(move |row| Some((Some(title.clone()), None, row.action?)))
            });
        own.chain(related)
            .filter(|(_, _, action)| action.title.to_lowercase().contains(&filter))
            .collect()
    }

    fn navigate_menu(&mut self, key: NavKey, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let actions = self.menu_actions(cx);
        let Some(menu) = &mut self.menu else {
            return false;
        };
        let count = actions.len();
        match key {
            NavKey::Enter => {
                if let Some((_, _, action)) = actions.get(menu.selected) {
                    self.run(action, window, cx);
                }
                return true;
            }
            // The filter's caret.
            NavKey::Left | NavKey::Right => return false,
            _ if count == 0 => {}
            NavKey::Up | NavKey::Down => {
                let forward = key == NavKey::Down;
                menu.selected =
                    step_selection(Some(menu.selected), count, forward, |_| true).unwrap_or(0);
                self.presses.reset();
            }
        }
        cx.notify();
        true
    }

    /// Run the current action bound to `keystroke`, if any.
    fn run_shortcut(
        &mut self,
        keystroke: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.refresh(cx);
        let action = self
            .current_actions()
            .and_then(|actions| actions.iter().find(|a| a.matches(keystroke)))
            .cloned()
            .or_else(|| {
                let layout = cx.keyboard_layout().name();
                self.shown_widgets()?.shortcut(keystroke, layout, cx)
            });
        match action {
            Some(action) => {
                self.run(&action, window, cx);
                true
            }
            None => false,
        }
    }

    fn placeholder(&self) -> String {
        self.body
            .as_ref()
            .and_then(|body| body.chrome.placeholder.clone())
            .map_or_else(|| "Search…".to_string(), |p| p.to_string())
    }

    fn home_content(&mut self, query: &str, cx: &mut Context<Self>) -> Content {
        self.home_groups.clear();
        let mut list = List::new().placeholder(PLACEHOLDER);
        let all = 0..self.metas.len();
        if query.is_empty() && self.modules_first {
            return list.unit("module").section(self.module_section(all));
        }
        if query.is_empty() {
            // Recent is the apps module's group; build it so its notifies arrive.
            let apps = apps::AppsModule::DESCRIPTOR.id;
            if let Some(ix) = self.metas.iter().position(|meta| meta.id == apps) {
                self.ensure_module(ix, cx);
                self.home_groups.push(ix);
                let recent = apps::recent_items(apps::RECENT, cx);
                list = list.section(Section::new("Recent").exact().items(recent));
            }
            return list.unit("item").section(self.module_section(all));
        }
        let waiting = route::waiting(query, &self.metas);
        if !waiting.is_empty() {
            return list.unit("module").section(self.module_section(waiting));
        }
        self.universal(query, list.unit("result"), cx)
    }

    fn module_section(&self, modules: impl IntoIterator<Item = usize>) -> Section {
        Section::new("Modules")
            .exact()
            .items(modules.into_iter().map(|ix| {
                let meta = self.metas[ix].clone();
                let id = meta.id.clone();
                Item::new(format!("module:{id}"), meta.name.clone())
                    .icon(Lead::glyph(meta.icon))
                    .keywords(meta.description.clone())
                    .bonus(1)
                    .meta(Meta::text(meta.prefix.clone()))
                    .action(
                        Action::new("Open", move |_, _| Outcome::Open(id.clone(), String::new()))
                            .icon(IconName::ArrowRight),
                    )
                    .inspect(move |cx| match meta.preview {
                        Some(preview) => preview(&meta, cx),
                        None => meta.inspector(),
                    })
            }))
    }

    /// The modules as rows of the universal search, each above its own settings.
    fn named_modules(&self) -> Section {
        let mut modules = self.module_section(0..self.metas.len());
        modules.exact = false;
        modules.limit(3)
    }

    fn group(&mut self, id: &str, query: &str, cx: &mut Context<Self>) -> Option<Section> {
        let ix = self.metas.iter().position(|meta| meta.id == id)?;
        self.home_groups.push(ix);
        if let Some(section) = self.searched[ix].clone() {
            return Some(section);
        }
        let mut section = self.ensure_module(ix, cx)?.search(query, cx)?;
        // A workspace and a clip can share an id.
        for item in Rc::make_mut(&mut section.items) {
            item.id = format!("{id}:{}", item.id).into();
        }
        if !section.exact {
            self.searched[ix] = Some(section.clone());
        }
        Some(section)
    }

    fn universal(&mut self, query: &str, mut list: List, cx: &mut Context<Self>) -> List {
        let mut searched: Vec<_> = REGISTRY.iter().filter(|d| d.search.is_some()).collect();
        searched.sort_by_key(|d| d.search.map(|s| s.position));

        let mut fallbacks: Vec<Item> = Vec::new();
        // The first fallback row also offers each other fallback's main action.
        let mut borrowed: Vec<Action> = Vec::new();
        for d in searched {
            let rows = d.search.map_or(0, |s| s.rows);
            let Some(section) = self.group(d.id, query, cx) else {
                continue;
            };
            if !d.fallback {
                list = list.section(section.limit(rows));
                continue;
            }
            for item in section.items.iter().take(rows) {
                if !fallbacks.is_empty()
                    && let Some(main) = item.actions.get(0)
                {
                    let title = format!("{} in {}", main.title, d.name);
                    borrowed.push(main.clone().title(title));
                }
                fallbacks.push(item.clone());
            }
        }
        if let Some(first) = fallbacks.first_mut()
            && let Some(main) = first.actions.get(0)
            && !borrowed.is_empty()
        {
            let mut actions = ActionPanel::new().action(main.clone());
            for action in borrowed
                .into_iter()
                .chain(first.actions.iter().skip(1).cloned())
            {
                actions = actions.action(action);
            }
            first.actions = actions;
        }
        let all_modules = Item::new("fallback:modules", "Show all modules")
            .icon(Lead::glyph(IconName::GlyphRing))
            .meta(Meta::text("?"))
            .action(
                Action::new("Show Modules", |_, _| Outcome::SetQuery("?".into()))
                    .icon(IconName::ArrowRight),
            )
            .inspector(
                Inspector::new("Show all modules")
                    .subtitle("Every module and its prefix. Enter on one enters it."),
            );
        list.section(self.named_modules()).section(
            Section::new("Fallbacks")
                .exact()
                .items(fallbacks)
                .alone(all_modules),
        )
    }

    fn scope_chip(&self) -> ScopeChip {
        match self.scope.and_then(|ix| self.metas.get(ix)) {
            Some(meta) => ScopeChip::module(meta.icon, meta.name.clone()),
            None => ScopeChip::none(),
        }
    }

    fn breadcrumb(&self) -> Vec<SharedString> {
        let root = self
            .scope
            .and_then(|ix| self.metas.get(ix))
            .map_or("Home".into(), |meta| meta.name.clone());
        std::iter::once(root)
            .chain(self.stack.iter().map(|pushed| pushed.crumb.clone()))
            .chain(self.menu.is_some().then(|| "Actions".into()))
            .collect()
    }

    fn count_text(&self) -> SharedString {
        let chrome = self.body.as_ref().map(|body| &body.chrome);
        if let Some(count) = chrome.and_then(|chrome| chrome.count.clone()) {
            return count;
        }
        let unit = chrome.and_then(|chrome| chrome.unit).unwrap_or("result");
        let n = if self.unmatched {
            0
        } else {
            self.entries.len()
        };
        ui::format::plural(n, unit).into()
    }

    fn render_trailing(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(facets) = self.body.as_ref().and_then(|body| body.facets.as_deref()) else {
            return scope_count(self.count_text());
        };
        let values: Vec<SharedString> = facets.items.iter().map(|f| f.value.clone()).collect();
        let on_change = facets.on_change.clone();
        let this = cx.entity().downgrade();
        FacetsView::new(
            facets
                .items
                .iter()
                .map(|facet| (facet.title.clone(), facet.count.clone()))
                .collect(),
            facets.selected(),
        )
        .on_select(move |ix, window, cx| {
            if let Some(value) = values.get(ix) {
                on_change(value.clone(), window, cx);
                this.update(cx, |_, cx| cx.notify()).ok();
            }
        })
        .into_any_element()
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let (Some(row), Some(body)) = (self.rows.get(ix), &self.body) else {
            return div().into_any_element();
        };
        let since = self.cascade_since.unwrap_or_else(Instant::now);
        // How far a row rises as it cascades in.
        let rise = point(px(0.), motion::lift());
        let enter = |step| motion::Enter::Cascade {
            since,
            step,
            from: rise,
        };
        let row_id = (
            SharedString::from(format!("launcher-row-{}", self.cascade)),
            ix,
        );
        let range = match row {
            Row::Header(section, count) => {
                let title = body.sections[*section].title.clone().unwrap_or_default();
                let label = div().child(SectionLabel::new(title).count(count.clone()));
                return motion::enter(label, row_id, enter(ix)).into_any_element();
            }
            Row::Items(range) => range.clone(),
        };
        let first = range.start;
        let grid = body.columns > 1;
        let cell = grid && !body.sections[self.entries[first].section].full_rows;

        let cells = range.clone().map(|entry_ix| {
            let entry = &self.entries[entry_ix];
            let item = &body.sections[entry.section].items[entry.index];
            let selected = entry_ix == self.selected;
            let select = cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.select(entry_ix);
                this.activate(0, window, cx);
            });
            let content = if cell {
                ThumbCell::new(
                    ("launcher-cell", entry_ix),
                    item.icon.clone(),
                    item.title.clone(),
                )
                .meta(item.meta.text.clone(), item.meta.accent)
                .selected(selected)
                .on_click(select)
                .into_any_element()
            } else {
                IndexRow::new(("launcher-item", entry_ix), item.title.clone())
                    .lead(item.icon.clone())
                    .highlights(entry.highlights.clone())
                    .detail(item.subtitle.clone())
                    .detail_highlights(entry.detail_highlights.clone())
                    .meta(item.meta.clone())
                    .selected(selected)
                    .on_click(select)
                    .into_any_element()
            };
            let entry = div()
                .id(("launcher-entry", entry_ix))
                .debug_selector(|| format!("launcher-entry-{entry_ix}"))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| {
                        this.select(entry_ix);
                        this.menu = None;
                        this.toggle_menu(cx);
                    }),
                )
                .child(content);
            if cell {
                let cell_id = (
                    SharedString::from(format!("launcher-cell-{}", self.cascade)),
                    entry_ix,
                );
                let step = ix + entry_ix - first;
                motion::enter(entry, cell_id, enter(step)).into_any_element()
            } else {
                entry.into_any_element()
            }
        });
        if cell {
            div()
                .flex()
                .gap(cell_gap())
                .h(cell_height() + cell_gap())
                .children(cells)
                .into_any_element()
        } else {
            let row = div().when(grid, |row| row.pb(cell_gap())).children(cells);
            motion::enter(row, row_id, enter(ix)).into_any_element()
        }
    }

    fn render_index(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        VariableList::new(self.list.clone(), move |ix, _, cx| {
            this.update(cx, |this, cx| this.render_row(ix, cx))
                .unwrap_or_else(|_| div().into_any_element())
        })
        .size_full()
        .into_any_element()
    }

    fn inspector(&self, cx: &App) -> Inspector {
        if let Some(item) = self.selected_item() {
            let mut inspector = item.inspector_or_default(cx);
            if self.unmatched && self.selected == 0 {
                let rest = inspector.subtitle.take().unwrap_or_default();
                let subtitle = format!("No app, module or setting matches. {rest}");
                inspector.subtitle = Some(subtitle.trim_end().to_string().into());
            }
            return inspector;
        }
        let body = self.body.as_ref();
        if let Some(inspector) = body.and_then(|body| body.chrome.inspector.clone()) {
            return inspector;
        }
        let fallback = EmptyView::new(if body.is_some_and(|b| b.chrome.loading) {
            "Loading…"
        } else {
            "No results"
        });
        body.and_then(|body| body.empty.clone())
            .unwrap_or(fallback)
            .inspector()
    }

    fn render_inspector(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let width = launcher_size(&Config::global(cx).launcher, cx).width;
        let mut inspector = self
            .inspector(cx)
            .under_widgets(self.shown_widgets().is_some())
            .beside(self.columns(), width);
        let this = cx.entity().downgrade();
        let menu = self.menu.as_ref().map(|menu| {
            let actions = self.menu_actions(cx);
            inspector.subtitle = Some(
                format!(
                    "{} actions. Type to filter, enter runs the selected action.",
                    actions.len()
                )
                .into(),
            );
            let entries = actions
                .iter()
                .map(|(section, keys, action)| MenuEntry {
                    section: section.clone(),
                    icon: action.icon,
                    title: self.action_title(action),
                    keys: keys.clone(),
                    destructive: action.destructive,
                })
                .collect();
            let runs: Vec<Action> = actions.into_iter().map(|(_, _, action)| action).collect();
            let this = this.clone();
            MenuView {
                filter: menu.field.clone().into_any_element(),
                entries,
                selected: menu.selected,
                on_click: Some(Rc::new(move |ix, window, cx| {
                    if let Some(action) = runs.get(ix).cloned() {
                        this.update(cx, |this, cx| this.run(&action, window, cx))
                            .ok();
                    }
                })),
            }
        });
        for row in inspector.related.iter_mut().flat_map(|r| &mut r.rows) {
            if let Some(action) = &row.action
                && row.title == action.title
            {
                row.title = self.action_title(action);
            }
        }
        let related: Vec<Option<Action>> = inspector
            .related
            .iter()
            .flat_map(|related| related.rows.iter().map(|row| row.action.clone()))
            .collect();
        let on_related = Rc::new(move |ix: usize, window: &mut Window, cx: &mut App| {
            if let Some(Some(action)) = related.get(ix).cloned() {
                this.update(cx, |this, cx| this.run(&action, window, cx))
                    .ok();
            }
        });
        render_inspector(&inspector, menu, Some(on_related), window, cx)
    }

    fn render_act(&self, cx: &mut Context<Self>) -> ActionBar {
        let back = cx.listener(|this, _: &(), window, cx| this.cancel(window, cx));
        let bar =
            ActionBar::new(self.breadcrumb()).on_back(move |window, cx| back(&(), window, cx));
        let toggle = cx.listener(|this, _: &(), _, cx| this.toggle_menu(cx));
        if self.menu.is_some() {
            let run = cx.listener(|this, _: &(), window, cx| {
                this.navigate(NavKey::Enter, window, cx);
            });
            return bar
                .secondary(
                    ActionHint::new("Close Menu", "tab")
                        .on_click(move |window, cx| toggle(&(), window, cx)),
                )
                .primary(
                    ActionHint::new("Run", "enter")
                        .on_click(move |window, cx| run(&(), window, cx)),
                );
        }
        let Some(actions) = self.current_actions() else {
            return bar;
        };
        let mut bar = bar;
        // The first two show their own confirm step.
        let item = self.selected_item().map(|item| &item.id);
        let mut others = actions.iter().enumerate().skip(2);
        if let Some((ix, action)) = others.find(|(_, action)| self.presses.waits(item, action)) {
            let run = cx.listener(move |this, _: &(), window, cx| this.activate(ix, window, cx));
            let title = format!("Confirm {}", action.title);
            let keys = action.keys(ix).unwrap_or_default();
            bar = bar.secondary(
                ActionHint::new(title, keys).on_click(move |window, cx| run(&(), window, cx)),
            );
        }
        if let Some(second) = actions.get(1) {
            let activate = cx.listener(|this, _: &(), window, cx| this.activate(1, window, cx));
            bar = bar
                .secondary(
                    ActionHint::new(self.action_title(second), "shift enter")
                        .on_click(move |window, cx| activate(&(), window, cx)),
                )
                .secondary(
                    ActionHint::new("Actions", "tab")
                        .on_click(move |window, cx| toggle(&(), window, cx)),
                );
        }
        if let Some(first) = actions.get(0) {
            let activate = cx.listener(|this, _: &(), window, cx| this.activate(0, window, cx));
            bar = bar.primary(
                ActionHint::new(self.action_title(first), "enter")
                    .on_click(move |window, cx| activate(&(), window, cx)),
            );
        }
        bar
    }
}

#[derive(Debug, PartialEq)]
enum Sideways {
    Select(usize),
    Facet(isize),
    Cursor,
    Stay,
}

fn sideways(left: bool, selected: usize, row: Option<Range<usize>>, facets: bool) -> Sideways {
    let step = if left { -1 } else { 1 };
    match row {
        Some(row) if left && selected > row.start => Sideways::Select(selected - 1),
        Some(row) if !left && selected + 1 < row.end => Sideways::Select(selected + 1),
        Some(_) if facets => Sideways::Facet(step),
        Some(_) => Sideways::Stay,
        None if facets => Sideways::Facet(step),
        None => Sideways::Cursor,
    }
}

/// Navigation keys, after the launcher's own bindings resolved them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NavKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
}

fn is_function_key(key: &str) -> bool {
    key.strip_prefix('f')
        .is_some_and(|number| number.parse::<u8>().is_ok())
}

fn close(window: &mut Window, _cx: &mut App) {
    window.remove_window();
}

impl Focusable for Launcher {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(cx.theme().font_size());
        // A theme reload that changes the launcher tokens resizes it in place.
        let wanted = launcher_size(&Config::global(cx).launcher, cx);
        self.fit.request(window, wanted);
        let field = self.menu.as_ref().map_or(&self.input, |menu| &menu.field);
        let focus = field.read(cx).focus_handle(cx);
        if !focus.is_focused(window) {
            focus.focus(window, cx);
        }
        self.refresh(cx);
        if self.cascade_since.is_none() && !self.rows.is_empty() {
            self.cascade_since = Some(Instant::now());
        }

        if self.at_cards()
            && let Some(widgets) = &mut self.widgets
        {
            widgets.start(window.viewport_size().width, cx);
        }

        let trailing = self.render_trailing(cx);
        let index = self.render_index(cx);
        let inspector = self.render_inspector(window, cx);
        let act = self.render_act(cx);
        let keys = window.modifiers().control;
        let width = window.viewport_size().width;
        let widgets = self.shown_widgets();
        let widgets = widgets.map(|widgets| widgets.row(width, keys, cx));

        div()
            .id("launcher")
            .track_focus(&self.focus_handle)
            .key_context("Launcher")
            .capture_key_up(cx.listener(|this, event: &KeyUpEvent, _, _| {
                this.presses.key_up(&event.keystroke.key);
            }))
            .when(widgets.is_some(), |el| {
                el.on_modifiers_changed(cx.listener(|_, _, _, cx| cx.notify()))
            })
            // A pointer that rests reports a move too, at the place where it is.
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                let last = this.pointer.replace(event.position);
                if last.is_some_and(|last| last != event.position) {
                    motion::release_hover(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel(window, cx)))
            .on_action(cx.listener(|this, _: &Confirm, window, cx| {
                this.navigate(NavKey::Enter, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SecondaryConfirm, window, cx| {
                if this.menu.is_none() {
                    this.activate(1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleActions, _, cx| this.toggle_menu(cx)))
            .on_action(cx.listener(|this, _: &CursorUp, window, cx| {
                this.navigate(NavKey::Up, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CursorDown, window, cx| {
                this.navigate(NavKey::Down, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.page(false, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.page(true, cx)))
            // Ahead of the field: these keys move the selection or step back
            // unless only the caret has somewhere to go.
            .capture_action(cx.listener(|this, _: &text_field::Left, window, cx| {
                if this.navigate(NavKey::Left, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &text_field::Right, window, cx| {
                if this.navigate(NavKey::Right, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &text_field::Backspace, _, cx| {
                if this.backspace(cx) {
                    cx.stop_propagation();
                }
            }))
            .relative()
            .size_full()
            .child(
                LauncherFrame::new(self.scope_chip(), self.input.clone())
                    .trailing(trailing)
                    .index(index)
                    .columns(self.columns())
                    .inspector(inspector)
                    .act(act)
                    .when_some(widgets, LauncherFrame::widgets),
            )
    }
}

pub fn init(cx: &mut App) {
    let dir = services::cache::dir("thumbs");
    if let Some(dir) = dir.clone() {
        cx.background_spawn(async move { prepare_thumbs_dir(&dir) })
            .detach();
    }
    ThumbnailCache::init(cx, dir);
}

/// Thumbnails show the user's files, so the dir is 0700. A key holds the
/// source mtime, so entries of changed or removed files are never read again.
fn prepare_thumbs_dir(dir: &std::path::Path) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let made = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .and_then(|()| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)));
    if let Err(err) = made {
        tracing::warn!("thumbnail cache {}: {err}", dir.display());
    }
    services::cache::prune(dir, Duration::from_hours(30 * 24), |_| false);
}

fn launcher_size(cfg: &config::LauncherConfig, cx: &App) -> Size<gpui::Pixels> {
    let screen = crate::state::display_extent(None, cx);
    ui::patterns::launcher::window_size(Size::new(
        screen.width - px(cfg.margin_left + cfg.margin_right),
        screen.height - px(cfg.margin_top + cfg.margin_bottom),
    ))
}

/// The window that had the focus when the launcher last opened.
struct OpenedOver(Option<services::Window>);

impl Global for OpenedOver {}

/// The window the launcher opened over, also under a panel: with either open,
/// the compositor reports no focused window. It stays set after a close, so an
/// action can still reach the window.
pub fn opened_over(cx: &App) -> Option<&services::Window> {
    cx.try_global::<OpenedOver>()?.0.as_ref()
}

/// The focused window, else the last focused one if the focused monitor shows
/// it: a panel holds the keyboard over it. Over an empty workspace there is
/// none, whatever another monitor shows.
fn window_under(state: &services::CompositorState) -> Option<&services::Window> {
    state.active_window().or_else(|| {
        let monitor = state.monitor_by_name(state.focused_monitor.as_deref()?)?;
        let shown = [monitor.active_workspace_id, monitor.special_workspace_id];
        let mut windows = state.windows.iter();
        windows.find(|w| w.focus_order == Some(0) && shown.contains(&w.workspace_id))
    })
}

/// How long the compositor gets to take a closed launcher away.
const CLOSE_SETTLE: Duration = Duration::from_millis(50);

/// Run `then` once the launcher is gone, for an action that returns
/// [`Outcome::Close`] and acts on a window: until then the launcher holds the
/// keyboard, and Hyprland drops a focus request.
pub fn after_close(cx: &mut App, then: impl FnOnce(&mut App) + 'static) {
    let settled = cx.background_executor().timer(CLOSE_SETTLE);
    crate::task::spawn_latest(cx, &Latest::new(), settled, |_, cx| then(cx));
}

/// What a freshly opened launcher shows.
enum Start {
    Input(String),
    Module(ModuleId),
}

/// Open the launcher scoped to a module.
pub fn open(id: ModuleId, cx: &mut App) {
    show(Some(Start::Module(id)), cx);
}

/// Toggle the launcher window with optional prefilled input.
///
/// - Closed: opens it, with `input` if given.
/// - Open with `input`: replaces the input.
/// - Open without `input`: closes it.
pub fn toggle(input: Option<String>, cx: &mut App) {
    show(input.map(Start::Input), cx);
}

/// Only one surface is open at a time, so the open panel closes.
fn show(start: Option<Start>, cx: &mut App) {
    let kind = SurfaceKind::LAUNCHER;
    if let Some(handle) = ShellWindows::single::<Launcher>(cx, kind, None) {
        if let Some(start) = start
            && handle
                .update(cx, |launcher, _, cx| launcher.apply(start, cx))
                .is_ok()
        {
            return;
        }
        let _ = handle.update(cx, |_, window, _| window.remove_window());
        return;
    }

    let under = window_under(&AppState::compositor(cx).get()).cloned();
    cx.set_global(OpenedOver(under));
    ShellWindows::close_panel(cx);
    extension::refresh(cx);

    let cfg = &Config::global(cx).launcher;
    let placement = Placement {
        size: launcher_size(cfg, cx),
        anchor: Anchor::TOP,
        margin: Some((
            px(cfg.margin_top),
            px(cfg.margin_right),
            px(cfg.margin_bottom),
            px(cfg.margin_left),
        )),
        exclusive_zone: None,
    };
    ShellWindows::open(cx, kind, None, placement, move |window, cx| {
        cx.new(|cx| Launcher::new(start, window, cx))
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};

    use super::*;
    use crate::launcher::page::{Build, LauncherPage};

    /// Rows whose first action asks for a confirmation, with a log of what ran.
    struct Rows(Log);

    type Log = Rc<RefCell<Vec<String>>>;

    impl LauncherPage for Rows {
        fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
            let action = |title: &'static str, row: &'static str| {
                let log = self.0.clone();
                Action::new(title, move |_, _| {
                    log.borrow_mut().push(format!("{title} {row}"));
                    Outcome::Stay
                })
            };
            List::new().section(
                Section::new("Rows").items(["one", "two", "three"].map(|row| {
                    Item::new(row, row)
                        .action(action("End", row).confirm())
                        .action(action("Close", row))
                })),
            )
        }
    }

    pub(super) fn open(cx: &mut TestAppContext) -> (Entity<Launcher>, Log, &mut VisualTestContext) {
        crate::windows::tests::init(cx);
        cx.update(|cx| {
            cx.set_global(crate::config::State::default());
            ConfigSignals::init(cx);
        });
        let log = Log::default();
        let page = cx.new(|_| Rows(log.clone()));
        let (launcher, cx) = cx.add_window_view(|window, cx| {
            let mut launcher = Launcher::new(Some(Start::Input("?".into())), window, cx);
            launcher.push(Page::new(page), None, cx);
            launcher
        });
        cx.run_until_parked();
        (launcher, log, cx)
    }

    /// Add a module that no descriptor names, as an extension is.
    pub(super) fn add_module(launcher: &mut Launcher, name: &str, build: Build) {
        let id = name.to_lowercase();
        launcher.metas.push(ModuleMeta {
            prefix: format!(";{id}").into(),
            id: id.into(),
            aliases: Vec::new(),
            name: name.to_string().into(),
            icon: IconName::Layers,
            description: "Found at run time".into(),
            build,
            preview: None,
        });
        launcher.modules.push(None);
        launcher.searched.push(None);
    }

    fn title(launcher: &Entity<Launcher>, cx: &VisualTestContext) -> String {
        launcher.read_with(cx, |this, _| {
            let action = this.current_actions().and_then(|actions| actions.get(0));
            this.action_title(action.unwrap()).to_string()
        })
    }

    fn release(key: &'static str, cx: &mut VisualTestContext) {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyUpEvent { keystroke });
    }

    #[gpui::test]
    fn an_action_that_asks_runs_on_the_second_enter(cx: &mut TestAppContext) {
        let (launcher, log, cx) = open(cx);
        let enter = |cx: &mut VisualTestContext| {
            cx.simulate_keystrokes("enter");
            release("enter", cx);
        };

        enter(cx);
        assert_eq!(title(&launcher, cx), "Confirm");
        assert!(log.borrow().is_empty());
        enter(cx);
        assert_eq!(title(&launcher, cx), "End");
        assert_eq!(*log.borrow(), ["End one"]);

        enter(cx);
        cx.executor().advance_clock(CONFIRM_FOR);
        cx.run_until_parked();
        assert_eq!(title(&launcher, cx), "End");
        enter(cx);
        assert_eq!(title(&launcher, cx), "Confirm");
        cx.simulate_keystrokes("tab escape");
        assert_eq!(title(&launcher, cx), "End");
        assert_eq!(*log.borrow(), ["End one"]);
    }

    #[gpui::test]
    fn a_module_is_found_by_its_name(cx: &mut TestAppContext) {
        let (launcher, _, cx) = open(cx);
        let modules = launcher.read_with(cx, |this, _| this.named_modules());
        for (query, found) in [("clipboard", "Clipboard"), ("windows", "Workspaces")] {
            let ranked = Ranker::default().rank(query, &modules.items);
            assert_eq!(modules.items[ranked[0].index].title, found, "{query}");
        }
    }

    struct Found(SharedString);

    impl LauncherPage for Found {
        fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
            List::new().item(Item::new("row", format!("built {}", self.0)))
        }
    }

    #[gpui::test]
    fn a_module_found_at_run_time_opens(cx: &mut TestAppContext) {
        let (launcher, _, cx) = open(cx);
        launcher.update(cx, |this, _| {
            for name in ["Notes", "Projects"] {
                add_module(this, name, |meta, cx| {
                    Page::new(cx.new(|_| Found(meta.id.clone())))
                });
            }
        });
        let shown = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            launcher.read_with(cx, |this, _| {
                let title = this.selected_item().map(|item| item.title.to_string());
                (this.breadcrumb(), title.unwrap_or_default())
            })
        };

        launcher.update(cx, |this, cx| this.set_input(";projects".into(), cx));
        assert_eq!(
            shown(cx),
            (vec!["Projects".into()], "built projects".into())
        );
        launcher.update(cx, |this, cx| this.open("notes", String::new(), cx));
        assert_eq!(shown(cx), (vec!["Notes".into()], "built notes".into()));

        let modules = launcher.read_with(cx, |this, _| this.named_modules());
        let ranked = Ranker::default().rank("projects", &modules.items);
        assert_eq!(modules.items[ranked[0].index].title, "Projects");
    }

    #[gpui::test]
    fn a_move_of_the_selection_cancels_the_confirmation(cx: &mut TestAppContext) {
        let (launcher, log, cx) = open(cx);
        let press = |key: &'static str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(key);
            release(key, cx);
        };
        for away in [["down", "up"], ["pagedown", "pageup"]] {
            press("enter", cx);
            assert_eq!(title(&launcher, cx), "Confirm");
            for key in away {
                press(key, cx);
            }
            assert_eq!(title(&launcher, cx), "End", "{away:?}");
        }
        press("enter", cx);
        assert_eq!(title(&launcher, cx), "Confirm");
        assert!(log.borrow().is_empty());

        let row = cx.debug_bounds("launcher-entry-1").unwrap().center();
        cx.simulate_click(row, Modifiers::none());
        assert!(log.borrow().is_empty());
        cx.simulate_click(row, Modifiers::none());
        assert_eq!(*log.borrow(), ["End two"]);
    }

    /// An error above two results.
    struct Failed(fn(Section) -> Section, Log);

    impl LauncherPage for Failed {
        fn content(&mut self, _query: &str, _cx: &mut Context<Self>) -> Content {
            let item = |title: &'static str| {
                let log = self.1.clone();
                Item::new(title, title).action(Action::new("Run", move |_, _| {
                    log.borrow_mut().push(title.into());
                    Outcome::Stay
                }))
            };
            List::new()
                .section((self.0)(Section::untitled()).item(item("error")))
                .section(Section::untitled().items([item("one"), item("two")]))
        }
    }

    #[gpui::test]
    fn a_search_with_a_match_starts_below_a_notice(cx: &mut TestAppContext) {
        let (launcher, _, cx) = open(cx);
        for (section, ran) in [
            (Section::notice as fn(Section) -> Section, "two"),
            (Section::exact, "error"),
        ] {
            let log = Log::default();
            launcher.update(cx, |this, cx| {
                let page = cx.new(|_| Failed(section, log.clone()));
                this.push(Page::new(page), None, cx);
            });
            for text in ["", "two", "none", ""] {
                launcher.update(cx, |this, cx| this.set_text(text.into(), cx));
                cx.run_until_parked();
                cx.simulate_keystrokes("enter");
                release("enter", cx);
            }
            assert_eq!(*log.borrow(), ["error", ran, "error", "error"]);
        }
    }

    /// Two full rows, 41 cells and a full row.
    struct Mixed;

    impl LauncherPage for Mixed {
        fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
            let item = |name: String| Item::new(name.clone(), name);
            let row = |name: &str| item(name.into());
            List::new()
                .wide_grid(true, cx)
                .section(
                    Section::untitled()
                        .notice()
                        .full_rows()
                        .items([row("move"), row("work")]),
                )
                .section(Section::new("Files").items((0..41).map(|ix| item(format!("{ix}.png")))))
                .section(Section::untitled().full_rows().item(row("hidden")))
        }
    }

    #[gpui::test]
    fn the_keys_cross_full_rows_and_cells(cx: &mut TestAppContext) {
        cx.update(ui::init);
        let (launcher, _, cx) = open(cx);
        launcher.update(cx, |this, cx| {
            let page = Page::new(cx.new(|_| Mixed));
            this.push(page, None, cx);
        });
        cx.run_until_parked();
        for (step, (key, selected)) in [
            ("down", 1),
            ("right", 1),
            ("down", 2),
            ("right", 3),
            ("right", 4),
            ("down", 8),
            ("up", 4),
            ("up", 1),
            ("down", 2),
            ("right", 3),
            ("pagedown", 31),
            ("pagedown", 43),
            ("up", 42),
            ("down", 43),
            ("pageup", 18),
            ("pageup", 0),
        ]
        .into_iter()
        .enumerate()
        {
            cx.simulate_keystrokes(key);
            launcher.read_with(cx, |this, _| {
                assert_eq!(this.selected, selected, "{step} {key}")
            });
        }

        let bounds = |ix: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(ix).unwrap();
        let full = bounds("launcher-entry-1", cx);
        let first = bounds("launcher-entry-2", cx);
        let fourth = bounds("launcher-entry-5", cx);
        assert_eq!(full.size.height, ui::patterns::row_height());
        assert!(full.bottom() < first.top(), "{full:?} {first:?}");
        assert!(fourth.right() <= full.right(), "{fourth:?} {full:?}");
        for (row, ix) in [(fourth, 5), (full, 1)] {
            cx.simulate_click(row.center(), Modifiers::none());
            launcher.read_with(cx, |this, _| assert_eq!(this.selected, ix));
        }
    }

    #[gpui::test]
    fn a_held_key_runs_one_action(cx: &mut TestAppContext) {
        let (_, log, cx) = open(cx);
        cx.simulate_keystrokes("shift-enter shift-enter shift-enter");
        assert_eq!(*log.borrow(), ["Close one"]);
        release("shift-enter", cx);
        cx.simulate_keystrokes("shift-enter");
        assert_eq!(*log.borrow(), ["Close one", "Close one"]);
    }

    #[gpui::test]
    fn a_click_reaches_a_row_before_the_pointer_moves(cx: &mut TestAppContext) {
        let (launcher, _, cx) = open(cx);
        let row = cx.debug_bounds("launcher-entry-1").unwrap().center();
        cx.simulate_click(row, Modifiers::none());
        launcher.read_with(cx, |this, _| assert_eq!(this.selected, 1));
        assert_eq!(title(&launcher, cx), "Confirm");

        let row = cx.debug_bounds("launcher-entry-2").unwrap().center();
        cx.simulate_mouse_down(row, MouseButton::Right, Modifiers::none());
        launcher.read_with(cx, |this, _| {
            assert_eq!(this.selected, 2);
            assert!(this.menu.is_some());
        });
    }

    #[test]
    fn the_launcher_opens_over_the_window_under_a_panel() {
        let window = |id: &str, workspace_id, focus_order| services::Window {
            id: id.into(),
            workspace_id,
            focus_order,
            ..Default::default()
        };
        let monitor = |name: &str, active_workspace_id| services::Monitor {
            name: name.into(),
            active_workspace_id,
            ..Default::default()
        };
        let mut state = services::CompositorState {
            monitors: vec![monitor("left", 2), monitor("right", 3)],
            focused_monitor: Some("left".into()),
            windows: vec![window("a", 2, Some(1)), window("b", 2, Some(0))],
            ..Default::default()
        };
        let under = |state: &services::CompositorState| window_under(state).map(|w| w.id.clone());
        assert_eq!(under(&state).as_deref(), Some("b"));
        state.focused_monitor = Some("right".into());
        assert_eq!(under(&state), None);
        state.windows[0].is_focused = true;
        assert_eq!(under(&state).as_deref(), Some("a"));
        state.windows = vec![window("c", 1, Some(0)), window("d", 2, None)];
        assert_eq!(under(&state), None);
    }

    #[test]
    fn grid_arrows_cross_the_row_then_change_the_facet() {
        assert_eq!(sideways(false, 2, Some(2..4), true), Sideways::Select(3));
        assert_eq!(sideways(false, 3, Some(2..4), true), Sideways::Facet(1));
        assert_eq!(sideways(true, 3, Some(2..4), true), Sideways::Select(2));
        assert_eq!(sideways(true, 2, Some(2..4), true), Sideways::Facet(-1));
        assert_eq!(sideways(true, 2, Some(2..4), false), Sideways::Stay);
        assert_eq!(sideways(false, 4, Some(4..5), true), Sideways::Facet(1));
    }

    #[test]
    fn list_arrows_change_the_facet_or_move_the_cursor() {
        assert_eq!(sideways(true, 0, None, true), Sideways::Facet(-1));
        assert_eq!(sideways(false, 0, None, false), Sideways::Cursor);
    }
}
