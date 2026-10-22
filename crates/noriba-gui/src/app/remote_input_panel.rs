//! v0.5.17: the viewing side of remote input - opening and closing the reply
//! panel, handing replies to the peer's connection, and settling each one by
//! its seq (an `InputResult`, an `InputDropped`, or `REPLY_TIMEOUT`).

use std::time::Instant;

use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome, MAX_INPUT_TEXT, TerminalUuid};

use super::App;
use crate::messaging::mirror_watch::PeerKey;
use crate::state::ids::TerminalId;
use crate::state::remote::LinkState;
use crate::state::remote_input::{
    REPLY_TIMEOUT, RemoteInputPanel, ReplyBlocked, ReplyFailure, ReplyStatus,
};
use crate::widget_id::WidgetId;

/// One recorded send: `(peer, seq, remote terminal, action)`.
pub type RecordedSend = (PeerKey, u64, TerminalUuid, InputAction);

/// The test seam behind `App::test_record_remote_input_sends`.
#[derive(Debug)]
pub struct SendRecorder {
    accept: bool,
    sends: Vec<RecordedSend>,
}

impl App {
    /// Open the panel for `tid`: only a remote terminal that shares its screen
    /// takes replies. The field gets the focus.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "v0.5.17 Task 7 wires the panel's controls")
    )]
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
        self.invalidate();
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
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "v0.5.17 Task 7 wires the panel's controls")
    )]
    pub(crate) fn remote_input_blocked(&self) -> Option<ReplyBlocked> {
        let panel = self.state.remote_input.as_ref()?;
        let terminal = self.state.remote.get(panel.tid)?;
        let peer = self.state.remote.peer(&terminal.peer)?;
        if !peer.accepts_input() {
            Some(ReplyBlocked::OldPeer)
        } else if peer.link == LinkState::Stale {
            Some(ReplyBlocked::Stale)
        } else {
            None
        }
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "v0.5.17 Task 7 wires the panel's controls")
    )]
    pub(crate) fn send_remote_input_key(&mut self, key: InputKey) {
        self.send_remote_input_action(InputAction::Key(key));
    }

    /// Send the field's text. An empty field does nothing; the field is emptied
    /// only when the connection took the text (a failure leaves it to retry).
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "v0.5.17 Task 7 wires the panel's controls")
    )]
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
                panel.last_result = Some(ReplyStatus::Failed(ReplyFailure::Refused));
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
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "v0.5.17 Task 7 wires the panel's controls")
    )]
    fn send_remote_input_action(&mut self, action: InputAction) -> bool {
        if self.remote_input_blocked().is_some() {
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
        self.state.next_reply_seq += 1;
        let seq = self.state.next_reply_seq;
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
                panel.in_flight.push((seq, Instant::now()));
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
        let before = panel.in_flight.len();
        panel
            .in_flight
            .retain(|(_, at)| now.saturating_duration_since(*at) < REPLY_TIMEOUT);
        if panel.in_flight.len() != before {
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
        let before = panel.in_flight.len();
        panel.in_flight.retain(|(s, _)| !seqs.contains(s));
        if panel.in_flight.len() != before {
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

    /// Test seam: the sends recorded since `test_record_remote_input_sends`.
    #[doc(hidden)]
    pub fn test_remote_input_sends(&self) -> Vec<RecordedSend> {
        self.remote_input_recorder
            .as_ref()
            .map(|r| r.sends.clone())
            .unwrap_or_default()
    }
}
