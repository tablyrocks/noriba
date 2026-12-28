//! #298: what a click in the sidebar's list pane does. Every action names
//! the list revision it was aimed at (the hit map is one frame old): a list
//! replaced since then is left alone. Only the active terminal's list can
//! be clicked, and only through the GUI.

use noriba_viewer::list::{ListOpen, ListRow};

use super::App;
use crate::browser::link_route::LinkOrigin;
use crate::state::ids::TerminalId;
use crate::state::pins::PinHub;

impl App {
    /// The active terminal and row `index` of its list, when the list is
    /// still revision `rev`.
    fn list_row(&self, rev: u64, index: u16) -> Option<(TerminalId, ListRow)> {
        let tid = self.state.active_terminal?;
        let list = self.state.lists.get(tid).filter(|l| l.rev == rev)?;
        Some((tid, list.rows.get(usize::from(index))?.clone()))
    }

    /// Open row `index` of the active terminal's list in its viewer. A
    /// file goes through the same probe as a clicked terminal link (the
    /// viewer, the confirmation and "File not found" all use the canonical
    /// path the probe returns); a URL through `route_web_link`, where a
    /// label that is not the URL itself asks first.
    pub(in crate::app) fn open_list_row(&mut self, rev: u64, index: u16, shift: bool) {
        if PinHub::is_pin_rev(rev) {
            return self.open_pin(rev, index, shift);
        }
        let Some((tid, row)) = self.list_row(rev, index) else {
            return;
        };
        // A row without a target (`open: None`) opens nothing: no probe, no
        // navigation and no notice.
        match row.open {
            None => {}
            Some(ListOpen::File { path, line }) => {
                self.queue_link_probe(tid, path, line);
            }
            Some(ListOpen::Url { url }) => {
                let Some(url) = crate::viewer::url::validate_link_web(&url) else {
                    return;
                };
                self.route_web_link(tid, url, LinkOrigin::List { shown: row.label }, shift);
            }
        }
    }

    /// Type row `index`'s target into the active terminal as a paste and
    /// never send Enter. The text was checked when the list was set; it is
    /// sanitized again here so nothing but printable text reaches the PTY,
    /// and `paste_into(.., false)` turns any line break into a space on a
    /// terminal without bracketed paste.
    pub(in crate::app) fn insert_list_row(&mut self, rev: u64, index: u16) {
        if PinHub::is_pin_rev(rev) {
            return self.finish_pin(rev, index);
        }
        let Some((tid, row)) = self.list_row(rev, index) else {
            return;
        };
        // #318: a display-only list has no insert button and never types.
        if self.state.lists.get(tid).is_some_and(|l| l.display_only) {
            return;
        }
        let text: String = crate::messaging::sanitize_content(&row.insert)
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        if text.is_empty() {
            return;
        }
        if self.paste_into(tid, &text, false) {
            self.focus_terminal_after_list_insert();
        }
    }

    /// Return keyboard focus to the terminal after inserting a list row,
    /// reusing the same path a primary click on `MainTerminalBody` uses
    /// (`App::set_viewer_focused(false)` in `app/viewer/focus.rs` and
    /// `App::set_browser_focused(false)` in `app/browser/mod.rs`).
    fn focus_terminal_after_list_insert(&mut self) {
        self.set_viewer_focused(false);
        self.set_browser_focused(false);
    }

    /// Remove the active terminal's list (the pane's close button).
    pub(in crate::app) fn close_list(&mut self, rev: u64) {
        if PinHub::is_pin_rev(rev) {
            return self.toggle_pins();
        }
        let Some(tid) = self.state.active_terminal else {
            return;
        };
        if self.state.lists.get(tid).is_some_and(|l| l.rev == rev) && self.state.lists.clear(tid) {
            self.list_changed();
        }
    }
}
