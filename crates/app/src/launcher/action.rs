//! What the user can do with an item or a view, and where the launcher goes
//! after. Enter runs the first action, Shift+Enter the second, Tab opens them
//! all.

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext, ClipboardItem, Context, Keystroke, SharedString, Window};
use services::LocalSlot;
use ui::IconName;

use super::page::{LauncherPage, Module, Page};
use crate::state::AppState;

/// Where the launcher goes after an action.
pub enum Outcome {
    Close,
    Stay,
    /// Show `page` on top; Esc or Backspace on an empty search comes back.
    Push(Page),
    /// `Push`, with the search starting as `input`, selected, so typing replaces it.
    PushWithInput(Page, String),
    Pop,
    PopToRoot,
    /// Replace the whole input, prefix included. Leaves pushed pages first.
    SetQuery(String),
    /// Scope to a module with this query, whatever its prefix is now.
    Open(SharedString, String),
}

impl Outcome {
    pub fn open<M: Module>(query: impl Into<String>) -> Self {
        Outcome::Open(M::DESCRIPTOR.id.into(), query.into())
    }

    pub fn push<P: LauncherPage>(page: gpui::Entity<P>) -> Self {
        Outcome::Push(Page::new(page))
    }

    pub fn push_with_input<P: LauncherPage>(
        page: gpui::Entity<P>,
        input: impl Into<String>,
    ) -> Self {
        Outcome::PushWithInput(Page::new(page), input.into())
    }
}

/// Tell that an action failed, once the launcher cannot show it.
pub(crate) fn notice(title: &str, why: String, cx: &App) {
    AppState::notification(cx).post_local(LocalSlot::ActionFailed, title.into(), why);
}

type Handler = Rc<dyn Fn(&mut Window, &mut App) -> Outcome>;

#[derive(Clone)]
pub struct Action {
    pub(super) title: SharedString,
    pub(super) icon: Option<IconName>,
    pub(super) shortcut: Option<Keystroke>,
    pub(super) destructive: bool,
    pub(super) confirm: bool,
    pub(super) repeats: bool,
    pub(super) handler: Handler,
}

impl Action {
    pub fn new(
        title: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) -> Outcome + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            icon: None,
            shortcut: None,
            destructive: false,
            confirm: false,
            repeats: false,
            handler: Rc::new(handler),
        }
    }

    /// Run `handler` on the page that built the action.
    pub fn listener<V: 'static>(
        title: impl Into<SharedString>,
        cx: &Context<V>,
        handler: impl Fn(&mut V, &mut Window, &mut Context<V>) -> Outcome + 'static,
    ) -> Self {
        let page = cx.weak_entity();
        Self::new(title, move |window, cx| {
            page.update(cx, |page, cx| handler(page, window, cx))
                .unwrap_or(Outcome::Stay)
        })
    }

    /// Push the page `build` makes, built only when the action runs.
    pub fn push<P: LauncherPage>(
        title: impl Into<SharedString>,
        build: impl Fn(&mut Context<P>) -> P + 'static,
    ) -> Self {
        Self::new(title, move |_, cx| Outcome::push(cx.new(&build))).icon(IconName::ChevronRight)
    }

    pub fn copy(text: impl Into<SharedString>) -> Self {
        let text = text.into();
        Self::new("Copy to Clipboard", move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            Outcome::Close
        })
        .icon(IconName::Copy)
    }

    /// Open a URL or path with `xdg-open`. The target can be private: no log
    /// and no notification has it.
    pub fn open(target: impl Into<SharedString>) -> Self {
        let target = target.into();
        Self::new("Open", move |_, _| {
            services::process::open(target.as_str());
            Outcome::Close
        })
        .icon(IconName::ExternalLink)
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn handler(mut self, handler: impl Fn(&mut Window, &mut App) -> Outcome + 'static) -> Self {
        self.handler = Rc::new(handler);
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A gpui keystroke such as `"ctrl-r"`. Bindings the launcher already
    /// uses (`ctrl-k`, `ctrl-a`, arrows, ...) win over it.
    pub fn shortcut(mut self, keystroke: &'static str) -> Self {
        match Keystroke::parse(keystroke) {
            Ok(keystroke) => self.shortcut = Some(keystroke),
            Err(err) => tracing::warn!("Bad shortcut {keystroke:?} on {}: {err}", self.title),
        }
        self
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Ask for a second press: the first one changes the title to "Confirm"
    /// for [`CONFIRM_FOR`]. The title tells the action from the others of its
    /// item, so no two may share one.
    pub fn confirm(mut self) -> Self {
        self.confirm = true;
        self
    }

    /// Run again while its key is held, for a step such as "Volume Up".
    pub fn repeats(mut self) -> Self {
        self.repeats = true;
        self
    }

    pub(super) fn run(&self, window: &mut Window, cx: &mut App) -> Outcome {
        (self.handler)(window, cx)
    }

    pub(super) fn matches(&self, typed: &Keystroke) -> bool {
        self.shortcut
            .as_ref()
            .is_some_and(|s| s.modifiers == typed.modifiers && s.key == typed.key)
    }

    pub(super) fn shortcut_label(&self) -> Option<SharedString> {
        let keystroke = self.shortcut.as_ref()?;
        let m = keystroke.modifiers;
        let mut parts: Vec<String> = [
            (m.control, "ctrl"),
            (m.alt, "alt"),
            (m.shift, "shift"),
            (m.platform, "super"),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| name.to_string())
        .collect();
        let key = &keystroke.key;
        parts.push(if key.chars().count() == 1 {
            key.to_uppercase()
        } else {
            key.clone()
        });
        Some(parts.join(" ").into())
    }

    pub(super) fn keys(&self, ix: usize) -> Option<SharedString> {
        match ix {
            0 => Some("enter".into()),
            1 => Some("shift enter".into()),
            _ => self.shortcut_label(),
        }
    }

    pub(super) fn menu_keys(&self, ix: usize) -> Option<SharedString> {
        match ix {
            0 => Some("enter".into()),
            _ => self.shortcut_label(),
        }
    }
}

/// How long an action waits for its second press, also in the control center.
pub(crate) const CONFIRM_FOR: Duration = Duration::from_secs(3);

/// What a press of an action does.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Press {
    Run,
    /// The action now waits for its second press.
    Ask,
    /// A repeat of a held key.
    Ignore,
}

/// An action by its item and its title, since a page can rebuild its actions
/// between two presses.
type Pressed = (Option<SharedString>, SharedString);

/// Decides which presses run an action. A held key presses once, unless its
/// action repeats: it would act on the rows that move up, or confirm by itself.
#[derive(Default)]
pub(super) struct Presses {
    /// The last key that went down, until it goes up.
    key: Option<String>,
    /// The action that key already pressed.
    spent: Option<Pressed>,
    /// The action that waits for its second press.
    waiting: Option<Pressed>,
}

impl Presses {
    pub fn key_down(&mut self, key: &str) {
        if self.key.as_deref() != Some(key) {
            self.key = Some(key.to_string());
            self.spent = None;
        }
    }

    pub fn key_up(&mut self, key: &str) {
        if self.key.as_deref() == Some(key) {
            self.key = None;
            self.spent = None;
        }
    }

    pub fn press(&mut self, item: Option<&SharedString>, action: &Action, by_key: bool) -> Press {
        let pressed = (item.cloned(), action.title.clone());
        if by_key {
            // Only the same one: a step can put another one under the key.
            let repeats = |spent: &Pressed| action.repeats && *spent == pressed;
            if self.spent.as_ref().is_some_and(|spent| !repeats(spent)) {
                return Press::Ignore;
            }
            self.spent = Some(pressed.clone());
        }
        if !action.confirm || self.waits(item, action) {
            self.waiting = None;
            return Press::Run;
        }
        self.waiting = Some(pressed);
        Press::Ask
    }

    /// Drop the action that waits.
    pub fn reset(&mut self) {
        self.waiting = None;
    }

    pub fn title(&self, item: Option<&SharedString>, action: &Action) -> SharedString {
        if self.waits(item, action) {
            "Confirm".into()
        } else {
            action.title.clone()
        }
    }

    pub fn waits(&self, item: Option<&SharedString>, action: &Action) -> bool {
        action.confirm
            && self
                .waiting
                .as_ref()
                .is_some_and(|(of, title)| of.as_ref() == item && *title == action.title)
    }
}

#[derive(Clone)]
pub(super) struct ActionSection {
    pub title: Option<SharedString>,
    pub actions: Vec<Action>,
}

/// An item's or a view's actions, in sections.
#[derive(Clone, Default)]
pub struct ActionPanel {
    pub(super) sections: Vec<ActionSection>,
}

impl ActionPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add to the last section.
    pub fn action(mut self, action: Action) -> Self {
        match self.sections.last_mut() {
            Some(section) => section.actions.push(action),
            None => self.sections.push(ActionSection {
                title: None,
                actions: vec![action],
            }),
        }
        self
    }

    pub fn section(
        mut self,
        title: impl Into<SharedString>,
        actions: impl IntoIterator<Item = Action>,
    ) -> Self {
        self.sections.push(ActionSection {
            title: Some(title.into()),
            actions: actions.into_iter().collect(),
        });
        self
    }

    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Action> {
        self.sections.iter().flat_map(|section| &section.actions)
    }

    pub(super) fn get(&self, ix: usize) -> Option<&Action> {
        self.iter().nth(ix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reboot() -> Action {
        Action::new("Reboot", |_, _| Outcome::Close).confirm()
    }

    #[test]
    fn only_the_second_press_runs() {
        let (mut presses, item) = (Presses::default(), Some("power".into()));
        let item = item.as_ref();
        assert_eq!(presses.title(item, &reboot()), "Reboot");
        assert_eq!(presses.press(item, &reboot(), false), Press::Ask);
        assert_eq!(presses.title(item, &reboot()), "Confirm");
        assert_eq!(presses.press(item, &reboot(), false), Press::Run);
        assert_eq!(presses.title(item, &reboot()), "Reboot");
    }

    #[test]
    fn a_held_key_is_one_press() {
        let mut presses = Presses::default();
        let copy = Action::new("Copy", |_, _| Outcome::Close);
        let key = |presses: &mut Presses, action: &Action| {
            presses.key_down("enter");
            presses.press(None, action, true)
        };
        assert_eq!(key(&mut presses, &copy), Press::Run);
        assert_eq!(key(&mut presses, &copy), Press::Ignore);
        presses.key_up("t");
        assert_eq!(key(&mut presses, &copy), Press::Ignore);
        presses.key_up("enter");
        assert_eq!(key(&mut presses, &reboot()), Press::Ask);
        assert_eq!(key(&mut presses, &reboot()), Press::Ignore);
        // A click and another key are presses of their own.
        assert_eq!(presses.press(None, &copy, false), Press::Run);
        presses.key_down("x");
        assert_eq!(presses.press(None, &copy, true), Press::Run);
    }

    #[test]
    fn a_held_key_repeats_only_an_action_that_steps() {
        let mut presses = Presses::default();
        let step = Action::new("Volume Up", |_, _| Outcome::Stay).repeats();
        let open = Action::new("Open", |_, _| Outcome::Stay);
        presses.key_down("up");
        for _ in 0..3 {
            assert_eq!(presses.press(None, &step, true), Press::Run);
        }
        assert_eq!(presses.press(None, &open, true), Press::Ignore);
        let (back, other) = (step.clone().title("Volume Down"), Some("other".into()));
        assert_eq!(presses.press(None, &back, true), Press::Ignore);
        assert_eq!(presses.press(other.as_ref(), &step, true), Press::Ignore);
        presses.key_up("up");
        presses.key_down("enter");
        assert_eq!(presses.press(None, &open, true), Press::Run);
        assert_eq!(presses.press(None, &step, true), Press::Ignore);
    }

    #[test]
    fn another_action_or_item_does_not_confirm() {
        let mut presses = Presses::default();
        let other = Some("other".into());
        let copy = Action::new("Copy", |_, _| Outcome::Close);
        assert_eq!(presses.press(None, &reboot(), false), Press::Ask);
        assert_eq!(presses.press(other.as_ref(), &reboot(), false), Press::Ask);
        let off = reboot().title("Power Off");
        assert_eq!(presses.press(None, &off, false), Press::Ask);
        assert_eq!(presses.press(None, &reboot(), false), Press::Ask);
        assert_eq!(presses.press(None, &copy, false), Press::Run);
        assert_eq!(presses.press(None, &reboot(), false), Press::Ask);
    }
}
