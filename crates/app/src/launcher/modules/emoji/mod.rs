use emojis::{Emoji, Group, SkinTone};
use gpui::{
    App, AppContext, ClipboardItem, Context, IntoElement, ParentElement, SharedString, Styled, div,
};
use services::{Latest, LocalSlot, clipboard};
use ui::{IconName, StyledExt, TextRole};

use crate::config::State;
use crate::launcher::action::{Action, ActionPanel, Outcome};
use crate::launcher::content::{
    Content, EmptyView, Fact, Hero, Inspector, Item, Lead, List, Section, action_rows,
};
use crate::launcher::modules::clipboard::{Typed, type_into};
use crate::launcher::modules::config::schema::Field;
use crate::launcher::opened_over;
use crate::launcher::page::{Descriptor, LauncherPage, Module, Page};
use crate::state::AppState;
use crate::task::spawn_latest;

pub struct EmojiModule;

impl Module for EmojiModule {
    const DESCRIPTOR: Descriptor = Descriptor {
        id: "emoji",
        name: "Emoji",
        icon: IconName::GlyphArch,
        description: "Find an emoji by its name or its shortcode",
        prefix: ";emoji",
        aliases: &[],
        fallback: false,
        search: None,
        build: |_, cx| Page::new(cx.new(|_| EmojiModule)),
        preview: None,
        keys: |c| c.emoji.get(),
        settings: |d| Field::nested(d.id, d.name, |c| &c.emoji, |c| &mut c.emoji),
    };
}

impl LauncherPage for EmojiModule {
    fn content(&mut self, _query: &str, cx: &mut Context<Self>) -> Content {
        let recent = State::emojis(cx).iter().filter_map(|used| {
            let emoji = emojis::get(used)?;
            Some(item(format!("recent {used}"), emoji))
        });
        let list = List::new()
            .placeholder("Search emoji…")
            .unit("emoji")
            .by_name()
            .empty(EmptyView::new("No matching emoji"))
            .section(Section::new("Recent").items(recent));
        Group::iter().fold(list, |list, group| {
            let items = group.emojis().map(|emoji| item(emoji.as_str(), emoji));
            list.section(Section::new(group_name(group)).items(items))
        })
    }
}

fn item(id: impl Into<SharedString>, emoji: &'static Emoji) -> Item {
    let actions = actions(emoji);
    Item::new(id, emoji.name())
        .keywords(shortcodes(emoji))
        .icon(picture(emoji, TextRole::Lead))
        .inspect({
            let actions = actions.clone();
            move |_| inspector(emoji, &actions)
        })
        .actions(actions)
}

/// Only the default tone has shortcodes.
fn shortcodes(emoji: &Emoji) -> String {
    let default = emoji.with_skin_tone(SkinTone::Default).unwrap_or(emoji);
    default.shortcodes().collect::<Vec<_>>().join(" ")
}

fn picture(emoji: &'static Emoji, role: TextRole) -> Lead {
    Lead::picture(move |_, _| {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_role(role)
            .child(emoji.as_str())
            .into_any_element()
    })
}

fn inspector(emoji: &'static Emoji, actions: &ActionPanel) -> Inspector {
    let shortcodes = shortcodes(emoji);
    let facts = [
        ("Group", group_name(emoji.group())),
        ("Shortcodes", &shortcodes),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(label, value)| Fact::new(label, value.to_string()));
    Inspector::new(emoji.name())
        .hero(Hero::App(picture(emoji, TextRole::Display)))
        .facts(facts)
        .related(action_rows(actions))
}

fn actions(emoji: &'static Emoji) -> ActionPanel {
    let panel = ActionPanel::new()
        .action(type_action(emoji))
        .action(copy_action(emoji));
    match emoji.skin_tones() {
        Some(tones) => panel.section(
            "Skin Tone",
            tones
                .filter(|tone| *tone != emoji)
                .map(|tone| type_action(tone).title(format!("{tone} {}", tone_name(tone)))),
        ),
        None => panel,
    }
}

/// Type it into the window under the launcher, else copy it and say why.
fn type_action(emoji: &'static Emoji) -> Action {
    Action::new("Type", move |_, cx| {
        State::record_emoji(emoji.as_str(), cx);
        let Some(target) = opened_over(cx).cloned() else {
            copy_instead(emoji, "No window was in focus".into(), cx);
            return Outcome::Close;
        };
        let typing = type_into(target, &["-"], emoji.as_bytes().to_vec(), cx);
        spawn_latest(cx, &Latest::new(), typing, move |typed, cx| match typed {
            Typed::Done => {}
            Typed::NotFocused => copy_instead(emoji, "The window lost the focus".into(), cx),
            Typed::Failed(reason) => copy_instead(emoji, reason, cx),
        });
        Outcome::Close
    })
    .icon(IconName::Keyboard)
}

/// Not `write_to_clipboard`: Wayland wants a focused window of the shell for it.
fn copy_instead(emoji: &'static Emoji, reason: String, cx: &mut App) {
    let copy = tokio::spawn(clipboard::copy_text(emoji.as_str()));
    spawn_latest(cx, &Latest::new(), copy, move |copied, cx| {
        let (summary, body) = match copied.unwrap_or_else(|err| Err(err.into())) {
            Ok(()) => ("Copied, but not typed", reason),
            Err(err) => ("Not typed and not copied", format!("{reason}; {err:#}")),
        };
        AppState::notification(cx).post_local(LocalSlot::ActionFailed, summary.into(), body);
    });
}

fn copy_action(emoji: &'static Emoji) -> Action {
    Action::new("Copy to Clipboard", move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(emoji.to_string()));
        State::record_emoji(emoji.as_str(), cx);
        Outcome::Close
    })
    .icon(IconName::Copy)
}

/// "medium-light, dark" of "handshake: medium-light skin tone, dark skin tone".
fn tone_name(emoji: &Emoji) -> String {
    let tones: Vec<_> = emoji
        .name()
        .split([':', ','])
        .filter_map(|part| part.trim().strip_suffix(" skin tone"))
        .collect();
    match tones.is_empty() {
        true => "default".into(),
        false => tones.join(", "),
    }
}

fn group_name(group: Group) -> &'static str {
    match group {
        Group::SmileysAndEmotion => "Smileys and Emotion",
        Group::PeopleAndBody => "People and Body",
        Group::AnimalsAndNature => "Animals and Nature",
        Group::FoodAndDrink => "Food and Drink",
        Group::TravelAndPlaces => "Travel and Places",
        Group::Activities => "Activities",
        Group::Objects => "Objects",
        Group::Symbols => "Symbols",
        Group::Flags => "Flags",
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::launcher::matcher::Ranker;

    #[gpui::test]
    fn a_name_or_a_shortcode_finds_the_emoji_first(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(State::default()));
        let page = cx.new(|_| EmojiModule);
        let list = page.update(cx, |page, cx| page.content("", cx));
        let mut ranker = Ranker::default();
        ranker.by_name = list.by_name;
        for (query, found) in [
            ("thumbs up", "👍"),
            ("+1", "👍"),
            ("raised hands", "🙌"),
            ("fire", "🔥"),
            ("car", "🚗"),
            ("key", "🔑"),
        ] {
            let ranked = ranker.rank_sections(query, &list.sections, list.filtering, false);
            let (section, rows) = &ranked[0];
            let first = &list.sections[*section].items[rows[0].index];
            assert_eq!(first.id, found, "{query}");
        }
    }

    #[test]
    fn an_emoji_offers_its_other_skin_tones() {
        let titles = |emoji: &str| -> Vec<String> {
            let panel = actions(emojis::get(emoji).expect("an emoji"));
            panel.iter().map(|a| a.title.to_string()).collect()
        };
        assert_eq!(
            titles("👍🏽"),
            [
                "Type",
                "Copy to Clipboard",
                "👍 default",
                "👍🏻 light",
                "👍🏼 medium-light",
                "👍🏾 medium-dark",
                "👍🏿 dark"
            ]
        );
        assert_eq!(titles("🔥"), ["Type", "Copy to Clipboard"]);
        assert_eq!(
            shortcodes(emojis::get("👍🏽").expect("an emoji")),
            "+1 thumbsup"
        );
        assert!(titles("🤝").contains(&"🫱🏼‍🫲🏿 medium-light, dark".to_string()));
    }
}
