//! #383: `noriba-cli terminal peek`, the live screen of a terminal in the
//! caller's project, as plain text. Reads only: changes no App state and
//! never logs the screen.

use noriba_viewer::link::is_hidden_format_char;
use noriba_viewer::protocol::IpcResponse;

use super::App;
use super::messaging::tid_and_project_of;
use super::terminal_ipc::resolve_target_terminal;
use crate::state::ids::TerminalId;

impl App {
    /// Answer `TerminalPeek`. An unknown *caller* gets `unknown terminal`;
    /// an unknown *target*, one outside the caller's project and a remote
    /// one all get `terminal not found: <TID>`.
    pub(super) fn answer_terminal_peek(
        &self,
        terminal: &str,
        target_id: &str,
        lines: Option<u16>,
    ) -> IpcResponse {
        let Some((_caller, pid)) = tid_and_project_of(terminal, &self.state) else {
            return IpcResponse::err("unknown terminal");
        };
        if lines == Some(0) {
            return IpcResponse::err("invalid line count");
        }
        let Some(project) = self.state.projects.iter().find(|p| p.id == pid) else {
            return IpcResponse::err("project not found");
        };
        let tid = match resolve_target_terminal(target_id, project) {
            Ok(tid) => tid,
            Err(e) => return IpcResponse::err(e),
        };
        if self.state.is_remote(tid) {
            return IpcResponse::err(format!("terminal not found: {target_id}"));
        }
        if self.screen_is_private(tid) {
            return IpcResponse::err(format!("terminal does not share its screen: {target_id}"));
        }
        let Some(session) = self.sessions.get(&tid) else {
            return IpcResponse::err(format!("terminal has no screen: {target_id}"));
        };
        let term = session.terminal();
        let n = lines.unwrap_or(u16::MAX).min(term.viewport_rows());
        let mut out = String::new();
        for row in term.live_text_tail(n) {
            out.push_str(&clean_row(&row));
            out.push('\n');
        }
        IpcResponse::ok_with_data(out)
    }

    /// Whether `tid` joined with `--no-screen`, by the live join table of any
    /// host or by the saved join (a project without a host has only the latter).
    fn screen_is_private(&self, tid: TerminalId) -> bool {
        let joined = self
            .messaging
            .values()
            .any(|host| host.terminals.get(&tid).is_some_and(|i| !i.share_screen));
        let saved = self
            .state
            .find_terminal(tid)
            .and_then(|t| t.messaging.as_ref())
            .is_some_and(|j| !j.share_screen);
        joined || saved
    }
}

/// A row as peek prints it: no control character (C0, DEL, C1: a C1 can
/// reach a cell as UTF-8) and no bidi or invisible format character (#42),
/// then no trailing spaces.
pub(super) fn clean_row(row: &str) -> String {
    let kept: String = row
        .chars()
        .filter(|c| !c.is_control() && !is_hidden_format_char(*c))
        .collect();
    kept.trim_end_matches(' ').to_string()
}
