//! Mouse clipboard decisions (v0.4.15, spec §3.3.2): what a right-button
//! press in the terminal body does, and whether releasing the left button
//! copies the selection. Pure functions over the click route and the
//! `[clipboard]` settings, so the whole matrix is testable without an `App`.

use super::super::ClickRoute;

/// What a right-button press in the terminal body does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RightPressAction {
    /// Paste the clipboard as noriba (bracketed paste when the shell asked).
    Paste,
    /// Hand the press to the mouse-tracking app as SGR button 2.
    Forward,
    /// Do nothing.
    Ignore,
}

/// A mouse-tracking app gets the press (`Pty`, Shift not held); otherwise
/// noriba pastes when `right_click_paste` is on.
pub(crate) fn right_press_action(route: ClickRoute, right_click_paste: bool) -> RightPressAction {
    match (route, right_click_paste) {
        (ClickRoute::Pty, _) => RightPressAction::Forward,
        (ClickRoute::Selection, true) => RightPressAction::Paste,
        (ClickRoute::Selection, false) => RightPressAction::Ignore,
    }
}

/// Releasing the left button copies when copy on select is on and the
/// press started a local selection gesture (drag / word / line). At the
/// router's call site `route` is always `Selection` (the `Pty` release
/// returns first); it stays a parameter so the rule reads in one place.
pub(crate) fn should_copy_on_release(
    copy_on_select: bool,
    route: ClickRoute,
    was_selecting: bool,
) -> bool {
    copy_on_select && route == ClickRoute::Selection && was_selecting
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_press_goes_to_a_mouse_app_whatever_the_setting() {
        assert_eq!(
            right_press_action(ClickRoute::Pty, true),
            RightPressAction::Forward
        );
        assert_eq!(
            right_press_action(ClickRoute::Pty, false),
            RightPressAction::Forward
        );
    }

    #[test]
    fn right_press_pastes_only_when_enabled() {
        assert_eq!(
            right_press_action(ClickRoute::Selection, true),
            RightPressAction::Paste
        );
        assert_eq!(
            right_press_action(ClickRoute::Selection, false),
            RightPressAction::Ignore
        );
    }

    #[test]
    fn release_copies_only_for_an_enabled_local_selection_gesture() {
        assert!(should_copy_on_release(true, ClickRoute::Selection, true));
        assert!(!should_copy_on_release(false, ClickRoute::Selection, true));
        assert!(!should_copy_on_release(true, ClickRoute::Pty, true));
        assert!(!should_copy_on_release(true, ClickRoute::Selection, false));
    }
}
