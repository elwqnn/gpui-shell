use gpui::{App, KeyBinding, KeyContext, Keymap, Keystroke, actions};

// Shared keyboard actions used across views.
actions!(
    keybinds,
    [
        Cancel,
        Confirm,
        // Move the keyboard focus between the controls of a panel
        FocusNext,
        FocusPrev,
        // Runs a launcher item's second action
        SecondaryConfirm,
        // Opens the launcher actions panel
        ToggleActions,
        // Launcher list navigation
        CursorUp,
        CursorDown,
        PageUp,
        PageDown,
    ]
);

pub fn register(cx: &mut App) {
    // Launcher bindings (arrows + safe vim-ish defaults).
    cx.bind_keys([
        KeyBinding::new("escape", Cancel, Some("Launcher")),
        KeyBinding::new("tab", ToggleActions, Some("Launcher")),
        KeyBinding::new("pageup", PageUp, Some("Launcher")),
        KeyBinding::new("pagedown", PageDown, Some("Launcher")),
        KeyBinding::new("ctrl-k", CursorUp, Some("Launcher")),
        KeyBinding::new("ctrl-p", CursorUp, Some("Launcher")),
        KeyBinding::new("ctrl-j", CursorDown, Some("Launcher")),
        KeyBinding::new("ctrl-n", CursorDown, Some("Launcher")),
        KeyBinding::new("ctrl-u", PageUp, Some("Launcher")),
        KeyBinding::new("ctrl-d", PageDown, Some("Launcher")),
        // The query field binds these keys too; the list takes them.
        KeyBinding::new("enter", Confirm, Some("Launcher > TextField")),
        KeyBinding::new(
            "shift-enter",
            SecondaryConfirm,
            Some("Launcher > TextField"),
        ),
        KeyBinding::new("up", CursorUp, Some("Launcher > TextField")),
        KeyBinding::new("down", CursorDown, Some("Launcher > TextField")),
    ]);

    // Every panel; a deeper context, like the WiFi prompt's, takes it first.
    cx.bind_keys([
        KeyBinding::new("escape", Cancel, Some("Panel")),
        KeyBinding::new("tab", FocusNext, Some("Panel")),
        KeyBinding::new("down", FocusNext, Some("Panel")),
        KeyBinding::new("shift-tab", FocusPrev, Some("Panel")),
        KeyBinding::new("up", FocusPrev, Some("Panel")),
    ]);

    // Control Center WiFi password prompt.
    cx.bind_keys([
        KeyBinding::new("escape", Cancel, Some("WifiPassword")),
        KeyBinding::new("enter", Confirm, Some("WifiPassword > TextField")),
    ]);
}

/// Whether a binding other than a text field's takes `keystroke` here: then
/// it beats an item shortcut, as `ctrl-d` paging does in `;clip`.
pub fn shell_binds(keymap: &Keymap, keystroke: &Keystroke, contexts: &[KeyContext]) -> bool {
    keymap
        .bindings_for_input(std::slice::from_ref(keystroke), contexts)
        .0
        .iter()
        .any(|binding| !binding.action().name().starts_with("ui_text_field::"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_bindings_beat_item_shortcuts_and_text_chords_do_not() {
        let keymap = Keymap::new(vec![
            KeyBinding::new("ctrl-d", PageDown, Some("Launcher")),
            KeyBinding::new("alt-left", ui::text_field::WordLeft, Some("TextField")),
        ]);
        let contexts = [
            KeyContext::parse("Launcher").unwrap(),
            KeyContext::parse("TextField").unwrap(),
        ];
        let binds = |key| shell_binds(&keymap, &Keystroke::parse(key).unwrap(), &contexts);
        assert!(binds("ctrl-d"));
        assert!(!binds("alt-left"));
        assert!(!binds("ctrl-e"));
    }
}
