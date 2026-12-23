//! Arrange the bar: the three slots as sections, each widget a row that can
//! move, change slot or go; a trailing row per slot adds one.

use gpui::{App, AppContext, Context};
use ui::{IconName, Level};

use super::schema::{ConfigPath, to_value};
use super::section_page::{file_actions, setting_facts, watch_revision};
use crate::bar::config::{BarConfig, BarItem};
use crate::bar::modules::{self as widgets, BarWidgetMeta};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Inspector, Item, List, Meta, Related, RelatedRow, Section,
};
use crate::launcher::page::{LauncherPage, Page};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Start,
    Center,
    End,
}

impl Slot {
    const ALL: [Slot; 3] = [Slot::Start, Slot::Center, Slot::End];

    fn key(self) -> &'static str {
        match self {
            Slot::Start => "start",
            Slot::Center => "center",
            Slot::End => "end",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Slot::Start => "Start",
            Slot::Center => "Center",
            Slot::End => "End",
        }
    }

    fn items(self, bar: &BarConfig) -> &Vec<BarItem> {
        match self {
            Slot::Start => &bar.start,
            Slot::Center => &bar.center,
            Slot::End => &bar.end,
        }
    }

    fn items_mut(self, bar: &mut BarConfig) -> &mut Vec<BarItem> {
        match self {
            Slot::Start => &mut bar.start,
            Slot::Center => &mut bar.center,
            Slot::End => &mut bar.end,
        }
    }
}

pub struct LayoutPage {
    path: ConfigPath<BarConfig>,
}

impl LayoutPage {
    pub fn open(path: ConfigPath<BarConfig>, cx: &mut App) -> Page {
        Page::new(cx.new(|cx| {
            watch_revision(cx);
            Self { path }
        }))
    }
}

/// Change one or more slots and record each as its own key.
fn edit_slots(
    path: &ConfigPath<BarConfig>,
    slots: &[Slot],
    change: impl FnOnce(&mut BarConfig),
    cx: &mut App,
) {
    let mut bar = path.read(cx).clone();
    change(&mut bar);
    for slot in slots {
        let value = to_value(slot.items(&bar));
        path.set_raw(path.keys_for(slot.key()), value, bar.clone(), cx);
    }
}

fn item_label(item: &BarItem) -> String {
    item.names()
        .iter()
        .map(|name| {
            widgets::find(name)
                .map(|widget| widget.meta.label.to_string())
                .unwrap_or_else(|| name.clone())
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// By name, not by place, so the selection goes with a widget that moves. The
/// count tells two equal widgets apart.
fn row_id(slot: Slot, items: &[BarItem], ix: usize) -> String {
    let names = items[ix].names();
    let before = items[..ix].iter().filter(|item| item.names() == names);
    format!("{}:{}:{}", slot.key(), names.join("+"), before.count())
}

fn item_icon(item: &BarItem) -> IconName {
    match item {
        BarItem::Widget(name) => widgets::find(name)
            .map(|widget| widget.meta.icon)
            .unwrap_or(IconName::Hash),
        BarItem::Group(_) => IconName::Layers,
    }
}

impl LayoutPage {
    fn inspector(&self, title: String, slot: Slot, ix: Option<usize>, cx: &App) -> Inspector {
        let bar = self.path.read(cx);
        let items = slot.items(bar);
        let inspector = Inspector::new(title)
            .subtitle(format!(
                "Start {} · Center {} · End {} · {} bar",
                bar.start.len(),
                bar.center.len(),
                bar.end.len(),
                bar.style
            ))
            .fact("Slot", slot.label())
            .fact(
                "Position",
                ix.map_or_else(
                    || "new".into(),
                    |ix| format!("{} of {}", ix + 1, items.len()),
                ),
            )
            .related(
                Related::new(slot.label()).rows(items.iter().enumerate().map(|(other, item)| {
                    RelatedRow::new(item_label(item))
                        .lead(item_icon(item))
                        .meta(Meta::chosen(Some(other) == ix, "selected"))
                })),
            );
        setting_facts(
            inspector,
            self.path.key_string(slot.key()),
            [],
            &["config.toml"],
        )
    }

    fn widget_row(&self, slot: Slot, ix: usize, item: &BarItem, len: usize, cx: &App) -> Item {
        let path = self.path.clone();
        let unknown = item
            .names()
            .iter()
            .any(|name| widgets::find(name).is_none());
        let mut row = Item::new(
            row_id(slot, slot.items(self.path.read(cx)), ix),
            item_label(item),
        )
        .icon(item_icon(item));
        row = match item {
            BarItem::Group(_) => row.subtitle("bubble group"),
            BarItem::Widget(name) => row.subtitle(name.clone()),
        };
        if unknown {
            row = row.meta(Meta::text("unknown").dot(Level::Warning));
        }

        let mut panel = ActionPanel::new();
        if ix > 0 {
            let path = path.clone();
            panel = panel.action(
                Action::new("Move up", move |_, cx| {
                    edit_slots(
                        &path,
                        &[slot],
                        |bar| slot.items_mut(bar).swap(ix, ix - 1),
                        cx,
                    );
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
                    edit_slots(
                        &path,
                        &[slot],
                        |bar| slot.items_mut(bar).swap(ix, ix + 1),
                        cx,
                    );
                    Outcome::Stay
                })
                .icon(IconName::ArrowDown)
                .shortcut("alt-down")
                .repeats(),
            );
        }
        let moves = Slot::ALL.into_iter().filter(|s| *s != slot).map(|target| {
            let path = path.clone();
            Action::new(
                format!("Move to {}", target.label().to_lowercase()),
                move |_, cx| {
                    edit_slots(
                        &path,
                        &[slot, target],
                        |bar| {
                            let item = slot.items_mut(bar).remove(ix);
                            target.items_mut(bar).push(item);
                        },
                        cx,
                    );
                    Outcome::Stay
                },
            )
        });
        panel = panel.section("Move to", moves);
        if let BarItem::Group(_) = item {
            let path = path.clone();
            panel = panel.action(
                Action::new("Ungroup", move |_, cx| {
                    edit_slots(
                        &path,
                        &[slot],
                        |bar| {
                            let items = slot.items_mut(bar);
                            if let BarItem::Group(names) = items.remove(ix) {
                                for (offset, name) in names.into_iter().enumerate() {
                                    items.insert(ix + offset, BarItem::Widget(name));
                                }
                            }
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
                    |bar| {
                        slot.items_mut(bar).remove(ix);
                    },
                    cx,
                );
                Outcome::Stay
            })
            .icon(IconName::Trash)
            .shortcut("ctrl-x")
            .destructive(),
        );
        row.actions(file_actions(panel)).inspector(self.inspector(
            item_label(item),
            slot,
            Some(ix),
            cx,
        ))
    }

    fn add_row(&self, slot: Slot, cx: &App) -> Item {
        let path = self.path.clone();
        Item::new(format!("{}:add", slot.key()), "Add widget…")
            .icon(IconName::Plus)
            .subtitle(format!(
                "Append to the {} slot",
                slot.label().to_lowercase()
            ))
            .actions(file_actions(
                ActionPanel::new().action(
                    Action::new("Choose a widget", move |_, cx| {
                        Outcome::push(cx.new(|cx| AddWidgetPage::new(path.clone(), slot, cx)))
                    })
                    .icon(IconName::ChevronRight),
                ),
            ))
            .inspector(self.inspector("Add widget".into(), slot, None, cx))
    }
}

impl LauncherPage for LayoutPage {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let bar = self.path.read(cx).clone();
        let sections = Slot::ALL.into_iter().map(|slot| {
            let items = slot.items(&bar);
            let rows = items
                .iter()
                .enumerate()
                .map(|(ix, item)| self.widget_row(slot, ix, item, items.len(), cx))
                .chain([self.add_row(slot, cx)]);
            Section::new(slot.label()).items(rows)
        });
        let mut list = List::new()
            .filtering(false)
            .title("Bar layout")
            .placeholder("Alt+Up/Down moves, Ctrl+X removes")
            .unit("widget")
            .actions(file_actions(ActionPanel::new()));
        for section in sections {
            list = list.section(section);
        }
        list
    }
}

/// Pick a widget to append to one slot.
pub struct AddWidgetPage {
    path: ConfigPath<BarConfig>,
    slot: Slot,
}

impl AddWidgetPage {
    fn new(path: ConfigPath<BarConfig>, slot: Slot, cx: &mut Context<Self>) -> Self {
        watch_revision(cx);
        Self { path, slot }
    }
}

impl LauncherPage for AddWidgetPage {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let bar = self.path.read(cx);
        let placed: Vec<&BarWidgetMeta> = Slot::ALL
            .iter()
            .flat_map(|slot| slot.items(bar).iter())
            .flat_map(|item| item.names().iter())
            .filter_map(|name| widgets::find(name).map(|widget| &widget.meta))
            .collect();
        let slot = self.slot;
        let items = widgets::widgets().map(|kind| {
            let path = self.path.clone();
            let mut item = Item::new(kind.name, kind.label)
                .subtitle(kind.description)
                .icon(kind.icon)
                .keywords(kind.name)
                .actions(file_actions(ActionPanel::new().action(Action::new(
                    "Add",
                    move |_, cx| {
                        edit_slots(
                            &path,
                            &[slot],
                            |bar| slot.items_mut(bar).push(BarItem::Widget(kind.name.into())),
                            cx,
                        );
                        Outcome::Pop
                    },
                ))));
            if placed.contains(&kind) {
                item = item.meta(Meta::text("placed"));
            }
            item
        });
        List::new()
            .title(format!("Add to {}", slot.label().to_lowercase()))
            .placeholder("Search widgets…")
            .unit("widget")
            .empty(EmptyView::new("No such widget"))
            .actions(file_actions(ActionPanel::new()))
            .section(Section::new("Widgets").items(items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_goes_with_a_widget_that_moves() {
        let mut items = ["Clock", "Mpris", "Clock"].map(|name| BarItem::Widget(name.into()));
        let ids = |items: &[BarItem]| [0, 1, 2].map(|ix| row_id(Slot::Start, items, ix));
        let [clock, mpris, other] = ids(&items);
        assert_ne!(clock, other);
        items.swap(0, 1);
        assert_eq!(ids(&items), [mpris, clock, other]);
    }
}
