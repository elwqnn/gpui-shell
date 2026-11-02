//! The inspector: one struct every module fills for its selected item, and
//! the one renderer for it.

use gpui::{AnyElement, App, IntoElement, SharedString, Window, div, prelude::*, px};

use super::{Hero, IndexRow, Lead, Meta, RowHandler};
use crate::{
    ActiveTheme, Chip, ChipStyle, Color, Icon, IconName, IconSize, Indicator, Label, LabelCommon,
    SectionLabel, StyledExt, TextRole, radius_px,
};

/// The inspector's content height: 476 less its 18 px padding.
const ROOM: f32 = 440.;
const GAP: f32 = 16.;
const HERO: f32 = 144.;

#[derive(Clone)]
pub struct Fact {
    pub label: SharedString,
    pub value: SharedString,
    pub dot: Option<Color>,
}

impl Fact {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            dot: None,
        }
    }

    pub fn dot(mut self, color: Color) -> Self {
        self.dot = Some(color);
        self
    }
}

/// A line of the related list. `action` is what a click runs; the launcher
/// maps it, the renderer only reports the row.
#[derive(Clone)]
pub struct RelatedRow<A> {
    pub lead: Lead,
    pub title: SharedString,
    pub detail: Option<SharedString>,
    pub meta: Meta,
    pub action: Option<A>,
}

impl<A> RelatedRow<A> {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            lead: Lead::None,
            title: title.into(),
            detail: None,
            meta: Meta::default(),
            action: None,
        }
    }

    pub fn lead(mut self, lead: impl Into<Lead>) -> Self {
        self.lead = lead.into();
        self
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta = meta;
        self
    }

    pub fn action(mut self, action: A) -> Self {
        self.action = Some(action);
        self
    }
}

#[derive(Clone)]
pub struct Related<A> {
    pub title: SharedString,
    pub count: Option<SharedString>,
    pub rows: Vec<RelatedRow<A>>,
}

impl<A> Related<A> {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            count: None,
            rows: Vec::new(),
        }
    }

    /// In place of the row count.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    pub fn row(mut self, row: RelatedRow<A>) -> Self {
        self.rows.push(row);
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = RelatedRow<A>>) -> Self {
        self.rows.extend(rows);
        self
    }
}

/// Hero, title with a tag, subtitle, facts, then related items or actions.
#[derive(Clone)]
pub struct Inspector<A = ()> {
    pub hero: Option<Hero>,
    pub title: SharedString,
    pub tag: Option<(SharedString, ChipStyle)>,
    pub subtitle: Option<SharedString>,
    pub facts: Vec<Fact>,
    pub related: Option<Related<A>>,
}

impl<A> Inspector<A> {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            hero: None,
            title: title.into(),
            tag: None,
            subtitle: None,
            facts: Vec::new(),
            related: None,
        }
    }

    pub fn hero(mut self, hero: Hero) -> Self {
        self.hero = Some(hero);
        self
    }

    pub fn tag(mut self, tag: impl Into<SharedString>, style: ChipStyle) -> Self {
        self.tag = Some((tag.into(), style));
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn fact(mut self, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.facts.push(Fact::new(label, value));
        self
    }

    pub fn facts(mut self, facts: impl IntoIterator<Item = Fact>) -> Self {
        self.facts.extend(facts);
        self
    }

    pub fn related(mut self, related: Related<A>) -> Self {
        self.related = Some(related);
        self
    }

    /// Height left under the title, the gap above it included.
    fn below_title(&self) -> f32 {
        let hero = if self.hero.is_some() { HERO + GAP } else { 0. };
        let title = if self.subtitle.is_some() { 46. } else { 24. };
        ROOM - hero - title
    }

    /// How many related rows fit under the facts: 4 facts leave room for 3.
    fn related_room(&self) -> usize {
        let rows = self.facts.len().div_ceil(2) as f32;
        let facts = if rows > 0. {
            GAP + 13. + rows * 24. + (rows - 1.) * 4.
        } else {
            0.
        };
        let left = self.below_title() - facts - GAP - 28.;
        (left / 36.).floor().max(0.) as usize
    }
}

/// One row of the action menu.
#[derive(Clone)]
pub struct MenuEntry {
    pub section: Option<SharedString>,
    pub icon: Option<IconName>,
    pub title: SharedString,
    pub keys: Option<SharedString>,
}

/// The action menu, drawn in place of the facts and related items.
pub struct MenuView {
    pub filter: SharedString,
    pub entries: Vec<MenuEntry>,
    pub selected: usize,
    pub on_click: Option<RowHandler>,
}

pub fn render_inspector<A>(
    inspector: &Inspector<A>,
    menu: Option<MenuView>,
    on_related: Option<RowHandler>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let colors = *cx.theme().colors();
    let title = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div().min_w_0().child(
                        Label::new(inspector.title.clone())
                            .role(TextRole::Heading)
                            .truncate(),
                    ),
                )
                .children(
                    inspector
                        .tag
                        .clone()
                        .map(|(tag, style)| Chip::new(tag).style(style)),
                ),
        )
        .children(inspector.subtitle.clone().map(|subtitle| {
            Label::new(subtitle)
                .role(TextRole::Body)
                .color(Color::Muted)
                .truncate()
        }));

    let mut column = div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(GAP))
        .pl(px(24.))
        .pr(px(23.))
        .py(px(18.))
        .overflow_hidden()
        .children(inspector.hero.as_ref().map(|hero| hero.render(window, cx)))
        .child(title);

    if let Some(menu) = menu {
        return column
            .child(render_menu(menu, inspector.below_title() - GAP, cx))
            .into_any_element();
    }

    if !inspector.facts.is_empty() {
        column = column.child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_x(px(16.))
                .gap_y(px(4.))
                .pt(px(12.))
                .border_t_1()
                .border_color(colors.border)
                .children(inspector.facts.iter().map(render_fact)),
        );
    }

    if let Some(related) = &inspector.related
        && !related.rows.is_empty()
    {
        let count = related
            .count
            .clone()
            .unwrap_or_else(|| related.rows.len().to_string().into());
        let rows = related
            .rows
            .iter()
            .take(inspector.related_room())
            .enumerate()
            .map(|(ix, row)| {
                let on_related = on_related.clone();
                IndexRow::new(("inspector-related", ix), row.title.clone())
                    .lead(row.lead.clone())
                    .detail(row.detail.clone())
                    .meta(row.meta.clone())
                    .flush()
                    .when_some(on_related, |row, handler| {
                        row.on_click(move |_, window, cx| handler(ix, window, cx))
                    })
            });
        column = column.child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    SectionLabel::new(related.title.clone())
                        .count(count)
                        .flush(),
                )
                .children(rows),
        );
    }
    column.into_any_element()
}

fn render_fact(fact: &Fact) -> impl IntoElement {
    div()
        .w(px(248.))
        .h(px(24.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            div().w(px(92.)).flex_none().child(
                Label::new(fact.label.clone())
                    .role(TextRole::Tag)
                    .color(Color::Muted)
                    .truncate(),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .children(fact.dot.map(|dot| Indicator::dot().color(dot)))
                .child(
                    div().min_w_0().child(
                        Label::new(fact.value.clone())
                            .role(TextRole::DataMd)
                            .truncate(),
                    ),
                ),
        )
}

enum Line {
    Header(SharedString, usize),
    Row(usize),
}

fn render_menu(menu: MenuView, room: f32, cx: &App) -> AnyElement {
    let colors = cx.theme().colors();
    let mut lines = Vec::new();
    let mut last: Option<Option<SharedString>> = None;
    for (ix, entry) in menu.entries.iter().enumerate() {
        if last.as_ref() != Some(&entry.section) {
            if let Some(section) = &entry.section {
                let count = menu.entries[ix..]
                    .iter()
                    .take_while(|e| e.section.as_ref() == Some(section))
                    .count();
                lines.push(Line::Header(section.clone(), count));
            }
            last = Some(entry.section.clone());
        }
        lines.push(Line::Row(ix));
    }
    let height = |line: &Line| match line {
        Line::Header(..) => 28.,
        Line::Row(_) => 36.,
    };
    let room = room - 40.;
    let selected = lines
        .iter()
        .position(|line| matches!(line, Line::Row(ix) if *ix == menu.selected))
        .unwrap_or(0);
    let mut start = 0;
    while start < selected && lines[start..=selected].iter().map(height).sum::<f32>() > room {
        start += 1;
    }
    let mut used = 0.;
    let visible = lines[start..].iter().take_while(|line| {
        used += height(line);
        used <= room
    });

    let filter_empty = menu.filter.is_empty();
    let filter: SharedString = if filter_empty {
        "Search actions…".into()
    } else {
        menu.filter.clone()
    };
    let rows = visible
        .map(|line| match line {
            Line::Header(title, count) => SectionLabel::new(title.clone())
                .count(count.to_string())
                .into_any_element(),
            Line::Row(ix) => {
                let ix = *ix;
                let entry = &menu.entries[ix];
                let on_click = menu.on_click.clone();
                IndexRow::new(("launcher-action", ix), entry.title.clone())
                    .lead(entry.icon.map(Lead::from).unwrap_or_default())
                    .meta(entry.keys.clone().map(Meta::text).unwrap_or_default())
                    .selected(ix == menu.selected)
                    .when_some(on_click, |row, handler| {
                        row.on_click(move |_, window, cx| handler(ix, window, cx))
                    })
                    .into_any_element()
            }
        })
        .collect::<Vec<_>>();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .w_full()
                .h(px(32.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(10.))
                .rounded(radius_px(8.))
                .bg(colors.background)
                .border_1()
                .border_color(colors.border)
                .child(
                    Icon::new(IconName::GlyphRing)
                        .size(IconSize::design(12.))
                        .color(Color::Placeholder),
                )
                .child(
                    div()
                        .text_role(TextRole::Body)
                        .text_color(if filter_empty {
                            colors.text_placeholder
                        } else {
                            colors.text
                        })
                        .child(filter),
                ),
        )
        .child(div().w_full().flex().flex_col().children(rows))
        .into_any_element()
}
