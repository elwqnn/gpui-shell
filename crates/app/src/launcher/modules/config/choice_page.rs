use gpui::Context;
use ui::format;

use super::schema::{ConfigPath, Editable, Editor, Field};
use super::section_page::{field_hero, file_actions, setting_facts, watch_revision};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{Content, Fact, Inspector, Item, List, Section};
use crate::launcher::page::LauncherPage;

pub struct ChoicePage<S: Editable> {
    path: ConfigPath<S>,
    field: Field<S>,
}

impl<S: Editable> ChoicePage<S> {
    pub fn new(path: ConfigPath<S>, field: Field<S>, cx: &mut Context<Self>) -> Self {
        watch_revision(cx);
        Self { path, field }
    }
}

impl<S: Editable> LauncherPage for ChoicePage<S> {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let list = List::new()
            .title(self.field.label)
            .placeholder("Filter options…")
            .unit("option")
            .actions(file_actions(ActionPanel::new()));
        let Editor::Choice {
            current, options, ..
        } = &self.field.editor
        else {
            return list;
        };
        let selected = current(self.path.read(cx));
        let key = self.path.key_string(self.field.key);
        let items = options.iter().enumerate().map(|(ix, option)| {
            let path = self.path.clone();
            let field = self.field.clone();
            let is_current = ix == selected;
            let mut inspector = setting_facts(
                Inspector::new(option.label),
                key.clone(),
                [
                    Fact::new("Option", option.label),
                    Fact::new("Current", format::yes_no(is_current)),
                ],
                &field.files(),
            );
            let note = self
                .field
                .notes
                .map_or(self.field.description, |notes| notes(ix));
            if !note.is_empty() {
                inspector = inspector.subtitle(note);
            }
            if let Some(hero) = field_hero(&self.path, &self.field, Some(ix), cx) {
                inspector = inspector.hero(hero);
            }
            let mut item = Item::new(option.label, option.label)
                .option(is_current)
                .inspector(inspector)
                .actions(file_actions(ActionPanel::new().action(Action::new(
                    "Select",
                    move |_, cx| {
                        field.choose(&path, ix, cx);
                        Outcome::Pop
                    },
                ))));
            if let Some(notes) = self.field.notes {
                item = item.subtitle(notes(ix));
            }
            item
        });
        list.section(Section::new("Options").items(items))
    }
}
