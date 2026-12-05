use gpui::{Action, KeyDownEvent, Window};

/// Returns true when the key event is the first stroke of an active app
/// action binding. Terminal views use this to avoid forwarding configured
/// app shortcuts into the shell while still respecting user keybinding edits.
pub(crate) fn key_down_starts_action_binding(
    event: &KeyDownEvent,
    window: &Window,
    action: &dyn Action,
) -> bool {
    let typed = std::slice::from_ref(&event.keystroke);
    window
        .bindings_for_action(action)
        .iter()
        .any(|binding| binding.match_keystrokes(typed).is_some())
}

/// Let GPUI dispatch workspace chords before a terminal encodes them as PTY input.
/// Query the active keymap so rebinding or leaving split layout also releases the chord.
pub(crate) fn workspace_binding_starts(event: &KeyDownEvent, window: &Window) -> bool {
    let actions: &[&dyn Action] = &[
        &crate::TogglePaneZoom,
        &crate::FindInTerminal,
        &crate::FocusFiles,
        &crate::SearchFiles,
        &crate::FocusPaneLeft,
        &crate::FocusPaneRight,
        &crate::FocusPaneUp,
        &crate::FocusPaneDown,
        &crate::ResizePaneLeft,
        &crate::ResizePaneRight,
        &crate::ResizePaneUp,
        &crate::ResizePaneDown,
    ];
    actions
        .iter()
        .any(|action| key_down_starts_action_binding(event, window, *action))
}
