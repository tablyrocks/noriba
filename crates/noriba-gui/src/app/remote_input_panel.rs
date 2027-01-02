//! v0.5.17: the viewing side of remote input - opening and closing the reply
//! panel, handing replies to the peer's connection, and settling each one by
//! its seq (an `InputResult`, an `InputDropped`, or `REPLY_TIMEOUT`).

use std::time::Instant;

use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome, MAX_INPUT_TEXT, TerminalUuid};

use super::App;
use crate::dispatch::RemoteInputAction;
use crate::messaging::mirror_watch::PeerKey;
use crate::state::ids::TerminalId;
use crate::state::remote_input::{
    REPLY_TIMEOUT, RemoteInputPanel, ReplyBlocked, ReplyFailure, ReplyStatus, edit_keys_supported,
    reply_blocked,
};
use crate::widget_id::WidgetId;

/// One recorded send: `(peer, seq, remote terminal, action)`.
pub type RecordedSend = (PeerKey, u64, TerminalUuid, InputAction);

/// The test seam behind `App::test_record_remote_input_sends`.
#[derive(Debug)]
pub struct SendRecorder {
    pub(crate) accept: bool,
    pub(crate) sends: Vec<RecordedSend>,
}

impl App {
    /// A click on the header's reply button or inside the panel.
    pub(crate) fn dispatch_remote_input(&mut self, action: RemoteInputAction) {
        match action {
            RemoteInputAction::Toggle(tid) => {
                if self
                    .state
                    .remote_input
                    .as_ref()
                    .is_some_and(|p| p.tid == tid)
                {
                    self.close_remote_input();
                } else {
                    self.open_remote_input(tid);
                }
            }
            RemoteInputAction::Absorb => {}
            RemoteInputAction::FocusField => {
                if self.state.remote_input.is_some() {
                    self.set_focused_widget(WidgetId::RemoteInputField);
                }
            }
            RemoteInputAction::Key(key) => {
                self.send_remote_input_key(key);
            }
            RemoteInputAction::Send => self.send_remote_input_text(),
            RemoteInputAction::Close => self.close_remote_input(),
        }
    }

    /// A press anywhere (DIP, any button) closes an open panel unless it lands
    /// on the panel or on its own reply button; the press itself is then
    /// handled as usual (spec §2.2).
    pub(crate) fn close_remote_input_on_press_outside(&mut self, x: f32, y: f32) {
        if self.state.remote_input.is_none() {
            return;
        }
        let inside = matches!(
            self.hit_test_at(x, y),
            Some(
                WidgetId::RemoteInputButton(_)
                    | WidgetId::RemoteInputPanel
                    | WidgetId::RemoteInputField
                    | WidgetId::RemoteInputKey(_)
                    | WidgetId::RemoteInputSend
                    | WidgetId::RemoteInputClose
            )
        );
        if !inside {
            self.close_remote_input();
        }
    }

    /// Open the panel for `tid`: only a remote terminal that shares its screen
    /// takes replies. The field gets the focus.
    pub(crate) fn open_remote_input(&mut self, tid: TerminalId) {
        if !self.remote_input_usable(tid) {
            return;
        }
        if self
            .state
            .remote_input
            .as_ref()
            .is_some_and(|p| p.tid == tid)
        {
            return;
        }
        self.state.remote_input = Some(RemoteInputPanel::new(tid));
        self.set_focused_widget(WidgetId::RemoteInputField);
        self.refresh_blink_tick_awake();
        self.remote_input_changed();
    }

    /// The panel or its field changed what is on screen: show the caret (a
    /// typed key restarts its blink), force a full frame (a macOS partial
    /// frame covers only a cursor cell or the body, never the panel) and
    /// repaint. A field edit is a local UI change that waits for no PTY echo.
    pub(crate) fn remote_input_changed(&mut self) {
        self.restart_blink(Instant::now());
        self.frame_policy.note_external_change();
        self.invalidate();
    }

    /// A blink tick while the panel is open: the field's caret flipped, so
    /// repaint everything (never the cursor-cell / body partial frame).
    pub(crate) fn repaint_remote_input_blink(&mut self) {
        self.frame_policy.note_external_change();
        self.invalidate();
    }

    /// Close the panel without sending: whatever is in the field is dropped.
    pub(crate) fn close_remote_input(&mut self) {
        if self.state.remote_input.is_none() {
            return;
        }
        // Focus leaves first so the field's composition is cancelled with it.
        if self.state.focused_widget == WidgetId::RemoteInputField {
            self.set_focused_widget(WidgetId::MainTerminal);
        }
        self.state.remote_input = None;
        // A modal opened over the field remembered it as the focus to restore.
        for w in &mut self.state.focus_before_modal {
            if *w == WidgetId::RemoteInputField {
                *w = WidgetId::MainTerminal;
            }
        }
        self.refresh_blink_tick_awake();
        self.remote_input_changed();
    }

    /// Whether `tid` may have the reply panel now: it is the active remote
    /// terminal, shares its screen, and no modal is open.
    fn remote_input_usable(&self, tid: TerminalId) -> bool {
        self.state.active_terminal == Some(tid)
            && self.state.remote.get(tid).is_some_and(|t| t.shares_screen)
            && self.state.modal_stack.is_empty()
    }

    /// Why a reply cannot be sent right now, if it cannot: the peer's noriba is
    /// too old, or its link is stale (the answer could never arrive).
    pub(crate) fn remote_input_blocked(&self) -> Option<ReplyBlocked> {
        reply_blocked(&self.state.remote, self.state.remote_input.as_ref()?)
    }

    pub(crate) fn send_remote_input_key(&mut self, key: InputKey) -> bool {
        self.send_remote_input_action(InputAction::Key(key))
    }

    /// Send the field's text. An empty field does nothing; the field is emptied
    /// only when the connection took the text (a failure leaves it to retry).
    pub(crate) fn send_remote_input_text(&mut self) {
        let Some(panel) = &self.state.remote_input else {
            return;
        };
        if panel.field.text.is_empty() {
            return;
        }
        if panel.field.text.len() > MAX_INPUT_TEXT {
            // The publisher would refuse it and the text would be lost: keep it.
            if let Some(panel) = &mut self.state.remote_input {
                panel.last_result = Some(ReplyStatus::Failed(ReplyFailure::TooLong));
            }
            self.invalidate();
            return;
        }
        let text = panel.field.text.clone();
        if self.send_remote_input_action(InputAction::Text(text))
            && let Some(panel) = &mut self.state.remote_input
        {
            panel.field.text.clear();
            panel.field.cursor_pos = 0;
            panel.field.selection = None;
            panel.field.scroll_offset_dip = 0.0;
        }
    }

    /// Hand `action` to the panel's peer under a fresh seq. Returns whether the
    /// connection took it (then the seq waits in `in_flight`); otherwise the
    /// panel shows `NoConnection`. Nothing happens while sending is blocked.
    fn send_remote_input_action(&mut self, action: InputAction) -> bool {
        if self.remote_input_blocked().is_some() {
            return false;
        }
        // An edit key the peer would not decode is never sent (#452).
        if let InputAction::Key(key) = &action
            && key.is_edit()
            && !self
                .state
                .remote_input
                .as_ref()
                .is_some_and(|p| edit_keys_supported(&self.state.remote, p))
        {
            return false;
        }
        let Some(tid) = self.state.remote_input.as_ref().map(|p| p.tid) else {
            return false;
        };
        // Phase A closes the panel, but keys of the same batch come first.
        if !self.remote_input_usable(tid) {
            return false;
        }
        let Some(terminal) = self.state.remote.get(tid) else {
            return false;
        };
        let (peer, remote_id) = (terminal.peer.clone(), terminal.remote_id);
        let Some(project) = self.state.remote.peer(&peer).map(|p| p.project) else {
            return false;
        };
        self.flush_viewer_fit();
        self.state.next_reply_seq += 1;
        let seq = self.state.next_reply_seq;
        let sent_text = match &action {
            InputAction::Text(t) => Some(t.clone()),
            _ => None,
        };
        let taken = match &mut self.remote_input_recorder {
            Some(rec) => {
                rec.sends.push((peer.clone(), seq, remote_id, action));
                rec.accept
            }
            None => self
                .messaging
                .get(&project)
                .is_some_and(|host| host.send_remote_input(&peer, seq, remote_id, action)),
        };
        if let Some(panel) = &mut self.state.remote_input {
            if taken {
                panel.in_flight.push((seq, Instant::now(), sent_text));
            } else {
                panel.last_result = Some(ReplyStatus::Failed(ReplyFailure::NoConnection));
            }
        }
        self.invalidate();
        taken
    }

    /// Phase A, last in `sync_remote_terminals`: close the panel when its
    /// terminal is no longer the active shared remote one or a modal opened,
    /// then time out every reply that stayed unanswered for `REPLY_TIMEOUT`.
    pub(crate) fn sync_remote_input_panel(&mut self, now: Instant) {
        let Some(tid) = self.state.remote_input.as_ref().map(|p| p.tid) else {
            return;
        };
        if !self.remote_input_usable(tid) {
            self.close_remote_input();
            return;
        }
        let Some(panel) = &mut self.state.remote_input else {
            return;
        };
        let (timed_out, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut panel.in_flight)
            .into_iter()
            .partition(|(_, at, _)| now.saturating_duration_since(*at) >= REPLY_TIMEOUT);
        panel.in_flight = waiting;
        if !timed_out.is_empty() {
            // It may or may not have arrived: give the text back to retry.
            for (_, _, text) in timed_out {
                if let Some(text) = text {
                    panel.restore_text(text);
                }
            }
            panel.last_result = Some(ReplyStatus::Unknown);
            self.frame_policy.note_external_change();
            self.invalidate();
        }
    }

    /// An `InputResult` for the panel's peer: settle that seq.
    pub(super) fn apply_remote_input_result(
        &mut self,
        peer: &PeerKey,
        seq: u64,
        outcome: InputOutcome,
    ) {
        self.settle_remote_input(peer, &[seq], ReplyStatus::from(outcome));
    }

    /// An `InputDropped` for the panel's peer: those seqs never got an answer.
    pub(super) fn apply_remote_input_dropped(&mut self, peer: &PeerKey, seqs: &[u64]) {
        self.settle_remote_input(peer, seqs, ReplyStatus::Failed(ReplyFailure::Disconnected));
    }

    /// Take `seqs` out of `in_flight` (an unknown seq, or another peer's, is
    /// ignored) and show `status` as the last settled reply.
    fn settle_remote_input(&mut self, peer: &PeerKey, seqs: &[u64], status: ReplyStatus) {
        let for_this_peer = self
            .state
            .remote_input
            .as_ref()
            .and_then(|p| self.state.remote.get(p.tid))
            .is_some_and(|t| &t.peer == peer);
        if !for_this_peer {
            return;
        }
        let Some(panel) = &mut self.state.remote_input else {
            return;
        };
        let (settled, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut panel.in_flight)
            .into_iter()
            .partition(|(s, _, _)| seqs.contains(s));
        panel.in_flight = waiting;
        if !settled.is_empty() {
            // Only a delivered reply is gone for good; any other ending
            // puts the text back (spec 2.2) unless the user typed since.
            if status != ReplyStatus::Delivered {
                for (_, _, text) in settled {
                    if let Some(text) = text {
                        panel.restore_text(text);
                    }
                }
            }
            panel.last_result = Some(status);
            self.invalidate();
        }
    }

    /// Test seam: record every remote-input send as `(peer, seq, remote
    /// terminal, action)` instead of calling the host, and answer `accept`
    /// as the host's hand-over result. Inert until a test calls it.
    #[doc(hidden)]
    pub fn test_record_remote_input_sends(&mut self, accept: bool) {
        match &mut self.remote_input_recorder {
            Some(r) => r.accept = accept,
            None => {
                self.remote_input_recorder = Some(SendRecorder {
                    accept,
                    sends: Vec::new(),
                });
            }
        }
    }

    /// Test seam: open the panel for `tid` (as a click on the reply button).
    #[doc(hidden)]
    pub fn test_open_remote_input(&mut self, tid: TerminalId) {
        self.open_remote_input(tid);
    }

    /// Test seam: type `text` into the open panel's focused field.
    #[doc(hidden)]
    pub fn test_type_into_remote_input(&mut self, text: &str) {
        for ch in text.chars() {
            self.remote_input_char(ch);
        }
    }

    /// Test seam: press a key button of the open panel.
    #[doc(hidden)]
    pub fn test_send_remote_input_key(&mut self, key: InputKey) {
        self.send_remote_input_key(key);
    }

    /// Test seam: press the panel's send button.
    #[doc(hidden)]
    pub fn test_send_remote_input_text(&mut self) {
        self.send_remote_input_text();
    }

    /// Test seam: the sends recorded since `test_record_remote_input_sends`.
    #[doc(hidden)]
    pub fn test_remote_input_sends(&self) -> Vec<RecordedSend> {
        self.remote_input_recorder
            .as_ref()
            .map(|r| r.sends.clone())
            .unwrap_or_default()
    }
}
