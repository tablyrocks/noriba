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
}
