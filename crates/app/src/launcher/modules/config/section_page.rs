use gpui::{App, AppContext, Context, SharedString};
use ui::{IconName, Level, format};

use super::choice_page::ChoicePage;
use super::schema::{ConfigPath, Editable, Editor, Field, Group, write_switch};
use super::value_page::ValuePage;
use crate::config::{ConfigSignals, store};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, Fact, Hero, Inspector, Item, Lead, List, Meta, Related, RelatedRow, Section,
    option_row,
};
use crate::launcher::page::LauncherPage;
use crate::state::watch;

pub const GLYPH: IconName = IconName::GlyphHash;
const META_CHARS: usize = 18;

pub struct SectionPage<S: Editable> {
    path: ConfigPath<S>,
    title: &'static str,
    groups: Vec<Group<S>>,
}

impl<S: Editable> SectionPage<S> {
    pub fn new(path: ConfigPath<S>, cx: &mut Context<Self>) -> Self {
        Self::with_groups(path, S::title(), S::groups(), cx)
    }

    /// A page over part of a struct, as a bundle row opens.
    pub fn with_groups(
        path: ConfigPath<S>,
        title: &'static str,
        groups: Vec<Group<S>>,
        cx: &mut Context<Self>,
    ) -> Self {
        watch_revision(cx);
        Self {
            path,
            title,
            groups,
        }
    }
}

/// Redraw whenever any edit, save or reload lands.
pub fn watch_revision<V: 'static>(cx: &mut Context<V>) {
    watch(
        cx,
        ConfigSignals::global(cx).revision.signal(),
        |_, _, cx| cx.notify(),
    );
}

impl<S: Editable> LauncherPage for SectionPage<S> {
    fn search(&mut self, _query: &str, cx: &mut Context<Self>) -> Option<Section> {
        self.path
            .is_root()
            .then(|| Section::new("Settings").items(search_items(&self.path, cx)))
    }

    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let root = self.path.is_root();
        let mut list = List::new()
            .title(self.title)
            .placeholder("Search settings…")
            .unit(if root { "section" } else { "setting" })
            .actions(file_actions(ActionPanel::new()));
        for group in &self.groups {
            let mut items = group
                .fields
                .iter()
                .filter(|field| !field.editor.is_empty())
                .map(|field| field_item(&self.path, field, cx))
                .peekable();
            if items.peek().is_none() {
                continue;
            }
            let title = if group.title.is_empty() {
                if root { "Sections" } else { self.title }
            } else {
                group.title
            };
            list = list.section(Section::new(title).items(items));
        }
        let shortcuts = S::shortcuts(cx);
        if !shortcuts.is_empty() {
            list = list.section(Section::new("More").items(shortcuts));
        }
        list
    }
}

/// Save and discard, reachable from every row.
pub fn file_actions(panel: ActionPanel) -> ActionPanel {
    panel.section(
        "config.toml",
        [
            Action::new("Save", |_, cx| {
                store::save(cx);
                Outcome::Stay
            })
            .icon(IconName::Save)
            .shortcut("ctrl-s"),
            Action::new("Discard unsaved changes", |_, cx| {
                store::discard(cx);
                Outcome::Stay
            })
            .icon(IconName::RotateCcw)
            .shortcut("ctrl-shift-d")
            .destructive(),
        ],
    )
}

/// A "File" fact per file, unsaved `config.toml` edits counted.
fn file_facts(files: &[&'static str]) -> Vec<Fact> {
    files
        .iter()
        .map(|&file| match store::pending() {
            pending if file == "config.toml" && pending > 0 => {
                Fact::new("File", format!("{file} · {pending} unsaved"))
            }
            _ => Fact::new("File", file),
        })
        .collect()
}

/// The facts block of a setting: Key, `facts`, its File(s), then the keys not
/// saved yet.
pub fn setting_facts(
    inspector: Inspector,
    key: impl Into<SharedString>,
    facts: impl IntoIterator<Item = Fact>,
    files: &[&'static str],
) -> Inspector {
    let inspector = inspector
        .fact("Key", key)
        .facts(facts)
        .facts(file_facts(files));
    match pending_rows() {
        Some(pending) => inspector.related(pending),
        None => inspector,
    }
}

/// The hero of a field: its own, else its live preview. `option` is the
/// choice the hero shows, `None` for the current value.
pub fn field_hero<S: Editable>(
    path: &ConfigPath<S>,
    field: &Field<S>,
    option: Option<usize>,
    cx: &App,
) -> Option<Hero> {
    if let Some(hero) = &field.hero {
        return Some(hero(path, option, cx));
    }
    let preview = field.preview.clone()?;
    let path = path.clone();
    Some(Hero::custom(move |_, cx| preview(&path, cx)))
}

fn pending_rows() -> Option<Related> {
    let keys = store::pending_keys();
    (!keys.is_empty()).then(|| {
        Related::new("Pending").rows(keys.into_iter().map(|key| {
            RelatedRow::new(key)
                .lead(Lead::glyph(GLYPH))
                .meta(Meta::text("not saved"))
        }))
    })
}

fn meta_value<S: Editable>(field: &Field<S>, section: &S) -> String {
    match &field.editor {
        Editor::Nested { count, .. } => format::plural(*count, "setting"),
        Editor::Bundle(fields) => format::plural(fields.len(), "setting"),
        Editor::Custom { .. } => String::new(),
        _ => format::truncate(&field.display(section), META_CHARS),
    }
}

/// The row for a field. A nested child with a single setting is hoisted:
/// that setting becomes the row, so no page ever holds one field.
pub fn field_item<S: Editable>(path: &ConfigPath<S>, field: &Field<S>, cx: &App) -> Item {
    if let Editor::Nested {
        hoist: Some(hoist), ..
    } = &field.editor
    {
        return hoist(field, path, cx);
    }
    let section = path.read(cx);
    let key_path = path.field_key(field);
    let modified = field.is_modified(section);
    let value = meta_value(field, section);

    let mut meta = if value.is_empty() {
        Meta::default()
    } else {
        Meta::text(value)
    };
    if modified {
        meta = meta.dot(Level::Accent);
    }
    let (shown, shown_field, shown_key) = (path.clone(), field.clone(), key_path.clone());
    Item::new(key_path.clone(), field.label)
        .icon(Lead::glyph(GLYPH))
        .keywords(format!("{key_path} {}", field.description))
        .meta(meta)
        .actions(field_actions(path, field, &key_path, modified))
        .inspect(move |cx| field_inspector(&shown, &shown_field, &shown_key, cx))
}

pub fn search_items<S: Editable>(path: &ConfigPath<S>, cx: &App) -> Vec<Item> {
    let item = |field: &Field<S>| {
        let mut item = field_item(path, field, cx);
        item.title = format!("{} › {}", S::title(), field.label).into();
        // Descriptions hold `;` and other prefix characters: match the key only.
        item.keywords = Some(item.id.clone());
        item
    };
    S::fields()
        .iter()
        .filter(|field| !field.editor.is_empty())
        .flat_map(|field| match &field.editor {
            Editor::Nested { search, .. } => search(path, cx),
            Editor::Bundle(fields) => fields.iter().map(item).collect(),
            Editor::Custom { .. } => Vec::new(),
            _ => vec![item(field)],
        })
        .collect()
}

/// [`field_item`] for the one field of `child`, titled after its parent.
pub fn hoisted_item<C: Editable>(
    parent: &Field<impl Editable>,
    child: &ConfigPath<C>,
    cx: &App,
) -> Item {
    let Some(field) = C::fields().pop() else {
        return Item::new(parent.key, parent.label);
    };
    let title: SharedString = format!("{} · {}", parent.label, field.label).into();
    let mut item = field_item(child, &field, cx);
    item.title = title;
    item
}

/// What Enter does for a field. `labeled` names the field, for menus that
/// list several fields' actions.
pub fn primary_action<S: Editable>(
    path: &ConfigPath<S>,
    field: &Field<S>,
    labeled: bool,
) -> Action {
    let title = |verb: &str| -> String {
        if labeled {
            format!("{verb} {}", field.label.to_lowercase())
        } else {
            verb.to_string()
        }
    };
    let path = path.clone();
    let field = field.clone();
    match &field.editor {
        Editor::Toggle(lens) => {
            let lens = *lens;
            Action::new(title("Toggle"), move |_, cx| {
                path.write(&field, |s| (lens.set)(s, !(lens.get)(s)), cx);
                Outcome::Stay
            })
            .icon(IconName::Check)
        }
        Editor::ThemeSwitch { on, set } => {
            let (on, set) = (*on, *set);
            Action::new(title("Toggle"), move |_, cx| {
                write_switch(set, !on, cx);
                Outcome::Stay
            })
            .icon(IconName::Check)
        }
        Editor::Choice { .. } => Action::new(title("Choose"), move |_, cx| {
            let page = cx.new(|cx| ChoicePage::new(path.clone(), field.clone(), cx));
            Outcome::push(page)
        })
        .icon(IconName::ListTree),
        Editor::Number { .. } | Editor::Text { .. } => Action::new(title("Edit"), move |_, cx| {
            // A number starts as itself, not as its formatted reading.
            let section = path.read(cx);
            let current = field.input_text(section);
            let page = cx.new(|cx| ValuePage::new(path.clone(), field.clone(), cx));
            Outcome::push_with_input(page, current)
        })
        .icon(IconName::Pencil),
        Editor::Nested { open, .. } | Editor::Custom { open } => {
            let open = open.clone();
            Action::new(title("Open"), move |_, cx| {
                Outcome::Push(open(path.clone(), cx))
            })
            .icon(IconName::ChevronRight)
        }
        Editor::Bundle(fields) => {
            let fields = fields.clone();
            Action::new(title("Open"), move |_, cx| {
                let groups = vec![Group::new("", fields.to_vec())];
                let page =
                    cx.new(|cx| SectionPage::with_groups(path.clone(), field.label, groups, cx));
                Outcome::push(page)
            })
            .icon(IconName::ChevronRight)
        }
    }
}

fn reset_action<S: Editable>(path: &ConfigPath<S>, field: &Field<S>, modified: bool) -> Action {
    let path = path.clone();
    let field = field.clone();
    let reset = Action::new("Reset to default", move |_, cx| {
        path.reset(&field, cx);
        Outcome::Stay
    })
    .icon(IconName::RotateCcw)
    .shortcut("ctrl-r");
    if modified { reset.destructive() } else { reset }
}

fn field_actions<S: Editable>(
    path: &ConfigPath<S>,
    field: &Field<S>,
    key_path: &str,
    modified: bool,
) -> ActionPanel {
    let mut panel = ActionPanel::new();
    let named = presets(field);
    if !named.is_empty() {
        // Enter and Shift+Enter step a number that offers presets.
        for (title, icon, direction) in [
            ("Increase", IconName::ChevronUp, 1.),
            ("Decrease", IconName::ChevronDown, -1.),
        ] {
            let (path, field) = (path.clone(), field.clone());
            panel = panel.action(
                Action::new(title, move |_, cx| {
                    if let Some(value) = field.stepped(path.read(cx), direction) {
                        field.set_number(&path, value, cx);
                    }
                    Outcome::Stay
                })
                .icon(icon),
            );
        }
    }
    panel = panel.action(primary_action(path, field, false));
    if !matches!(field.editor, Editor::Custom { .. }) {
        panel = panel.action(reset_action(path, field, modified));
    }
    match &field.editor {
        Editor::Nested { quick, .. } => panel = panel.section("Settings", quick(path)),
        Editor::Bundle(fields) => {
            let quick = fields
                .iter()
                .filter(|f| !f.editor.is_empty())
                .map(|f| primary_action(path, f, true));
            panel = panel.section("Settings", quick);
        }
        _ if !named.is_empty() => {
            panel = panel.section(
                "Presets",
                named
                    .iter()
                    .map(|&(label, value)| preset_action(path, field, label, value)),
            );
        }
        _ => {}
    }
    panel = panel.action(Action::copy(key_path.to_string()).title("Copy key"));
    file_actions(panel)
}

fn presets<S: Editable>(field: &Field<S>) -> &'static [(&'static str, f64)] {
    match field.editor {
        Editor::Number { presets, .. } => presets,
        _ => &[],
    }
}

/// Stored f32 tokens read back a hair off their preset.
fn is_preset(value: f64, preset: f64) -> bool {
    (value - preset).abs() < 1e-4
}

fn preset_action<S: Editable>(
    path: &ConfigPath<S>,
    field: &Field<S>,
    label: &'static str,
    value: f64,
) -> Action {
    let (path, field) = (path.clone(), field.clone());
    Action::new(label, move |_, cx| {
        field.set_number(&path, value, cx);
        Outcome::Stay
    })
}

fn value_rows<S: Editable>(path: &ConfigPath<S>, field: &Field<S>, cx: &App) -> Related {
    let section = path.read(cx);
    let related = Related::new("Value");
    match &field.editor {
        Editor::Choice {
            current, options, ..
        } => {
            let selected = current(section);
            related.rows(options.iter().enumerate().map(|(ix, option)| {
                let (path, field) = (path.clone(), field.clone());
                option_row(
                    option.label,
                    ix == selected,
                    Action::new(option.label, move |_, cx| {
                        field.choose(&path, ix, cx);
                        Outcome::Stay
                    }),
                )
            }))
        }
        Editor::Toggle(lens) => {
            let on = (lens.get)(section);
            related.rows([true, false].map(|value| {
                let (path, field, lens) = (path.clone(), field.clone(), *lens);
                option_row(
                    if value { "On" } else { "Off" },
                    on == value,
                    Action::new(if value { "On" } else { "Off" }, move |_, cx| {
                        path.write(&field, |s| (lens.set)(s, value), cx);
                        Outcome::Stay
                    }),
                )
            }))
        }
        Editor::ThemeSwitch { on, set } => related.rows([true, false].map(|value| {
            let (label, set) = (if value { "On" } else { "Off" }, *set);
            option_row(
                label,
                *on == value,
                Action::new(label, move |_, cx| {
                    write_switch(set, value, cx);
                    Outcome::Stay
                }),
            )
        })),
        Editor::Nested { rows, .. } => related.rows(rows(path, cx)),
        Editor::Bundle(fields) => Related::new("Settings").rows(
            fields
                .iter()
                .filter(|f| !f.editor.is_empty())
                .map(|f| child_row(path, f, section)),
        ),
        Editor::Number { presets, .. } if !presets.is_empty() => {
            let value = field.number_value(section);
            related
                .rows(presets.iter().map(|&(label, preset)| {
                    option_row(
                        label,
                        is_preset(value, preset),
                        preset_action(path, field, label, preset),
                    )
                }))
                .row(edit_row(path, field, section))
        }
        Editor::Number { .. } | Editor::Text { .. } | Editor::Custom { .. } => {
            related.row(edit_row(path, field, section))
        }
    }
}

fn edit_row<S: Editable>(path: &ConfigPath<S>, field: &Field<S>, section: &S) -> RelatedRow {
    RelatedRow::new(match field.editor {
        Editor::Custom { .. } => "Open",
        _ => "Edit value",
    })
    .lead(IconName::Pencil)
    .meta(Meta::text(format::truncate(
        &field.display(section),
        META_CHARS,
    )))
    .action(primary_action(path, field, false))
}

pub fn child_row<S: Editable>(path: &ConfigPath<S>, field: &Field<S>, section: &S) -> RelatedRow {
    RelatedRow::new(field.label)
        .lead(Lead::glyph(GLYPH))
        .meta(Meta::text(meta_value(field, section)))
        .action(primary_action(path, field, true))
}

fn field_inspector<S: Editable>(
    path: &ConfigPath<S>,
    field: &Field<S>,
    key_path: &str,
    cx: &App,
) -> Inspector {
    let section = path.read(cx);
    let value = field.display(section);
    let mut inspector = setting_facts(
        Inspector::new(field.label).related(value_rows(path, field, cx)),
        key_path.to_string(),
        [
            Fact::new("Value", format::truncate(&value, META_CHARS)),
            Fact::new(
                "Default",
                format::truncate(&field.display_default(), META_CHARS),
            ),
        ],
        &field.files(),
    );
    if !field.description.is_empty() {
        inspector = inspector.subtitle(field.description);
    }
    if !value.is_empty()
        && matches!(
            field.editor,
            Editor::Choice { .. }
                | Editor::Toggle(_)
                | Editor::ThemeSwitch { .. }
                | Editor::Number { .. }
        )
    {
        inspector = inspector.tag(format::truncate(&value, META_CHARS), Level::Muted);
    }
    if let Some(hero) = field_hero(path, field, None, cx) {
        inspector = inspector.hero(hero);
    }
    inspector
}
