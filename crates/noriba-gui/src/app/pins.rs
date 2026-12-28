//! #446 PROTOTYPE (throwaway): adding pins, and clicks in the pins pane.

use noriba_viewer::protocol::IpcResponse;

use super::App;
use super::viewer::tid_of;
use crate::state::ids::TerminalId;
use crate::state::modal::Modal;
use crate::state::pins::{MAX_TEXT_CHARS, PinOrigin, now_unix};

fn cut_message() -> String {
    format!("The text was longer than {MAX_TEXT_CHARS} characters; only the start was kept.")
}

/// Whether a notice shows the whole text. Its limits are 44 cells a line, 6
/// lines a paragraph and 14 lines in all; this stays well inside them.
fn fits_a_notice(text: &str) -> bool {
    let rows = |line: &str| {
        let cells: usize = line
            .chars()
            .map(|c| usize::from(noriba_terminal::char_cell_width(c)))
            .sum();
        cells / 30 + 1
    };
    text.lines().all(|l| rows(l) <= 5) && text.lines().map(rows).sum::<usize>() <= 9
}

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
        match self.state.pins.add(&text, origin, now_unix()) {
            Ok(added) if added.cut => {
                self.queue_notice(Modal::notice("Pinned in part", &[cut_message()]));
            }
            Ok(_) => {}
            Err(reason) => {
                self.queue_notice(Modal::notice("Could not pin the selection", &[reason]));
            }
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
            Ok(added) => {
                self.list_changed();
                if added.cut {
                    return IpcResponse::ok_with_data(cut_message());
                }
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
        // A notice shows a few lines only; a longer copy goes to the viewer.
        if !fits_a_notice(&pin.text)
            && let Some(tid) = self
                .state
                .active_terminal
                .filter(|t| self.state.find_terminal(*t).is_some())
            && let Some(path) = self.state.pins.write_view_file(&pin.text)
        {
            self.open_viewer(tid, path);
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

    /// The rail's button and the pane's fold button. With the sidebar
    /// collapsed there is no pane, so the button opens both.
    pub(in crate::app) fn toggle_pins(&mut self) {
        if self.state.sidebar_collapsed {
            self.toggle_sidebar();
            self.state.pins.collapsed = false;
        } else {
            self.state.pins.collapsed = !self.state.pins.collapsed;
        }
        self.list_changed();
    }
}
