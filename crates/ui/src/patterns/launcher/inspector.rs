use crate::patterns::surface::well;
use crate::theme::{border_width, dimension};
use gpui::{AnyElement, App, Div, IntoElement, Pixels, SharedString, Window, div, prelude::*};

use super::{GRID_COLUMNS, Hero, IndexRow, Lead, Meta, pane_width, row_height};
use crate::traits::UsizeHandler;
use crate::{
    ActiveTheme, Chip, Color, Icon, IconName, IconSize, Label, LabelCommon, Level, LevelDot,
    SectionLabel, Spacing, StyledExt, TextRole, motion,
};

fn gap() -> Pixels {
    dimension(|s| s.inspector_gap)
}

#[derive(Clone)]
pub struct Fact {
    pub label: SharedString,
    pub value: SharedString,
    pub dot: Option<Level>,
}

impl Fact {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            dot: None,
        }
    }

    pub fn dot(mut self, level: Level) -> Self {
        self.dot = Some(level);
        self
    }
}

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

#[derive(Clone)]
pub struct Inspector<A = ()> {
    pub hero: Option<Hero>,
    pub title: SharedString,
    pub tag: Option<(SharedString, Level)>,
    pub subtitle: Option<SharedString>,
    pub facts: Vec<Fact>,
    pub related: Vec<Related<A>>,
    widgets: bool,
    columns: usize,
    /// The width of the launcher window.
    width: Pixels,
}

impl<A> Inspector<A> {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            hero: None,
            title: title.into(),
            tag: None,
            subtitle: None,
            facts: Vec::new(),
            related: Vec::new(),
            widgets: false,
            columns: GRID_COLUMNS,
            width: dimension(|s| s.launcher_width),
        }
    }

    pub fn hero(mut self, hero: Hero) -> Self {
        self.hero = Some(hero);
        self
    }

    pub fn tag(mut self, tag: impl Into<SharedString>, level: Level) -> Self {
        self.tag = Some((tag.into(), level));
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
        self.related.push(related);
        self
    }

    /// Whether the widget row takes a part of its height.
    pub fn under_widgets(mut self, widgets: bool) -> Self {
        self.widgets = widgets;
        self
    }

    /// The cells in a row of the index beside it, as in [`super::LauncherFrame::columns`],
    /// and the width of the window that both share.
    pub fn beside(mut self, columns: usize, width: Pixels) -> Self {
        self.columns = columns;
        self.width = width;
        self
    }

    fn facts_per_row(&self) -> usize {
        let room = self.width
            - pane_width(self.columns)
            - (border_width() + Spacing::XXXLarge.pixels()) * 2.;
        let gap = Spacing::XLarge.pixels();
        (((room + gap) / (dimension(|s| s.inspector_fact_width) + gap)) as usize).max(1)
    }

    fn below_title(&self) -> f32 {
        let hero = if self.hero.is_some() {
            (dimension(|s| s.launcher_hero_height) + gap()).as_f32()
        } else {
            0.
        };
        let mut title = TextRole::Heading.line_pixels();
        if self.subtitle.is_some() {
            title += Spacing::XSmall.pixels() + TextRole::Body.line_pixels();
        }
        // The launcher less its query and act rows, the inspector's padding and
        // four borders: the rows already hold their rules, but four keeps the old 584 px.
        let room = dimension(|s| s.launcher_height)
            - dimension(|s| s.launcher_query_height)
            - dimension(|s| s.launcher_act_height)
            - border_width() * 4.
            - Spacing::XLarge.pixels() * 2.
            - if self.widgets {
                dimension(|s| s.launcher_widgets_height)
            } else {
                Pixels::ZERO
            };
        ((room - title).as_f32() - hero).max(0.)
    }

    /// Height left under the facts: 4 facts leave room for 3 related rows.
    fn below_facts(&self) -> f32 {
        let rows = self.facts.len().div_ceil(self.facts_per_row()) as f32;
        let facts = if rows > 0. {
            let top = gap() + Spacing::Large.pixels() + border_width();
            let row = dimension(|s| s.control_small);
            (top + row * rows + Spacing::XSmall.pixels() * (rows - 1.)).as_f32()
        } else {
            0.
        };
        self.below_title() - facts
    }

    /// How many rows of each related list fit under the facts.
    fn related_shown(&self) -> Vec<usize> {
        let label = (gap() + dimension(|s| s.control_medium)).as_f32();
        let row = row_height().as_f32();
        let mut left = self.below_facts();
        self.related
            .iter()
            .map(|related| {
                let room = ((left - label) / row).floor().max(0.) as usize;
                let shown = related.rows.len().min(room);
                if shown > 0 {
                    left -= label + row * shown as f32;
                }
                shown
            })
            .collect()
    }
}

#[derive(Clone)]
pub struct MenuEntry {
    pub section: Option<SharedString>,
    pub icon: Option<IconName>,
    pub title: SharedString,
    pub keys: Option<SharedString>,
    pub destructive: bool,
}

pub struct MenuView {
    /// The filter's text field, drawn inside the filter box.
    pub filter: AnyElement,
    pub entries: Vec<MenuEntry>,
    pub selected: usize,
    pub on_click: Option<UsizeHandler>,
}

pub fn render_inspector<A>(
    inspector: &Inspector<A>,
    menu: Option<MenuView>,
    on_related: Option<UsizeHandler>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let colors = *cx.theme().colors();
    let title = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(Spacing::XSmall.pixels())
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(Spacing::Medium.pixels())
                .child(
                    div().min_w_0().child(
                        Label::new(inspector.title.clone())
                            .size(TextRole::Heading)
                            .truncate(),
                    ),
                )
                .children(
                    inspector
                        .tag
                        .clone()
                        .map(|(tag, level)| Chip::new(tag).level(level)),
                ),
        )
        .children(inspector.subtitle.clone().map(|subtitle| {
            Label::new(subtitle)
                .size(TextRole::Body)
                .color(Color::Muted)
                .truncate()
        }));

    let mut column = div()
        .size_full()
        .flex()
        .flex_col()
        .gap(gap())
        .px(Spacing::XXXLarge.pixels())
        .py(Spacing::XLarge.pixels())
        .overflow_hidden()
        .children(inspector.hero.as_ref().map(|hero| hero.render(window, cx)))
        .child(title);

    if let Some(menu) = menu {
        return column
            .child(render_menu(
                menu,
                inspector.below_title() - gap().as_f32(),
                cx,
            ))
            .into_any_element();
    }

    if !inspector.facts.is_empty() {
        let alone = inspector.facts_per_row() == 1;
        column = column.child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_x(Spacing::XLarge.pixels())
                .gap_y(Spacing::XSmall.pixels())
                .pt(Spacing::Large.pixels())
                .border_t(border_width())
                .border_color(colors.border)
                .children(
                    inspector
                        .facts
                        .iter()
                        .map(|fact| render_fact(fact).when(alone, |fact| fact.w_full())),
                ),
        );
    }

    let mut offset = 0;
    for (related, shown) in inspector.related.iter().zip(inspector.related_shown()) {
        let first = offset;
        offset += related.rows.len();
        if shown == 0 {
            continue;
        }
        let count = related
            .count
            .clone()
            .unwrap_or_else(|| related.rows.len().to_string().into());
        let rows = related
            .rows
            .iter()
            .take(shown)
            .enumerate()
            .map(|(ix, row)| {
                let ix = first + ix;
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

fn render_fact(fact: &Fact) -> Div {
    div()
        .w(dimension(|s| s.inspector_fact_width))
        .h(dimension(|s| s.control_small))
        .flex()
        .items_center()
        .gap(Spacing::Medium.pixels())
        .child(
            div()
                .w(dimension(|s| s.inspector_fact_label))
                .flex_none()
                .child(
                    Label::new(fact.label.clone())
                        .size(TextRole::Tag)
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
                .gap(Spacing::XSmall.pixels())
                .children(fact.dot.map(LevelDot))
                .child(
                    div().min_w_0().child(
                        Label::new(fact.value.clone())
                            .size(TextRole::DataMd)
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
    let header = dimension(|s| s.control_medium).as_f32();
    let row = row_height().as_f32();
    let height = |line: &Line| match line {
        Line::Header(..) => header,
        Line::Row(_) => row,
    };
    // Less the filter box and the gap under it.
    let room = room - (dimension(|s| s.control_large) + Spacing::Medium.pixels()).as_f32();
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
                    .when(entry.destructive, |row| row.level(Level::Error))
                    .when_some(on_click, |row, handler| {
                        row.on_click(move |_, window, cx| handler(ix, window, cx))
                    })
                    .into_any_element()
            }
        })
        .collect::<Vec<_>>();

    let menu = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(Spacing::Medium.pixels())
        .child(
            div()
                .w_full()
                .h(dimension(|s| s.control_large))
                .flex_none()
                .flex()
                .items_center()
                .gap(Spacing::Medium.pixels())
                .px(Spacing::Large.pixels())
                .map(|search| well(search, cx))
                .border(border_width())
                .border_color(colors.border)
                .child(
                    Icon::new(IconName::GlyphRing)
                        .size(IconSize::XSmall)
                        .color(Color::Placeholder),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_role(TextRole::Body)
                        .child(menu.filter),
                ),
        )
        .child(div().w_full().flex().flex_col().children(rows));
    motion::enter(menu, "launcher-menu", motion::Enter::Fade).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_field_shows_all_six_profiles() {
        let row = || RelatedRow::<()>::new("Earthy");
        let inspector = Inspector::<()>::new("Profile")
            .hero(Hero::custom(|_, _| div().into_any_element()))
            .subtitle("The token profile the theme starts from.")
            .facts((0..5).map(|ix| Fact::new(format!("Fact {ix}"), "value")))
            .related(Related::new("Profiles").rows((0..6).map(|_| row())));
        assert_eq!(inspector.related_shown(), vec![6]);
    }

    #[test]
    fn a_wide_index_leaves_one_fact_in_a_row() {
        let inspector =
            Inspector::<()>::new("field.png").facts((0..4).map(|_| Fact::new("a", "b")));
        let two_rows = inspector.below_title() - inspector.below_facts();
        let window = dimension(|s| s.launcher_width);
        assert_eq!(inspector.clone().beside(2, window * 0.6).facts_per_row(), 1);
        let wide = inspector.beside(4, window);
        assert_eq!(wide.facts_per_row(), 1);
        assert!(wide.below_title() - wide.below_facts() > two_rows);
    }

    #[test]
    fn the_widget_row_leaves_room_for_fewer_related_rows() {
        let inspector = Inspector::<()>::new("Ghostty")
            .hero(Hero::custom(|_, _| div().into_any_element()))
            .related(Related::new("Windows").rows((0..20).map(|_| RelatedRow::new("Window"))));
        let above = inspector.clone().below_title();
        let under = inspector.under_widgets(true);
        assert_eq!(
            gpui::px(above - under.below_title()),
            dimension(|s| s.launcher_widgets_height)
        );
    }
}
