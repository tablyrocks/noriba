//! #298: what a click in the sidebar's list pane does.

use super::App;

impl App {
    /// Open row `index` of the active terminal's list in its viewer.
    pub(in crate::app) fn open_list_row(&mut self, _rev: u64, _index: u16, _shift: bool) {}

    /// Type row `index`'s target into the active terminal, without Enter.
    pub(in crate::app) fn insert_list_row(&mut self, _rev: u64, _index: u16) {}

    /// Remove the active terminal's list.
    pub(in crate::app) fn close_list(&mut self, _rev: u64) {}
}
