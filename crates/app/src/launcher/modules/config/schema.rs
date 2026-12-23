//! How a config struct describes itself to the editor: a title, its
//! [`Field`]s with their serde keys (optionally in [`Group`]s), and
//! optionally a page of its own.
//!
//! A [`ConfigPath`] ties a section to its place in the live [`Config`] and in
//! `config.toml`, so a page deep in the tree can read and write without
//! knowing its parents.

use std::fmt::Write as _;
use std::rc::Rc;

use gpui::{AnyElement, App, AppContext};
use serde::Serialize;
use toml_edit::ser::ValueSerializer;
use ui::{ActiveTheme, IconName, Theme, Token as _, Tokens, TokensPartial};

use super::section_page::{SectionPage, child_row, hoisted_item, primary_action, search_items};
use crate::config::Config;
use crate::config::store::{self, Edit};
use crate::launcher::action::Action;
use crate::launcher::content::{Hero, Item, RelatedRow};
use crate::launcher::modules::theme::apply_theme;
use crate::launcher::page::Page;

pub trait Editable: Serialize + Default + Clone + 'static {
    fn title() -> &'static str;

    /// Fields in display order.
    fn fields() -> Vec<Field<Self>>;

    /// Fields under headings. One unnamed group by default; a struct that
    /// overrides this builds `fields()` by flattening it.
    fn groups() -> Vec<Group<Self>> {
        vec![Group::new("", Self::fields())]
    }

    /// A page that replaces the generic field list; `None` gets
    /// [`SectionPage`].
    fn page(_path: ConfigPath<Self>, _cx: &mut App) -> Option<Page> {
        None
    }

    /// Rows that are not fields, listed last: shortcuts to related pages.
    fn shortcuts(_cx: &App) -> Vec<Item> {
        Vec::new()
    }
}

/// Serialize a field the way `config.toml` spells it, enum renames included.
pub fn to_value<T: Serialize + ?Sized>(value: &T) -> toml_edit::Value {
    value
        .serialize(ValueSerializer::new())
        .unwrap_or_else(|err| {
            tracing::error!("config field does not serialize to TOML: {err}");
            toml_edit::Value::from("")
        })
}

/// Typed access to one field of `S`. Plain fn pointers, so a lens is `Copy`
/// and `'static` without captures.
pub struct Lens<S, T> {
    pub get: fn(&S) -> T,
    pub set: fn(&mut S, T),
    /// Put the struct default back, which for an `Option` is `None`, not
    /// the number the editor shows for it.
    pub reset: fn(&mut S),
    pub to_toml: fn(&S) -> toml_edit::Value,
}

impl<S, T> Clone for Lens<S, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S, T> Copy for Lens<S, T> {}

/// `lens!(field)` or `lens!(outer.inner)`; `lens!(field as f64)` for numeric
/// fields, which the editor handles as `f64` but writes with their own type;
/// `lens!(field or 1.0)` for an `Option` number that shows as `1.0` while
/// unset and goes back to unset on reset. Expands inside an `impl Editable`,
/// where `Self` is the struct.
macro_rules! lens {
    ($($field:ident).+ as f64) => {
        $crate::launcher::modules::config::schema::Lens {
            get: |s: &Self| s.$($field).+ as f64,
            set: |s: &mut Self, v: f64| s.$($field).+ = v as _,
            reset: |s: &mut Self| s.$($field).+ = Self::default().$($field).+,
            to_toml: |s: &Self| $crate::launcher::modules::config::schema::to_value(&s.$($field).+),
        }
    };
    ($($field:ident).+ or $unset:expr) => {
        $crate::launcher::modules::config::schema::Lens {
            get: |s: &Self| s.$($field).+.map_or($unset, |v| v as f64),
            set: |s: &mut Self, v: f64| s.$($field).+ = Some(v as _),
            reset: |s: &mut Self| s.$($field).+ = None,
            to_toml: |s: &Self| {
                $crate::launcher::modules::config::schema::to_value(
                    &s.$($field).+.map_or($unset, |v| v as f64),
                )
            },
        }
    };
    ($($field:ident).+) => {
        $crate::launcher::modules::config::schema::Lens {
            get: |s: &Self| s.$($field).+.clone(),
            set: |s: &mut Self, v| s.$($field).+ = v,
            reset: |s: &mut Self| s.$($field).+ = Self::default().$($field).+,
            to_toml: |s: &Self| $crate::launcher::modules::config::schema::to_value(&s.$($field).+),
        }
    };
}
pub(crate) use lens;

/// A number that lives in theme.toml's `[tokens]`, not in `config.toml`.
#[derive(Clone, Copy)]
pub struct ThemeToken {
    /// As theme.toml spells it.
    pub key: &'static str,
    pub slot: fn(&mut TokensPartial) -> &mut Option<f32>,
    /// The value in effect, an unset optional token's stand-in included.
    pub read: fn(&Tokens) -> f32,
    /// A size in grid units, shown in px.
    pub px: bool,
    /// Stored in whole grid units, as the bar lays itself out.
    pub whole: bool,
}

impl ThemeToken {
    fn shown(self, tokens: &Tokens) -> f64 {
        let scale = if self.px { tokens.grid.unit } else { 1. };
        f64::from((self.read)(tokens) * scale)
    }

    pub fn value(self) -> f64 {
        self.shown(&ui::tokens())
    }

    fn default_value(self) -> f64 {
        self.shown(&Tokens::default())
    }

    fn is_modified(self) -> bool {
        (self.slot)(&mut ui::tokens().fill()) != (self.slot)(&mut Tokens::default().fill())
    }

    /// `shown` as the token stores it, with `unit` px per grid unit.
    fn stored(self, shown: f64, unit: f64) -> f32 {
        let value = if self.px { shown / unit } else { shown };
        (if self.whole { value.round() } else { value }) as f32
    }

    /// Set each token, `None` to unset it, and save theme.toml once.
    pub fn write(edits: &[(ThemeToken, Option<f64>)], cx: &mut App) {
        let mut theme = cx.theme().clone();
        let unit = f64::from(theme.tokens().grid.unit);
        for (token, value) in edits {
            theme.set_token(token.slot, value.map(|v| token.stored(v, unit)));
        }
        apply_theme(theme, cx);
    }
}

/// `token!(size.launcher_width)` for a size, `token!(whole size.bar_thickness)`
/// for one in whole units, `token!(size.bar_padding or |t| ..)` for an
/// optional one with its stand-in, `token!(surface.bar as Bar)` for a
/// surface's opacity and `token!(raw text.base_size)` for a number shown as is.
macro_rules! token {
    (surface.$name:ident as $surface:ident) => {
        $crate::launcher::modules::config::schema::token!(@ surface.$name, false, false,
            |t: &ui::Tokens| t.surface.of(ui::Surface::$surface))
    };
    (raw $family:ident.$name:ident) => {
        $crate::launcher::modules::config::schema::token!(@ $family.$name, false, false,
            |t: &ui::Tokens| t.$family.$name)
    };
    ($family:ident.$name:ident or $unset:expr) => {
        $crate::launcher::modules::config::schema::token!(@ $family.$name, true, false,
            |t: &ui::Tokens| t.$family.$name.unwrap_or_else(|| ($unset)(t)))
    };
    (whole $family:ident.$name:ident) => {
        $crate::launcher::modules::config::schema::token!(@ $family.$name, true, true,
            |t: &ui::Tokens| t.$family.$name)
    };
    ($family:ident.$name:ident) => {
        $crate::launcher::modules::config::schema::token!(@ $family.$name, true, false,
            |t: &ui::Tokens| t.$family.$name)
    };
    (@ $family:ident.$name:ident, $px:expr, $whole:expr, $read:expr) => {
        $crate::launcher::modules::config::schema::ThemeToken {
            key: concat!("tokens.", stringify!($family), ".", stringify!($name)),
            slot: |p: &mut ui::TokensPartial| &mut p.$family.$name,
            read: $read,
            px: $px,
            whole: $whole,
        }
    };
}
pub(crate) use token;

/// What a free-text field holds, for validation and preview.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextHint {
    Plain,
    Path,
    Command,
    Strftime,
    /// A launcher prefix: short, no whitespace.
    Prefix,
}

impl TextHint {
    pub fn validate(self, text: &str) -> Result<(), String> {
        match self {
            TextHint::Prefix if text.is_empty() => Err("A prefix cannot be empty".into()),
            TextHint::Prefix if text.chars().any(char::is_whitespace) => {
                Err("A prefix cannot contain spaces".into())
            }
            TextHint::Strftime if text.is_empty() => Err("A format cannot be empty".into()),
            TextHint::Strftime
                if chrono::format::StrftimeItems::new(text)
                    .any(|item| matches!(item, chrono::format::Item::Error)) =>
            {
                Err("Not a valid strftime format".into())
            }
            _ => Ok(()),
        }
    }

    /// What the value would show, where that is not obvious from the text.
    pub fn preview(self, text: &str) -> Option<String> {
        match self {
            // chrono's `to_string()` panics on a bad specifier; `write!` returns `Err`.
            TextHint::Strftime => {
                let mut out = String::new();
                write!(out, "{}", chrono::Local::now().format(text)).ok()?;
                Some(out)
            }
            _ => None,
        }
    }
}

pub struct ChoiceOption<S> {
    pub label: &'static str,
    pub apply: Rc<dyn Fn(&mut S)>,
    pub value: toml_edit::Value,
}

/// Opens a page for a nested or custom field.
pub type Open<S> = Rc<dyn Fn(ConfigPath<S>, &mut App) -> Page>;

/// Applies a preset: the chosen option's index, with the section's path.
pub type Commit<S> = Rc<dyn Fn(&ConfigPath<S>, usize, &mut App)>;

/// Builds the row for a child with a single field, titled after its parent.
pub type Hoist<S> = Rc<dyn Fn(&Field<S>, &ConfigPath<S>, &App) -> Item>;

/// Every child field's primary action, for the parent row's menu.
pub type Quick<S> = Rc<dyn Fn(&ConfigPath<S>) -> Vec<Action>>;

/// A picture of what a field (or bundle) controls, drawn above its controls.
pub type Preview<S> = Rc<dyn Fn(&ConfigPath<S>, &App) -> AnyElement>;

pub type Rows<S> = Rc<dyn Fn(&ConfigPath<S>, &App) -> Vec<RelatedRow>>;

pub type Search<S> = Rc<dyn Fn(&ConfigPath<S>, &App) -> Vec<Item>>;

pub type HeroFn<S> = Rc<dyn Fn(&ConfigPath<S>, Option<usize>, &App) -> Hero>;

pub enum Editor<S> {
    Toggle(Lens<S, bool>),
    /// A top-level switch of theme.toml, off by default. `on` is its value
    /// when the field was built, so its page builds it on every render.
    ThemeSwitch {
        on: bool,
        set: fn(&mut Theme, bool),
    },
    Number {
        lens: Lens<S, f64>,
        min: f64,
        max: f64,
        step: f64,
        integer: bool,
        unit: Option<&'static str>,
        /// How the value reads; `None` is the number and its unit.
        format: Option<fn(f64) -> String>,
        /// Named values offered beside the free edit.
        presets: &'static [(&'static str, f64)],
    },
    Text {
        lens: Lens<S, String>,
        hint: TextHint,
    },
    Choice {
        current: Rc<dyn Fn(&S) -> usize>,
        options: Rc<[ChoiceOption<S>]>,
        /// A preset: choosing writes several keys (and maybe the theme)
        /// through this instead of one key through the field's lens.
        commit: Option<Commit<S>>,
    },
    /// its fields' actions in the menu, so one row edits the whole child.
    Nested {
        open: Open<S>,
        reset: Rc<dyn Fn(&mut S)>,
        rows: Rows<S>,
        quick: Quick<S>,
        search: Search<S>,
        summary: Rc<dyn Fn(&S) -> String>,
        modified: Rc<dyn Fn(&S) -> bool>,
        hoist: Option<Hoist<S>>,
        /// How many settings the child has; none means nothing to show.
        count: usize,
    },
    Custom {
        open: Open<S>,
    },
    /// Several fields of this same struct shown as one row: the form holds
    /// them all, the menu lists each one's action.
    Bundle(Rc<[Field<S>]>),
}

impl<S> Clone for Editor<S> {
    fn clone(&self) -> Self {
        match self {
            Editor::Toggle(lens) => Editor::Toggle(*lens),
            Editor::ThemeSwitch { on, set } => Editor::ThemeSwitch { on: *on, set: *set },
            Editor::Number {
                lens,
                min,
                max,
                step,
                integer,
                unit,
                format,
                presets,
            } => Editor::Number {
                lens: *lens,
                min: *min,
                max: *max,
                step: *step,
                integer: *integer,
                unit: *unit,
                format: *format,
                presets,
            },
            Editor::Text { lens, hint } => Editor::Text {
                lens: *lens,
                hint: *hint,
            },
            Editor::Choice {
                current,
                options,
                commit,
            } => Editor::Choice {
                current: current.clone(),
                options: options.clone(),
                commit: commit.clone(),
            },
            Editor::Nested {
                open,
                reset,
                rows,
                quick,
                search,
                summary,
                modified,
                hoist,
                count,
            } => Editor::Nested {
                open: open.clone(),
                reset: reset.clone(),
                rows: rows.clone(),
                quick: quick.clone(),
                search: search.clone(),
                summary: summary.clone(),
                modified: modified.clone(),
                hoist: hoist.clone(),
                count: *count,
            },
            Editor::Custom { open } => Editor::Custom { open: open.clone() },
            Editor::Bundle(fields) => Editor::Bundle(fields.clone()),
        }
    }
}

impl<S> Editor<S> {
    /// A nested child with nothing to edit; rows and forms skip it.
    pub fn is_empty(&self) -> bool {
        match self {
            Editor::Nested { count, .. } => *count == 0,
            Editor::Bundle(fields) => fields.is_empty(),
            _ => false,
        }
    }

    pub fn icon(&self) -> IconName {
        match self {
            Editor::Toggle(_) | Editor::ThemeSwitch { .. } => IconName::Check,
            Editor::Number { .. } => IconName::Hash,
            Editor::Text { .. } => IconName::Pencil,
            Editor::Choice { .. } => IconName::ListTree,
            Editor::Nested { .. } => IconName::ChevronRight,
            Editor::Custom { .. } => IconName::Layout,
            Editor::Bundle(_) => IconName::Layers,
        }
    }
}

/// Fields under one heading.
pub struct Group<S> {
    pub title: &'static str,
    pub fields: Vec<Field<S>>,
}

impl<S> Group<S> {
    pub fn new(title: &'static str, fields: Vec<Field<S>>) -> Self {
        Self { title, fields }
    }
}

/// `fields()` for a struct that defines `groups()`.
pub fn flatten<S>(groups: Vec<Group<S>>) -> Vec<Field<S>> {
    groups.into_iter().flat_map(|group| group.fields).collect()
}

pub struct Field<S> {
    /// The serde key, dotted for a field of a flat child struct.
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub icon: Option<IconName>,
    pub preview: Option<Preview<S>>,
    pub hero: Option<HeroFn<S>>,
    pub notes: Option<fn(usize) -> &'static str>,
    pub editor: Editor<S>,
    /// Set for a row that edits theme.toml; `key` is then the token's.
    pub token: Option<ThemeToken>,
}

impl<S> Clone for Field<S> {
    fn clone(&self) -> Self {
        Self {
            key: self.key,
            label: self.label,
            description: self.description,
            icon: self.icon,
            preview: self.preview.clone(),
            hero: self.hero.clone(),
            notes: self.notes,
            editor: self.editor.clone(),
            token: self.token,
        }
    }
}

impl<S: Editable> Field<S> {
    fn new(key: &'static str, label: &'static str, editor: Editor<S>) -> Self {
        Self {
            key,
            label,
            description: "",
            icon: None,
            preview: None,
            hero: None,
            notes: None,
            editor,
            token: None,
        }
    }

    /// A number backed by a theme token: px for a size, else 0 to 1.
    pub fn token(label: &'static str, token: ThemeToken) -> Self {
        let lens = Lens {
            get: |_| 0.,
            set: |_, _| {},
            reset: |_| {},
            to_toml: |_| toml_edit::Value::from(""),
        };
        let mut field = Self::number(token.key, label, lens);
        field.token = Some(token);
        // The token's own range and step, in px for a grid size.
        let name = token.key.trim_start_matches("tokens.");
        let scale = if token.px {
            f64::from(ui::tokens().grid.unit)
        } else {
            1.
        };
        let (lo, hi) = Tokens::range(name).unwrap_or_else(|| panic!("no token range for `{name}`"));
        let step = if token.whole { 1. } else { Tokens::step(name) };
        let field = field
            .range(f64::from(lo) * scale, f64::from(hi) * scale)
            .step(f64::from(step) * scale);
        if token.px { field.unit("px") } else { field }
    }

    pub fn toggle(key: &'static str, label: &'static str, lens: Lens<S, bool>) -> Self {
        Self::new(key, label, Editor::Toggle(lens))
    }

    pub fn theme_switch(
        key: &'static str,
        label: &'static str,
        on: bool,
        set: fn(&mut Theme, bool),
    ) -> Self {
        Self::new(key, label, Editor::ThemeSwitch { on, set })
    }

    /// A float; `.range()`, `.step()` and `.unit()` refine it.
    pub fn number(key: &'static str, label: &'static str, lens: Lens<S, f64>) -> Self {
        Self::new(
            key,
            label,
            Editor::Number {
                lens,
                min: 0.0,
                max: 100.0,
                step: 1.0,
                integer: false,
                unit: None,
                format: None,
                presets: &[],
            },
        )
    }

    pub fn integer(key: &'static str, label: &'static str, lens: Lens<S, f64>) -> Self {
        let mut field = Self::number(key, label, lens);
        if let Editor::Number { integer, .. } = &mut field.editor {
            *integer = true;
        }
        field
    }

    pub fn text(key: &'static str, label: &'static str, lens: Lens<S, String>) -> Self {
        Self::new(
            key,
            label,
            Editor::Text {
                lens,
                hint: TextHint::Plain,
            },
        )
    }

    /// One option per value in `all`, written with the enum's own serde
    /// spelling.
    pub fn choice<E>(
        key: &'static str,
        label: &'static str,
        lens: Lens<S, E>,
        all: impl IntoIterator<Item = E>,
    ) -> Self
    where
        E: Serialize + Clone + PartialEq + Into<&'static str> + 'static,
    {
        let all: Rc<[E]> = all.into_iter().collect();
        let options = all
            .iter()
            .map(|value| {
                let chosen = value.clone();
                ChoiceOption {
                    label: value.clone().into(),
                    apply: Rc::new(move |s: &mut S| (lens.set)(s, chosen.clone())),
                    value: to_value(value),
                }
            })
            .collect();
        let current = Rc::new(move |s: &S| {
            let value = (lens.get)(s);
            all.iter().position(|e| *e == value).unwrap_or(0)
        });
        Self::new(
            key,
            label,
            Editor::Choice {
                current,
                options,
                commit: None,
            },
        )
    }

    /// A choice between presets that each set several keys: `current` says
    /// which one the struct is in (out of range: none, shown as "Custom")
    /// and `commit` applies the chosen one. Rendered like a choice - buttons
    /// in the detail pane, Enter cycles.
    pub fn presets(
        key: &'static str,
        label: &'static str,
        labels: &[&'static str],
        current: impl Fn(&S) -> usize + 'static,
        commit: impl Fn(&ConfigPath<S>, usize, &mut App) + 'static,
    ) -> Self {
        let options = labels
            .iter()
            .map(|label| ChoiceOption {
                label,
                apply: Rc::new(|_: &mut S| {}),
                value: toml_edit::Value::from(*label),
            })
            .collect();
        Self::new(
            key,
            label,
            Editor::Choice {
                current: Rc::new(current),
                options,
                commit: Some(Rc::new(commit)),
            },
        )
    }

    /// Pick option `ix` of a choice: through the preset's `commit`, or by
    /// writing the field's own key.
    pub fn choose(&self, path: &ConfigPath<S>, ix: usize, cx: &mut App) {
        let Editor::Choice {
            options, commit, ..
        } = &self.editor
        else {
            return;
        };
        match commit {
            Some(commit) => commit(path, ix, cx),
            None => {
                let Some(option) = options.get(ix) else {
                    return;
                };
                let apply = option.apply.clone();
                path.write(self, |s| apply(s), cx);
            }
        }
    }

    /// A child struct with its own `Editable` impl.
    pub fn nested<C: Editable>(
        key: &'static str,
        label: &'static str,
        get: fn(&S) -> &C,
        get_mut: fn(&mut S) -> &mut C,
    ) -> Self {
        let child = move |path: &ConfigPath<S>| path.then(key, get, get_mut);
        let open: Open<S> =
            Rc::new(move |path: ConfigPath<S>, cx: &mut App| open_section(child(&path), cx));
        let reset = Rc::new(move |s: &mut S| *get_mut(s) = C::default());
        let rows: Rows<S> = Rc::new(move |path: &ConfigPath<S>, cx: &App| {
            let child = child(path);
            let section = child.read(cx);
            C::fields()
                .iter()
                .filter(|field| !field.editor.is_empty())
                .map(|field| child_row(&child, field, section))
                .collect()
        });
        let quick = Rc::new(move |path: &ConfigPath<S>| {
            let child = child(path);
            C::fields()
                .iter()
                .filter(|field| !field.editor.is_empty())
                .map(|field| primary_action(&child, field, true))
                .collect()
        });
        let search: Search<S> =
            Rc::new(move |path: &ConfigPath<S>, cx: &App| search_items(&child(path), cx));
        let summary = Rc::new(move |s: &S| summarize(&C::fields(), get(s)));
        let modified = Rc::new(move |s: &S| {
            let child = get(s);
            C::fields().iter().any(|field| field.is_modified(child))
        });
        let hoist: Option<Hoist<S>> = (C::fields().len() == 1).then(|| {
            Rc::new(move |parent: &Field<S>, path: &ConfigPath<S>, cx: &App| {
                hoisted_item::<C>(parent, &child(path), cx)
            }) as Hoist<S>
        });
        Self::new(
            key,
            label,
            Editor::Nested {
                open,
                reset,
                rows,
                quick,
                search,
                summary,
                modified,
                hoist,
                count: C::fields().len(),
            },
        )
    }

    /// Several fields of this struct behind one row. `key` only names the
    /// row; each field keeps its own key.
    pub fn bundle(key: &'static str, label: &'static str, fields: Vec<Field<S>>) -> Self {
        Self::new(key, label, Editor::Bundle(fields.into()))
    }

    /// A hand-written page for fields the generic editors cannot express.
    pub fn custom(
        key: &'static str,
        label: &'static str,
        open: impl Fn(ConfigPath<S>, &mut App) -> Page + 'static,
    ) -> Self {
        Self::new(
            key,
            label,
            Editor::Custom {
                open: Rc::new(open),
            },
        )
    }

    pub fn describe(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn preview(mut self, draw: impl Fn(&ConfigPath<S>, &App) -> AnyElement + 'static) -> Self {
        self.preview = Some(Rc::new(draw));
        self
    }

    pub fn notes(mut self, notes: fn(usize) -> &'static str) -> Self {
        self.notes = Some(notes);
        self
    }

    pub fn hero(
        mut self,
        hero: impl Fn(&ConfigPath<S>, Option<usize>, &App) -> Hero + 'static,
    ) -> Self {
        self.hero = Some(Rc::new(hero));
        self
    }

    pub fn range(mut self, lo: f64, hi: f64) -> Self {
        if let Editor::Number { min, max, .. } = &mut self.editor {
            *min = lo;
            *max = hi;
        }
        self
    }

    pub fn step(mut self, by: f64) -> Self {
        if let Editor::Number { step, .. } = &mut self.editor {
            *step = by;
        }
        self
    }

    pub fn unit(mut self, suffix: &'static str) -> Self {
        if let Editor::Number { unit, .. } = &mut self.editor {
            *unit = Some(suffix);
        }
        self
    }

    pub fn format(mut self, f: fn(f64) -> String) -> Self {
        if let Editor::Number { format, .. } = &mut self.editor {
            *format = Some(f);
        }
        self
    }

    /// Named values for a number, offered beside the free edit.
    pub fn named(mut self, values: &'static [(&'static str, f64)]) -> Self {
        if let Editor::Number { presets, .. } = &mut self.editor {
            *presets = values;
        }
        self
    }

    pub fn hint(mut self, value: TextHint) -> Self {
        if let Editor::Text { hint, .. } = &mut self.editor {
            *hint = value;
        }
        self
    }

    /// The field as TOML; `None` for nested and custom fields, which span
    /// several keys.
    pub fn current_value(&self, section: &S) -> Option<toml_edit::Value> {
        if self.token.is_some() {
            return None;
        }
        match &self.editor {
            Editor::Toggle(lens) => Some((lens.to_toml)(section)),
            Editor::Number { lens, .. } => Some((lens.to_toml)(section)),
            Editor::Text { lens, .. } => Some((lens.to_toml)(section)),
            Editor::Choice {
                current, options, ..
            } => options.get(current(section)).map(|o| o.value.clone()),
            Editor::ThemeSwitch { .. }
            | Editor::Nested { .. }
            | Editor::Custom { .. }
            | Editor::Bundle(_) => None,
        }
    }

    /// The value as the row shows it.
    pub fn display(&self, section: &S) -> String {
        match &self.editor {
            Editor::Toggle(lens) => on_off((lens.get)(section)).into(),
            Editor::ThemeSwitch { on, .. } => on_off(*on).into(),
            Editor::Number { .. } => self.number_text(self.number_value(section)),
            Editor::Text { lens, .. } => (lens.get)(section),
            Editor::Choice {
                current, options, ..
            } => options
                .get(current(section))
                .map_or_else(|| "Custom".to_string(), |o| o.label.to_string()),
            Editor::Nested { summary, .. } => summary(section),
            Editor::Custom { .. } => String::new(),
            Editor::Bundle(fields) => summarize(fields, section),
        }
    }

    /// The default as the row would show it.
    pub fn display_default(&self) -> String {
        match (&self.editor, self.token) {
            (Editor::Number { .. }, Some(token)) => self.number_text(token.default_value()),
            (Editor::ThemeSwitch { .. }, _) => on_off(false).into(),
            // A preset's stock is its first: the default struct may match none.
            (
                Editor::Choice {
                    options,
                    commit: Some(_),
                    ..
                },
                _,
            ) => options
                .first()
                .map_or_else(String::new, |o| o.label.to_string()),
            _ => self.display(&S::default()),
        }
    }

    /// A number field's value, its token's when it has one; 0 for any other field.
    pub fn number_value(&self, section: &S) -> f64 {
        match (self.token, &self.editor) {
            (Some(token), _) => token.value(),
            (None, Editor::Number { lens, .. }) => (lens.get)(section),
            _ => 0.,
        }
    }

    /// The text an Edit page starts from: a number as itself, without its
    /// unit or format, so the page parses it back.
    pub fn input_text(&self, section: &S) -> String {
        match &self.editor {
            Editor::Number { .. } => trim_float(self.number_value(section)),
            _ => self.display(section),
        }
    }

    /// One step up (`1.`) or down (`-1.`) from the value, on the step grid
    /// and in range.
    pub fn stepped(&self, section: &S, direction: f64) -> Option<f64> {
        let Editor::Number { min, max, step, .. } = &self.editor else {
            return None;
        };
        let value = self.number_value(section) + step * direction;
        Some(((value / step).round() * step).clamp(*min, *max))
    }

    /// Set a number field: its token in theme.toml, or its key.
    pub fn set_number(&self, path: &ConfigPath<S>, value: f64, cx: &mut App) {
        let Editor::Number { lens, .. } = &self.editor else {
            unreachable!("set_number on a field that is not a number: {}", self.key);
        };
        match self.token {
            Some(token) => ThemeToken::write(&[(token, Some(value))], cx),
            None => {
                let lens = *lens;
                path.write(self, |s| (lens.set)(s, value), cx);
            }
        }
    }

    /// `value` as this number field reads it.
    pub fn number_text(&self, value: f64) -> String {
        match &self.editor {
            Editor::Number {
                format: Some(format),
                ..
            } => format(value),
            Editor::Number { integer, unit, .. } => number_text(value, *integer, *unit),
            _ => trim_float(value),
        }
    }

    /// The files an edit of this row writes.
    pub fn files(&self) -> Vec<&'static str> {
        const BOTH: [&str; 2] = ["theme.toml", "config.toml"];
        match &self.editor {
            _ if self.token.is_some() => vec!["theme.toml"],
            Editor::ThemeSwitch { .. } => vec!["theme.toml"],
            // A preset (a profile) writes its tokens, then its config keys.
            Editor::Choice {
                commit: Some(_), ..
            } => BOTH.to_vec(),
            Editor::Bundle(fields) => BOTH
                .into_iter()
                .filter(|file| fields.iter().any(|f| f.files().contains(file)))
                .collect(),
            _ => vec!["config.toml"],
        }
    }

    /// Differs from the default. `toml_edit::Value` has no `PartialEq`, so the
    /// comparison goes through its text.
    pub fn is_modified(&self, section: &S) -> bool {
        if let Some(token) = self.token {
            return token.is_modified();
        }
        match &self.editor {
            Editor::ThemeSwitch { on, .. } => return *on,
            Editor::Nested { modified, .. } => return modified(section),
            Editor::Bundle(fields) => return fields.iter().any(|f| f.is_modified(section)),
            _ => {}
        }
        match (
            self.current_value(section),
            self.current_value(&S::default()),
        ) {
            (Some(now), Some(default)) => now.to_string() != default.to_string(),
            _ => false,
        }
    }

    /// Put the default back in memory; the store drops the key.
    pub fn reset(&self, section: &mut S) {
        match &self.editor {
            Editor::Toggle(lens) => (lens.reset)(section),
            Editor::Number { lens, .. } => (lens.reset)(section),
            Editor::Text { lens, .. } => (lens.reset)(section),
            Editor::Choice {
                current, options, ..
            } => {
                if let Some(option) = options.get(current(&S::default())) {
                    (option.apply)(section);
                }
            }
            Editor::Nested { reset, .. } => reset(section),
            Editor::ThemeSwitch { .. } | Editor::Custom { .. } => {}
            Editor::Bundle(fields) => fields.iter().for_each(|f| f.reset(section)),
        }
    }
}

/// The first few values of a child, for a nested row's subtitle; a child
/// made of children counts them instead.
fn summarize<C: Editable>(fields: &[Field<C>], child: &C) -> String {
    let values: Vec<String> = fields
        .iter()
        .filter(|field| {
            !matches!(
                field.editor,
                Editor::Nested { .. } | Editor::Custom { .. } | Editor::Bundle(_)
            )
        })
        .map(|field| field.display(child))
        .filter(|value| !value.is_empty())
        .take(4)
        .collect();
    if values.is_empty() {
        return format!("{} settings", fields.len());
    }
    values.join(" · ")
}

/// `C::page` if it has one, else the generic field list.
pub fn open_section<C: Editable>(path: ConfigPath<C>, cx: &mut App) -> Page {
    C::page(path.clone(), cx).unwrap_or_else(|| Page::new(cx.new(|cx| SectionPage::new(path, cx))))
}

type Get<S> = Rc<dyn Fn(&Config) -> &S>;
type GetMut<S> = Rc<dyn Fn(&mut Config) -> &mut S>;

/// Where a section lives: accessors from the root config, and its table in
/// `config.toml`.
pub struct ConfigPath<S> {
    keys: Rc<[&'static str]>,
    get: Get<S>,
    get_mut: GetMut<S>,
}

impl<S> Clone for ConfigPath<S> {
    fn clone(&self) -> Self {
        Self {
            keys: self.keys.clone(),
            get: self.get.clone(),
            get_mut: self.get_mut.clone(),
        }
    }
}

// Closures handed straight to `Rc::new` lose the `for<'a>` on the returned
// reference; a bound on a helper keeps it.
fn getter<S>(f: impl for<'a> Fn(&'a Config) -> &'a S + 'static) -> Get<S> {
    Rc::new(f)
}

fn getter_mut<S>(f: impl for<'a> Fn(&'a mut Config) -> &'a mut S + 'static) -> GetMut<S> {
    Rc::new(f)
}

impl ConfigPath<Config> {
    pub fn root() -> Self {
        Self {
            keys: Rc::from([]),
            get: getter(|config| config),
            get_mut: getter_mut(|config| config),
        }
    }
}

impl<S: 'static> ConfigPath<S> {
    pub fn then<C: 'static>(
        &self,
        key: &'static str,
        get: fn(&S) -> &C,
        get_mut: fn(&mut S) -> &mut C,
    ) -> ConfigPath<C> {
        let parent = self.get.clone();
        let parent_mut = self.get_mut.clone();
        ConfigPath {
            keys: self.keys.iter().copied().chain([key]).collect(),
            get: getter(move |config| get(parent(config))),
            get_mut: getter_mut(move |config| get_mut(parent_mut(config))),
        }
    }

    pub fn is_root(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn read<'a>(&self, cx: &'a App) -> &'a S {
        (self.get)(Config::global(cx))
    }

    /// Full key path of a field, dotted segments split.
    pub fn keys_for(&self, field_key: &'static str) -> Vec<&'static str> {
        self.keys
            .iter()
            .copied()
            .chain(field_key.split('.'))
            .collect()
    }

    pub fn key_string(&self, field_key: &'static str) -> String {
        self.keys_for(field_key).join(".")
    }

    /// The field's key in its file: a token's, or its dotted config path.
    pub fn field_key(&self, field: &Field<S>) -> String {
        field
            .token
            .map_or_else(|| self.key_string(field.key), |token| token.key.into())
    }

    /// Apply `set` to the section and record the field's new value.
    pub fn write(&self, field: &Field<S>, set: impl FnOnce(&mut S), cx: &mut App)
    where
        S: Editable,
    {
        let mut section = self.read(cx).clone();
        set(&mut section);
        let Some(value) = field.current_value(&section) else {
            tracing::warn!(
                "{} spans several keys and cannot be written as one",
                field.key
            );
            return;
        };
        self.set_raw(self.keys_for(field.key), value, section, cx);
    }

    pub fn reset(&self, field: &Field<S>, cx: &mut App)
    where
        S: Editable,
    {
        if let Editor::ThemeSwitch { set, .. } = field.editor {
            return write_switch(set, false, cx);
        }
        let mut section = self.read(cx).clone();
        field.reset(&mut section);
        let fields = match &field.editor {
            Editor::Bundle(fields) => fields.to_vec(),
            _ => vec![field.clone()],
        };
        let tokens: Vec<_> = fields
            .iter()
            .filter_map(|f| Some((f.token?, None)))
            .collect();
        if !tokens.is_empty() {
            ThemeToken::write(&tokens, cx);
        }
        for key in fields.iter().filter(|f| f.token.is_none()).map(|f| f.key) {
            let get_mut = self.get_mut.clone();
            let section = section.clone();
            store::apply(cx, Edit::Remove(self.keys_for(key)), move |config| {
                *get_mut(config) = section;
            });
        }
    }

    /// Replace the whole section in memory and record that `keys` should be
    /// dropped from the file, so its default applies again.
    pub fn remove_raw(&self, keys: Vec<&'static str>, section: S, cx: &mut App) {
        let get_mut = self.get_mut.clone();
        store::apply(cx, Edit::Remove(keys), move |config| {
            *get_mut(config) = section;
        });
    }

    /// Replace the whole section in memory and record one key's value.
    pub fn set_raw(
        &self,
        keys: Vec<&'static str>,
        value: toml_edit::Value,
        section: S,
        cx: &mut App,
    ) {
        let get_mut = self.get_mut.clone();
        store::apply(cx, Edit::Set(keys, value), move |config| {
            *get_mut(config) = section;
        });
    }
}

/// Set a [`Editor::ThemeSwitch`] and save theme.toml.
pub fn write_switch(set: fn(&mut Theme, bool), on: bool, cx: &mut App) {
    let mut theme = cx.theme().clone();
    set(&mut theme, on);
    apply_theme(theme, cx);
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn number_text(value: f64, integer: bool, unit: Option<&str>) -> String {
    let number = if integer {
        format!("{value:.0}")
    } else {
        trim_float(value)
    };
    match unit {
        Some(unit) => format!("{number} {unit}"),
        None => number,
    }
}

fn trim_float(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0');
    text.trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_display_without_trailing_zeros() {
        assert_eq!(trim_float(32.0), "32");
        assert_eq!(trim_float(0.5), "0.5");
        assert_eq!(trim_float(0.05), "0.05");
    }

    #[test]
    fn a_bad_strftime_format_is_rejected_without_panicking() {
        for bad in ["%Q", "%"] {
            assert!(TextHint::Strftime.validate(bad).is_err());
            assert_eq!(TextHint::Strftime.preview(bad), None);
        }
        assert!(TextHint::Strftime.validate("%H:%M").is_ok());
        assert!(TextHint::Strftime.preview("%H:%M").is_some());
    }

    #[test]
    fn paths_compose_keys() {
        let root = ConfigPath::root();
        let bar = root.then("bar", |c: &Config| &c.bar, |c: &mut Config| &mut c.bar);
        assert_eq!(bar.keys_for("size"), vec!["bar", "size"]);
        assert_eq!(bar.key_string("modules.clock"), "bar.modules.clock");
    }

    /// An optional number shows its stand-in while unset, is not "modified"
    /// then, and goes back to unset - not to the stand-in - on reset.
    #[test]
    fn an_optional_number_resets_to_unset() {
        use crate::bar::config::BarFloatingConfig;
        let gap = BarFloatingConfig::fields()
            .into_iter()
            .find(|field| field.key == "gap")
            .unwrap();
        let mut floating = BarFloatingConfig::default();
        assert!(!gap.is_modified(&floating));

        floating.gap = Some(5.0);
        assert!(gap.is_modified(&floating));
        assert_eq!(gap.display(&floating), "5 px");

        gap.reset(&mut floating);
        assert_eq!(floating.gap, None);
    }

    /// A token row reads the token, names its theme.toml key and never
    /// writes `config.toml`.
    #[test]
    fn a_token_row_reads_the_theme() {
        let size = Field::<Config>::token("Size", token!(whole size.bar_thickness));
        let tokens = Tokens::default();
        let shown = f64::from(tokens.size.bar_thickness * tokens.grid.unit);
        assert_eq!(
            size.display_default(),
            number_text(shown, false, Some("px"))
        );
        assert!(size.current_value(&Config::default()).is_none());
        assert_eq!(
            ConfigPath::root().field_key(&size),
            "tokens.size.bar_thickness"
        );
        let opacity = token!(surface.bar as Bar);
        assert_eq!(opacity.default_value(), f64::from(tokens.surface.opacity));
        // 37 px is not a whole unit: the bar would render 36 and the row show 37.
        assert_eq!(token!(whole size.bar_thickness).stored(37., 4.), 9.);
        assert_eq!(token!(size.launcher_width).stored(37., 4.), 9.25);
        assert_eq!(opacity.stored(0.35, 4.), 0.35);
    }

    #[test]
    fn a_nested_row_summarizes_and_tracks_its_child() {
        let bar = Config::fields()
            .into_iter()
            .find(|field| field.key == "bar")
            .unwrap();
        let mut config = Config::default();
        assert!(!bar.is_modified(&config));
        assert!(!bar.display(&config).is_empty());
        config.bar.floating.gap = Some(1.0);
        assert!(bar.is_modified(&config));
    }
}
