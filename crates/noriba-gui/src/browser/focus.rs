//! Spec §4 [focus]: the page may not take keyboard focus on its own. Pure
//! decision; the Windows host maps it onto its `GotFocus` handling, the
//! macOS host onto `becomeFirstResponder`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserGotFocus {
    /// A user action (a click): tell the App.
    Report,
    /// Our own focus request coming true while still wanted: keep, unreported.
    Absorb,
    /// Anything else (a late answer, a page script's `focus()`): give focus
    /// straight back to the window.
    HandBack,
}

pub fn browser_got_focus(
    user_action: bool,
    move_pending: bool,
    still_wanted: bool,
) -> BrowserGotFocus {
    if user_action {
        BrowserGotFocus::Report
    } else if move_pending && still_wanted {
        BrowserGotFocus::Absorb
    } else {
        BrowserGotFocus::HandBack
    }
}
