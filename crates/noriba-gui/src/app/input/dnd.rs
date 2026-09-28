//! Clipboard paste and external file drag-and-drop, both funneled
//! through the same bracketed-paste-aware `send_as_paste` so a drop
//! and a `Ctrl+V` land on the shell identically.

use std::path::PathBuf;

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
    pub(super) fn send_as_paste(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let Some(tid) = self.state.active_terminal else {
            return;
        };
        let is_alive = self
            .state
            .find_terminal(tid)
            .is_some_and(|t| t.status == TerminalStatus::Alive);
        if !is_alive {
            return;
        }
        let Some(session) = self.sessions.get_mut(&tid) else {
            return;
        };
        // Drain any pending shell output so `bracketed_paste_active`
        // reflects the latest `ESC[?2004h/l` the shell sent. Without
        // this, sending shortly after the prompt appears would still
        // see the default `false` and send raw text.
        session.pump();
        let bracketed = session.bracketed_paste_active();
        tracing::info!(
            bracketed_paste_active = bracketed,
            payload_len = text.len(),
            "send_as_paste"
        );
        if bracketed {
            let mut buf = Vec::with_capacity(text.len() + 12);
            buf.extend_from_slice(b"\x1b[200~");
            buf.extend_from_slice(text.as_bytes());
            buf.extend_from_slice(b"\x1b[201~");
            let _ = session.send(&buf);
        } else {
            let _ = session.send(text.as_bytes());
        }
    }

    /// Handle a file drop from the OS. `paths` is what the user
    /// dragged (1+), `(x, y)` is the drop location in **client-area
    /// pixels**. Silently ignored unless all three gates pass:
    ///   1. no modal is open
    ///   2. an active terminal exists in the active project
    ///   3. the drop landed inside `MainTerminalContainer.body_rect`
    ///
    /// When accepted, the paths are formatted (optional WSL
    /// translation, whitespace-quoting, space-joined) and injected
    /// through `send_as_paste` — the same bracketed-paste path
    /// `paste()` uses.
    pub fn on_drop_files(&mut self, paths: Vec<PathBuf>, x: i32, y: i32) {
        let scale = self.present_scale();
        let drop_dip = (x as f32 / scale, y as f32 / scale);
        let modal_open = !self.state.modal_stack.is_empty();
        // Clone the shell out so we don't hold an immutable borrow of
        // `self` across the mutable `send_as_paste` call below.
        let shell_owned = self.active_terminal_shell().cloned();
        let body_rect = self.main_terminal_body_rect_dip();

        let decision = crate::drop::decide_drop_action(
            modal_open,
            shell_owned.as_ref(),
            body_rect,
            drop_dip,
            &self.settings.drag_drop,
        );

        let translate_wsl = match decision {
            crate::drop::DropDecision::Ignore(reason) => {
                tracing::debug!(reason, files = paths.len(), "drop ignored");
                return;
            }
            crate::drop::DropDecision::Send { translate_wsl } => translate_wsl,
        };

        let payload = crate::drop::format_drop_payload(&paths, translate_wsl);
        if payload.is_empty() {
            return;
        }
        tracing::info!(
            files = paths.len(),
            translate_wsl,
            payload_len = payload.len(),
            "drop accepted -> sending to active session"
        );
        self.send_as_paste(&payload);
    }
}
