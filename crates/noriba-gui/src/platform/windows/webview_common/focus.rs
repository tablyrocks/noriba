#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::platform::windows) enum GotFocus {
    /// Tell the App (it decides whether the page may hold focus).
    Report,
    /// Give focus straight back to the window, unreported.
    HandBack,
    /// Keep it, unreported: the App asked for it and already holds it.
    Absorb,
}

/// What to do with a `GotFocus`. One that answers our own `MoveFocus`
/// (`move_pending`) is the App's own request coming true, never news:
/// - after `focus: false` was declared (`still_wanted` is false) it is late:
///   the user already asked for the terminal again (e.g. Ctrl+Shift+E twice
///   quickly), so it is handed back;
/// - while still wanted it is kept but not reported: the App already has
///   focus, and a report queued behind a key the App has not handled yet
///   (Ctrl+Shift+E pressed in the page) would focus the page again after
///   that key moved focus away.
///
/// Every other `GotFocus` (a click) is the user's choice and is reported.
pub(in crate::platform::windows) fn on_got_focus(
    move_pending: bool,
    still_wanted: bool,
) -> GotFocus {
    match (move_pending, still_wanted) {
        (true, false) => GotFocus::HandBack,
        (true, true) => GotFocus::Absorb,
        (false, _) => GotFocus::Report,
    }
}

#[cfg(test)]
mod tests {
    /// Ctrl+Shift+E pressed twice quickly: the `GotFocus` answering the
    /// first `MoveFocus` arrives after `focus: false` was declared. It must
    /// be handed back, not reported (the App would accept it and pull focus
    /// back into the page). One that arrives while focus is still wanted is
    /// kept without a report: the App asked for it, and a report could land
    /// behind a Ctrl+Shift+E from the page and focus the page again
    /// (2026-10-08, the flaky `page_focus_and_key_events_reach_the_app_and_router`).
    /// Any other `GotFocus` reaches the App.
    #[test]
    fn a_late_answer_to_our_own_move_focus_is_handed_back() {
        use super::{GotFocus, on_got_focus};
        assert_eq!(on_got_focus(true, false), GotFocus::HandBack);
        assert_eq!(on_got_focus(true, true), GotFocus::Absorb);
        // A click into the page (no MoveFocus pending) is the user's choice.
        assert_eq!(on_got_focus(false, false), GotFocus::Report);
        assert_eq!(on_got_focus(false, true), GotFocus::Report);
    }
}
