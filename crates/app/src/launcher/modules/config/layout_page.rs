//! Arrange the bar or the cards of the launcher: each slot is a section, each
//! item a row that can move, change slot or go; a trailing row per slot adds
//! one.

use gpui::{App, AppContext, Context, SharedString};
use serde::Serialize;
use ui::patterns::WIDGET_CARDS;
use ui::{IconName, Level};

use super::schema::{ConfigPath, Editable, to_value};
use super::section_page::{file_actions, setting_facts, watch_revision};
use crate::bar::config::{BarConfig, BarItem};
use crate::bar::modules::{self as widgets, BarWidgetMeta};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::cards::{EXTENSIONS, REGISTRY};
use crate::launcher::config::CardsConfig;
use crate::launcher::content::{
    Content, EmptyView, Inspector, Item, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::modules::extension;
use crate::launcher::page::{LauncherPage, Page};

/// One list of a section.
pub struct Slot<S: Arranged> {
    key: &'static str,
    label: &'static str,
    /// Where "Append to" puts a new item.
    place: &'static str,
    items: fn(&S) -> &Vec<S::Item>,
    items_mut: fn(&mut S) -> &mut Vec<S::Item>,
}

/// Something that a slot can hold.
#[derive(Clone, PartialEq)]
pub struct Choice {
    name: SharedString,
    label: SharedString,
    description: SharedString,
    icon: IconName,
}

/// A config section made of lists of names.
pub trait Arranged: Editable {
    type Item: Clone + Serialize + 'static;

    const TITLE: &'static str;
    const UNIT: &'static str;
    const CHOICES: &'static str;
    const SLOTS: &'static [Slot<Self>];
    /// The most items of a slot.
    const MAX: usize = usize::MAX;
    /// Whether a second copy of an item shows.
    const REPEATS: bool = true;

    fn summary(&self) -> String;

    fn names(item: &Self::Item) -> &[String];

    fn item(name: String) -> Self::Item;

    /// Everything that a slot can hold, in display order.
    fn choices(cx: &App) -> Vec<Choice>;

    fn find(name: &str, cx: &App) -> Option<Choice> {
        Self::choices(cx).into_iter().find(|c| c.name == name)
    }

    /// The items of a group, `None` for a single item.
    fn ungroup(_item: &Self::Item) -> Option<Vec<Self::Item>> {
        None
    }
}

impl From<&BarWidgetMeta> for Choice {
    fn from(meta: &BarWidgetMeta) -> Self {
        Self {
            name: meta.name.into(),
            label: meta.label.into(),
            description: meta.description.into(),
            icon: meta.icon,
        }
    }
}

impl Arranged for BarConfig {
    type Item = BarItem;

    const TITLE: &'static str = "Bar layout";
    const UNIT: &'static str = "widget";
    const CHOICES: &'static str = "Widgets";
    const SLOTS: &'static [Slot<Self>] = &[
        Slot {
            key: "start",
            label: "Start",
            place: "the start slot",
            items: |bar| &bar.start,
            items_mut: |bar| &mut bar.start,
        },
        Slot {
            key: "center",
            label: "Center",
            place: "the center slot",
            items: |bar| &bar.center,
            items_mut: |bar| &mut bar.center,
        },
        Slot {
            key: "end",
            label: "End",
            place: "the end slot",
            items: |bar| &bar.end,
            items_mut: |bar| &mut bar.end,
        },
    ];

    fn summary(&self) -> String {
        format!(
            "Start {} · Center {} · End {} · {} bar",
            self.start.len(),
            self.center.len(),
            self.end.len(),
            self.style
        )
    }

    fn names(item: &BarItem) -> &[String] {
        item.names()
    }

    fn item(name: String) -> BarItem {
        BarItem::Widget(name)
    }

    fn choices(_cx: &App) -> Vec<Choice> {
        widgets::widgets().map(Choice::from).collect()
    }

    // An alias of a widget is good too.
    fn find(name: &str, _cx: &App) -> Option<Choice> {
        widgets::find(name).map(|widget| Choice::from(&widget.meta))
    }

    fn ungroup(item: &BarItem) -> Option<Vec<BarItem>> {
        match item {
            BarItem::Widget(_) => None,
            BarItem::Group(names) => Some(names.iter().cloned().map(BarItem::Widget).collect()),
        }
    }
}

impl Arranged for CardsConfig {
    type Item = String;

    const TITLE: &'static str = "Cards";
    const UNIT: &'static str = "card";
    const CHOICES: &'static str = "Cards";
    const SLOTS: &'static [Slot<Self>] = &[Slot {
        key: "show",
        label: "Row",
        place: "the row",
        items: |cards| &cards.show,
        items_mut: |cards| &mut cards.show,
    }];
    const MAX: usize = WIDGET_CARDS;
    const REPEATS: bool = false;

    fn summary(&self) -> String {
        format!("{} of {} cards", self.show.len(), Self::MAX)
    }

    fn names(item: &String) -> &[String] {
        std::slice::from_ref(item)
    }

    fn item(name: String) -> String {
        name
    }

    fn choices(cx: &App) -> Vec<Choice> {
        let builtin = REGISTRY.iter().map(|kind| Choice {
            name: kind.meta.id.into(),
            label: kind.meta.name.into(),
            description: kind.meta.description.into(),
            icon: kind.meta.icon,
        });
        let rest = Choice {
            name: EXTENSIONS.into(),
            label: "Extensions".into(),
            description: "Each card of an extension that the row does not name".into(),
            icon: IconName::Layers,
        };
        let extensions = extension::widgets(cx)
            .into_iter()
            .map(|(widget, name)| Choice {
                name: format!("{}{}", extension::ID, widget.id).into(),
                label: name,
                description: "The card of an extension".into(),
                icon: IconName::Layers,
            });
        builtin.chain([rest]).chain(extensions).collect()
    }
}

pub struct LayoutPage<S: Arranged> {
    path: ConfigPath<S>,
}

impl<S: Arranged> LayoutPage<S> {
    pub fn open(path: ConfigPath<S>, cx: &mut App) -> Page {
        Page::new(cx.new(|cx| {
            watch_revision(cx);
            Self { path }
        }))
    }
}

/// Change one or more slots and record each as its own key.
fn edit_slots<S: Arranged>(
    path: &ConfigPath<S>,
    slots: &[&'static Slot<S>],
    change: impl FnOnce(&mut S),
    cx: &mut App,
) {
    let mut section = path.read(cx).clone();
    change(&mut section);
    for slot in slots {
        let value = to_value((slot.items)(&section));
        path.set_raw(path.keys_for(slot.key), value, section.clone(), cx);
    }
}

fn item_label<S: Arranged>(item: &S::Item, cx: &App) -> String {
    S::names(item)
        .iter()
        .map(|name| S::find(name, cx).map_or_else(|| name.clone(), |c| c.label.to_string()))
        .collect::<Vec<_>>()
        .join(" + ")
}

/// By name, not by place, so the selection goes with an item that moves. The
/// count tells two equal items apart.
fn row_id<S: Arranged>(slot: &Slot<S>, items: &[S::Item], ix: usize) -> String {
    let names = S::names(&items[ix]);
    let before = items[..ix].iter().filter(|item| S::names(item) == names);
    format!("{}:{}:{}", slot.key, names.join("+"), before.count())
}

fn item_icon<S: Arranged>(item: &S::Item, cx: &App) -> IconName {
    match S::names(item) {
        [name] if S::ungroup(item).is_none() => {
            S::find(name, cx).map_or(IconName::Hash, |choice| choice.icon)
        }
        _ => IconName::Layers,
    }
}

impl<S: Arranged> LayoutPage<S> {
    fn inspector(
        &self,
        title: String,
        slot: &'static Slot<S>,
        ix: Option<usize>,
        cx: &App,
    ) -> Inspector {
        let section = self.path.read(cx);
        let items = (slot.items)(section);
        let inspector = Inspector::new(title)
            .subtitle(section.summary())
            .fact("Slot", slot.label)
            .fact(
                "Position",
                ix.map_or_else(
                    || "new".into(),
                    |ix| format!("{} of {}", ix + 1, items.len()),
                ),
            )
            .related(Related::new(slot.label).rows(items.iter().enumerate().map(
                |(other, item)| {
                    RelatedRow::new(item_label::<S>(item, cx))
                        .lead(item_icon::<S>(item, cx))
                        .meta(Meta::chosen(Some(other) == ix, "selected"))
                },
            )));
        setting_facts(
            inspector,
            self.path.key_string(slot.key),
            [],
            &["config.toml"],
        )
    }

    fn item_row(
        &self,
        slot: &'static Slot<S>,
        ix: usize,
        item: &S::Item,
        len: usize,
        cx: &App,
    ) -> Item {
        let path = self.path.clone();
        let names = S::names(item);
        let unknown = names.iter().any(|name| S::find(name, cx).is_none());
        let group = S::ungroup(item);
        let label = item_label::<S>(item, cx);
        let id = row_id(slot, (slot.items)(self.path.read(cx)), ix);
        let mut row = Item::new(id, label.clone())
            .icon(item_icon::<S>(item, cx))
            .subtitle(match group {
                Some(_) => "bubble group".into(),
                None => names.concat(),
            });
        if unknown {
            row = row.meta(Meta::text("unknown").dot(Level::Warning));
        }

        let mut panel = ActionPanel::new();
        if ix > 0 {
            let path = path.clone();
            panel = panel.action(
                Action::new("Move up", move |_, cx| {
                    edit_slots(&path, &[slot], |s| (slot.items_mut)(s).swap(ix, ix - 1), cx);
                    Outcome::Stay
                })
                .icon(IconName::ArrowUp)
                .shortcut("alt-up")
                .repeats(),
            );
        }
        if ix + 1 < len {
            let path = path.clone();
            panel = panel.action(
                Action::new("Move down", move |_, cx| {
                    edit_slots(&path, &[slot], |s| (slot.items_mut)(s).swap(ix, ix + 1), cx);
                    Outcome::Stay
                })
                .icon(IconName::ArrowDown)
                .shortcut("alt-down")
                .repeats(),
            );
        }
        let others = S::SLOTS.iter().filter(|other| other.key != slot.key);
        let moves = others.map(|target| {
            let path = path.clone();
            Action::new(
                format!("Move to {}", target.label.to_lowercase()),
                move |_, cx| {
                    edit_slots(
                        &path,
                        &[slot, target],
                        |s| {
                            let item = (slot.items_mut)(s).remove(ix);
                            (target.items_mut)(s).push(item);
                        },
                        cx,
                    );
                    Outcome::Stay
                },
            )
        });
        if S::SLOTS.len() > 1 {
            panel = panel.section("Move to", moves);
        }
        if let Some(items) = group {
            let path = path.clone();
            panel = panel.action(
                Action::new("Ungroup", move |_, cx| {
                    edit_slots(
                        &path,
                        &[slot],
                        |s| {
                            (slot.items_mut)(s).splice(ix..=ix, items.clone());
                        },
                        cx,
                    );
                    Outcome::Stay
                })
                .icon(IconName::Layers),
            );
        }
        panel = panel.action(
            Action::new("Remove", move |_, cx| {
                edit_slots(
                    &path,
                    &[slot],
                    |s| {
                        (slot.items_mut)(s).remove(ix);
                    },
                    cx,
                );
                Outcome::Stay
            })
            .icon(IconName::Trash)
            .shortcut("ctrl-x")
            .destructive(),
        );
        row.actions(file_actions(panel))
            .inspector(self.inspector(label, slot, Some(ix), cx))
    }

    fn add_row(&self, slot: &'static Slot<S>, cx: &App) -> Item {
        let path = self.path.clone();
        Item::new(format!("{}:add", slot.key), format!("Add {}…", S::UNIT))
            .icon(IconName::Plus)
            .subtitle(format!("Append to {}", slot.place))
            .actions(file_actions(
                ActionPanel::new().action(
                    Action::new(format!("Choose a {}", S::UNIT), move |_, cx| {
                        Outcome::push(cx.new(|cx| AddPage::new(path.clone(), slot, cx)))
                    })
                    .icon(IconName::ChevronRight),
                ),
            ))
            .inspector(self.inspector(format!("Add {}", S::UNIT), slot, None, cx))
    }
}

impl<S: Arranged> LauncherPage for LayoutPage<S> {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let section = self.path.read(cx).clone();
        let sections = S::SLOTS.iter().map(|slot| {
            let items = (slot.items)(&section);
            let add = (items.len() < S::MAX).then(|| self.add_row(slot, cx));
            let rows = items
                .iter()
                .enumerate()
                .map(|(ix, item)| self.item_row(slot, ix, item, items.len(), cx))
                .chain(add);
            Section::new(slot.label).items(rows)
        });
        let mut list = List::new()
            .filtering(false)
            .title(S::TITLE)
            .placeholder("Alt+Up/Down moves, Ctrl+X removes")
            .unit(S::UNIT)
            .actions(file_actions(ActionPanel::new()));
        for section in sections {
            list = list.section(section);
        }
        list
    }
}

/// Pick an item to append to one slot.
pub struct AddPage<S: Arranged> {
    path: ConfigPath<S>,
    slot: &'static Slot<S>,
}

impl<S: Arranged> AddPage<S> {
    fn new(path: ConfigPath<S>, slot: &'static Slot<S>, cx: &mut Context<Self>) -> Self {
        watch_revision(cx);
        Self { path, slot }
    }
}

impl<S: Arranged> LauncherPage for AddPage<S> {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let section = self.path.read(cx);
        let placed: Vec<Choice> = S::SLOTS
            .iter()
            .flat_map(|slot| (slot.items)(section))
            .flat_map(S::names)
            .filter_map(|name| S::find(name, cx))
            .collect();
        let slot = self.slot;
        let choices = S::choices(cx).into_iter();
        let choices = choices.map(|choice| (placed.contains(&choice), choice));
        let offered = choices.filter(|(placed, _)| S::REPEATS || !placed);
        let items = offered.map(|(placed, choice)| {
            let path = self.path.clone();
            let name = choice.name.clone();
            let add = Action::new("Add", move |_, cx| {
                let item = S::item(name.to_string());
                edit_slots(&path, &[slot], |s| (slot.items_mut)(s).push(item), cx);
                Outcome::Pop
            });
            let mut item = Item::new(choice.name.clone(), choice.label)
                .subtitle(choice.description)
                .icon(choice.icon)
                .keywords(choice.name)
                .actions(file_actions(ActionPanel::new().action(add)));
            if placed {
                item = item.meta(Meta::text("placed"));
            }
            item
        });
        List::new()
            .title(format!("Add to {}", slot.label.to_lowercase()))
            .placeholder(format!("Search {}s…", S::UNIT))
            .unit(S::UNIT)
            .empty(EmptyView::new(format!("No such {}", S::UNIT)))
            .actions(file_actions(ActionPanel::new()))
            .section(Section::new(S::CHOICES).items(items))
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::config::Config;

    #[test]
    fn the_selection_goes_with_a_widget_that_moves() {
        let mut items = ["Clock", "Mpris", "Clock"].map(|name| BarItem::Widget(name.into()));
        let ids = |items: &[BarItem]| [0, 1, 2].map(|ix| row_id(&BarConfig::SLOTS[0], items, ix));
        let [clock, mpris, other] = ids(&items);
        assert_ne!(clock, other);
        items.swap(0, 1);
        assert_eq!(ids(&items), [mpris, clock, other]);
    }

    #[gpui::test]
    fn the_page_of_the_cards_fills_a_row_of_four(cx: &mut TestAppContext) {
        fn rows(content: Content) -> Vec<(String, Item)> {
            let items = content.sections[0].items.iter().cloned();
            items.map(|item| (item.id.to_string(), item)).collect()
        }
        let (_, _, cx) = crate::launcher::tests::open(cx);
        cx.update(|window, cx| {
            let set = |show: &[&str], cx: &mut App| {
                let show = show.iter().map(|name| name.to_string());
                cx.global_mut::<Config>().launcher.cards.show = show.collect();
            };
            let path = || {
                let launcher = ConfigPath::root().then(
                    "launcher",
                    |config: &Config| &config.launcher,
                    |config: &mut Config| &mut config.launcher,
                );
                launcher.then("cards", |c| &c.cards, |c| &mut c.cards)
            };
            let row = cx.new(|_| LayoutPage { path: path() });
            let add = cx.new(|cx| AddPage::new(path(), &CardsConfig::SLOTS[0], cx));
            let rows_of_row = |cx: &mut App| rows(row.update(cx, |page, cx| page.content("", cx)));

            set(&["clock", "gone", "battery"], cx);
            let ids = |rows: &[(String, Item)]| -> Vec<String> {
                rows.iter().map(|(id, _)| id.clone()).collect()
            };
            assert_eq!(
                ids(&rows_of_row(cx)),
                ["show:clock:0", "show:gone:0", "show:battery:0", "show:add"]
            );

            let choices = rows(add.update(cx, |page, cx| page.content("", cx)));
            let cards = REGISTRY.iter().map(|kind| kind.meta.id);
            let others = cards.filter(|id| !["clock", "battery"].contains(id));
            let others: Vec<_> = others.chain([EXTENSIONS]).collect();
            assert_eq!(ids(&choices), others, "a card shows one time");
            let (_, network) = choices.iter().find(|(id, _)| id == "network").unwrap();
            network.actions.iter().next().unwrap().run(window, cx);
            let full = rows_of_row(cx);
            assert_eq!(full.len(), WIDGET_CARDS, "no row to add a fifth card");
            assert_eq!(full[3].0, "show:network:0");

            let (_, last) = &full[3];
            let titles: Vec<_> = last.actions.iter().map(|a| a.title.to_string()).collect();
            assert_eq!(titles[..2], ["Move up", "Remove"]);
            last.actions.iter().next().unwrap().run(window, cx);
            assert_eq!(
                Config::global(cx).launcher.cards.show,
                ["clock", "gone", "network", "battery"]
            );
        });
    }
}
