use gpui::Context;
use ui::{Color, IconName};

use super::schema::{ConfigPath, Editable, Editor, Field};
use super::section_page::{file_actions, file_facts, pending_rows, watch_revision};
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{Content, Hero, Inspector, Item, Lead, List, Meta, Section};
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
            let mut inspector = Inspector::new(option.label)
                .fact("Key", key.clone())
                .fact("Option", option.label)
                .fact("Current", if is_current { "yes" } else { "no" })
                .facts(file_facts(&field.files()));
            let note = self
                .field
                .notes
                .map_or(self.field.description, |notes| notes(ix));
            if !note.is_empty() {
                inspector = inspector.subtitle(note);
            }
            if let Some(pending) = pending_rows() {
                inspector = inspector.related(pending);
            }
            match &self.field.hero {
                Some(hero) => inspector = inspector.hero(hero(&self.path, Some(ix), cx)),
                None => {
                    if let Some(preview) = self.field.preview.clone() {
                        let path = self.path.clone();
                        inspector = inspector.hero(Hero::custom(move |_, cx| preview(&path, cx)));
                    }
                }
            }
            let mut item = Item::new(option.label, option.label)
                .icon(if is_current {
                    Lead::Glyph(IconName::GlyphCircle, Some(Color::Accent))
                } else {
                    Lead::glyph(IconName::GlyphRing)
                })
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
            if is_current {
                item = item.meta(Meta::text("current").accent());
            }
            item
        });
        list.section(Section::new("Options").items(items))
    }
}
