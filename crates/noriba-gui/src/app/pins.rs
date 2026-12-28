//! #446 PROTOTYPE (throwaway): adding pins, and clicks in the pins pane.

use noriba_viewer::protocol::IpcResponse;

use super::App;
use super::viewer::tid_of;
use crate::state::ids::TerminalId;
use crate::state::modal::Modal;
use crate::state::pins::{PinOrigin, now_unix};

impl App {
    fn pin_origin(&self, tid: TerminalId, from_cli: bool) -> PinOrigin {
        let project = self
            .state
            .project_of_any(tid)
            .and_then(|pid| self.state.projects.iter().find(|p| p.id == pid))
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let spec = self.state.find_terminal(tid);
        PinOrigin {
            project,
            terminal_name: spec.map(|s| s.display_name()).unwrap_or_default(),
            terminal_id: tid.to_string(),
            cwd: spec.and_then(|s| s.cwd.clone()),
            from_cli,
        }
    }

    /// Edit > Pin Selection and its shortcut. No selection: nothing happens.
    pub(in crate::app) fn pin_selection(&mut self) {
        let Some(tid) = self.state.active_terminal else {
            return;
        };
        let Some(text) = self.selected_text().filter(|t| !t.trim().is_empty()) else {
            return;
        };
        let origin = self.pin_origin(tid, false);
        if let Err(reason) = self.state.pins.add(&text, origin, now_unix()) {
            self.queue_notice(Modal::notice("Could not pin the selection", &[reason]));
        }
        self.list_changed();
    }

    /// `noriba-cli pin add`: the only pin request there is. Listing, marking
    /// done and deleting are left to the person.
    pub(in crate::app) fn answer_pin_add(&mut self, terminal: &str, text: &str) -> IpcResponse {
        let Some(tid) = tid_of(terminal, &self.state) else {
            return IpcResponse::err("unknown terminal");
        };
        let origin = self.pin_origin(tid, true);
        match self.state.pins.add(text, origin, now_unix()) {
            Ok(_) => {
                self.list_changed();
                IpcResponse::ok()
            }
            Err(reason) => IpcResponse::err(format!("pin add: {reason}")),
        }
    }

    /// Go to the pin's terminal. When it is gone, or with Shift, show the copy.
    pub(in crate::app) fn open_pin(&mut self, rev: u64, index: u16, shift: bool) {
        let Some(pin) = self.state.pins.open_at(rev, index).cloned() else {
            return;
        };
        if !shift && let Some(tid) = tid_of(&pin.terminal_id, &self.state) {
            self.set_active_terminal(tid);
            self.list_changed();
            return;
        }
        let mut lines: Vec<String> = pin.text.lines().map(str::to_string).collect();
        if let Some(cwd) = &pin.cwd {
            lines.push(cwd.display().to_string());
        }
        let title = format!("{} · {}", pin.project, pin.terminal_name);
        self.queue_notice(Modal::notice(title, &lines));
        self.invalidate();
    }

    pub(in crate::app) fn finish_pin(&mut self, rev: u64, index: u16) {
        if self.state.pins.mark_done(rev, index, now_unix()) {
            self.list_changed();
        }
    }

    /// The heading's button: fold to the count, or unfold.
    pub(in crate::app) fn toggle_pins(&mut self) {
        self.state.pins.collapsed = !self.state.pins.collapsed;
        self.list_changed();
    }
}
