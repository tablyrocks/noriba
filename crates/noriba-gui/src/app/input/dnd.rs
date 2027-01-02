//! Clipboard paste and external file drag-and-drop, both funneled
//! through the same bracketed-paste-aware `send_as_paste` so a drop
//! and a `Ctrl+V` land on the shell identically.

use std::path::PathBuf;

use crate::drop::{DropDecision, DropQuoting, decide_drop_action, format_drop_payload};
use crate::state::ids::TerminalId;
use crate::state::project::TerminalStatus;

use super::super::App;

/// Normalise clipboard newlines for terminal paste: CRLF and lone CR both
/// collapse to LF so shells don't render CR as `^M`. Extracted so the tests
/// can exercise it without a real clipboard.
pub(in crate::app) fn normalise_paste_newlines(text: &str) -> String {
    // First pass: CRLF -> LF (must precede the lone-CR pass to avoid
    // eating the LF half of a CRLF pair).
    let intermediate = text.replace("\r\n", "\n");
    // Second pass: any surviving CR -> LF.
    intermediate.replace('\r', "\n")
}

impl App {
    /// Paste clipboard-style text into the running shell. Windows clipboards
    /// hold CRLF; shells expect LF (a lone CR echoes as `^M`). If the shell
    /// has enabled xterm bracketed-paste mode we wrap the payload with the
    /// `ESC[200~` / `ESC[201~` markers so the line editor treats it as one
    /// atomic paste rather than a series of typed characters - critical for
    /// bash+readline / PSReadLine, and safe to skip when the shell has not
    /// opted in (bare markers would otherwise be echoed literally).
    pub fn paste(&mut self, text: &str) {
        let normalised = normalise_paste_newlines(text);
        if normalised.is_empty() {
            return;
        }
        tracing::info!(
            raw_len = text.len(),
            normalised_len = normalised.len(),
            "paste"
        );
        self.send_as_paste(&normalised);
    }

    /// Paste the system clipboard's text into the running shell (the
    /// router's paste chord and the Edit ▸ Paste menu item). Returns
    /// whether the clipboard held text.
    pub fn paste_clipboard(&mut self) -> bool {
        match self.window().read_clipboard_text() {
            Some(text) => {
                self.paste(&text);
                true
            }
            None => false,
        }
    }

    /// Send `text` as if the user had pasted it: wraps with
    /// `ESC[200~` / `ESC[201~` when the shell has opted into xterm
    /// bracketed-paste mode, otherwise sends raw. Empty text is a
    /// no-op. Shared between `paste()` (clipboard) and
    /// `on_drop_files()` (v0.3.5 external drop).
    pub(in crate::app) fn send_as_paste(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let Some(tid) = self.state.active_terminal else {
            return;
        };
        if self.state.is_remote(tid) {
            return;
        }
        // #479: the program gets the new size before the paste.
        self.take_back_size(tid);
        self.paste_into(tid, text, true);
    }

    /// Send `text` to `tid` as one paste (bracketed when the shell asked for
    /// it). `false` when the terminal is dead or gone. Shared by
    /// `send_as_paste` and the delivery queue (messaging and the remote reply). It writes the paste
    /// only: the Enter of a delivery is written later by `sync_deliveries`,
    /// never in the same write, so it lands after the closing bracket and
    /// Codex does not take it as a newline (#288). Without bracketed paste a
    /// raw newline *is* Enter to the shell, so a caller that must not execute
    /// anything passes `allow_newlines = false` and CR / LF become spaces in
    /// that case.
    pub(in crate::app) fn paste_into(
        &mut self,
        tid: TerminalId,
        text: &str,
        allow_newlines: bool,
    ) -> bool {
        // A remote terminal has no PTY: a messaging delivery to it is refused too.
        if self.state.is_remote(tid) {
            return false;
        }
        let is_alive = self
            .state
            .find_terminal(tid)
            .is_some_and(|t| t.status == TerminalStatus::Alive);
        if !is_alive {
            return false;
        }
        let Some(session) = self.sessions.get_mut(&tid) else {
            return false;
        };
        // Drain any pending shell output so `bracketed_paste_active`
        // reflects the latest `ESC[?2004h/l` the shell sent. Without
        // this, sending shortly after the prompt appears would still
        // see the default `false` and send raw text.
        let fed = session.pump().bytes_fed > 0;
        self.frame_policy.note_changes(fed, false);
        // #288: what this pump printed also keeps a gated queue waiting.
        if fed && let Some(q) = self.deliveries.get_mut(&tid) {
            q.note_output(std::time::Instant::now());
        }
        let bracketed = session.bracketed_paste_active();
        tracing::info!(
            bracketed_paste_active = bracketed,
            payload_len = text.len(),
            "paste_into"
        );
        // Pasted / dropped / delivered text is user input just like typing,
        // so it dismisses the selection the same way.
        session.clear_selection();
        // Inside a bracketed paste the close sequence must come from us
        // alone, or pasted text could end the paste and run what follows.
        let text = if bracketed {
            crate::messaging::strip_paste_close(text)
        } else if allow_newlines {
            text.to_string()
        } else {
            // CR LF is one line break, so it becomes one space.
            text.replace("\r\n", "\n").replace(['\r', '\n'], " ")
        };
        let mut buf = Vec::with_capacity(text.len() + 12);
        if bracketed {
            buf.extend_from_slice(b"\x1b[200~");
        }
        buf.extend_from_slice(text.as_bytes());
        if bracketed {
            buf.extend_from_slice(b"\x1b[201~");
        }
        let _ = session.send_input(&buf, std::time::Instant::now());
        self.note_user_input(tid);
        true
    }

    /// The v0.3.5 file-drop gate evaluated at `(x, y)` (client-area
    /// physical pixels). Side-effect free; shared by `on_drop_files` and
    /// `drop_would_accept` so the drag feedback and the drop can never
    /// disagree.
    fn drop_decision_at(&self, x: i32, y: i32) -> DropDecision {
        // #87: a remote screen takes no drop, so no Copy cursor over it.
        if self.active_is_remote() {
            return DropDecision::Ignore("remote_terminal");
        }
        let scale = self.present_scale();
        let drop_dip = (x as f32 / scale, y as f32 / scale);
        decide_drop_action(
            !self.state.modal_stack.is_empty(),
            self.active_terminal_shell(),
            self.main_terminal_body_rect_dip(),
            drop_dip,
            &self.settings.drag_drop,
        )
    }

    /// Whether a file drop at `(x, y)` (client-area physical pixels) would
    /// be accepted right now. Side-effect free: the macOS
    /// `NSDraggingDestination` callbacks call it on every drag update to
    /// show a Copy or a forbidden cursor (v0.5.0-mac.4 spec §4-1).
    pub fn drop_would_accept(&self, x: i32, y: i32) -> bool {
        matches!(self.drop_decision_at(x, y), DropDecision::Send { .. })
    }

    /// Handle a file drop from the OS. `paths` is what the user
    /// dragged (1+), `(x, y)` is the drop location in **client-area
    /// pixels**. Silently ignored unless all three gates pass:
    ///   1. no modal is open
    ///   2. an active terminal exists in the active project
    ///   3. the drop landed inside `MainTerminalContainer.body_rect`
    ///
    /// When accepted, the paths are formatted (optional WSL translation on
    /// Windows, quoting per `DropQuoting::current()`, space-joined) and
    /// injected through `send_as_paste` — the same bracketed-paste path
    /// `paste()` uses.
    pub fn on_drop_files(&mut self, paths: Vec<PathBuf>, x: i32, y: i32) {
        let translate_wsl = match self.drop_decision_at(x, y) {
            DropDecision::Ignore(reason) => {
                tracing::debug!(reason, files = paths.len(), "drop ignored");
                return;
            }
            DropDecision::Send { translate_wsl } => translate_wsl,
        };

        let quoting = DropQuoting::current();
        let payload = format_drop_payload(&paths, translate_wsl, quoting);
        if payload.is_empty() {
            return;
        }
        tracing::info!(
            files = paths.len(),
            translate_wsl,
            ?quoting,
            payload_len = payload.len(),
            "drop accepted -> sending to active session"
        );
        self.send_as_paste(&payload);
    }
}
