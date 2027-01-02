//! Phase A of the remote-input publisher (v0.5.17): replies typed on a viewing
//! machine are checked, injected into the named terminal's PTY, and answered.
//!
//! The host's join table is the authority on which terminals may take a
//! reply. The wait the reply answers is acknowledged, because
//! `note_user_input` leaves a title-driven wait (Claude Code's star) alone:
//! here for a key, and for a text when its paste is written
//! (`sync_deliveries`), which the input hold may delay (#438).

use std::time::Instant;

use noriba_messaging::mirror::{InputAction, InputKey, InputOutcome};

use super::App;
use super::deliveries::Enqueued;
use super::delivery_queue::{Delivery, DeliverySource};
use crate::messaging::remote_input::{IncomingInput, clean_reply_text, key_event_for};
use crate::state::ids::ProjectId;
use crate::state::project::TerminalStatus;

impl App {
    /// Drain the queued replies of every host, apply each and answer it:
    /// exactly one `InputResult` per input.
    pub(crate) fn sync_remote_input(&mut self) {
        let pids: Vec<ProjectId> = self.messaging.keys().copied().collect();
        for pid in pids {
            let inputs = match self.messaging.get(&pid) {
                Some(host) => host.take_remote_inputs(),
                None => continue,
            };
            for input in inputs {
                // Typed under an epoch that has ended since: nothing is applied or answered under the old
                // credential, and the input is counted (spec 5.7).
                if let Some(host) = self.messaging.get(&pid)
                    && input.epoch != host.guard().live_epoch()
                {
                    host.guard().add_epoch_discards(1);
                    continue;
                }
                let outcome = self.apply_remote_input(pid, &input);
                if let Some(host) = self.messaging.get(&pid) {
                    host.reply_remote_input(input.subscriber, input.seq, outcome);
                }
            }
        }
    }

    /// Check `input` (spec 2.3: joined with this exact id, one of our own
    /// terminals, sharing its screen, alive) and inject it.
    pub(in crate::app) fn apply_remote_input(
        &mut self,
        pid: ProjectId,
        input: &IncomingInput,
    ) -> InputOutcome {
        let joined = self.messaging.get(&pid).and_then(|host| {
            host.joined()
                .find(|(tid, _)| tid.into_uuid().as_bytes() == &input.terminal)
                .map(|(tid, info)| (tid, info.share_screen))
        });
        let Some((tid, shares)) = joined else {
            return InputOutcome::NotJoined;
        };
        let Some(spec) = self.state.find_terminal(tid) else {
            return InputOutcome::NotJoined;
        };
        if !shares {
            return InputOutcome::NotJoined;
        }
        if spec.status != TerminalStatus::Alive || !self.sessions.contains_key(&tid) {
            return InputOutcome::NotRunning;
        }
        // #479: this viewer operates the terminal now; its size comes before its input.
        self.note_viewer_operated(tid, input.instance, Instant::now());

        let (kind, len, outcome) = match &input.action {
            InputAction::Key(key @ (InputKey::ScrollUp | InputKey::ScrollDown)) => {
                let outcome = if let Some(session) = self.sessions.get_mut(&tid) {
                    let rows = session.rows() as i32;
                    let delta = if *key == InputKey::ScrollUp {
                        rows
                    } else {
                        -rows
                    };
                    session.scroll_by(delta);
                    if self.state.active_terminal == Some(tid) {
                        self.invalidate();
                    }
                    InputOutcome::Delivered
                } else {
                    InputOutcome::NotRunning
                };
                ("scroll", 1, outcome)
            }
            InputAction::Key(key) => {
                // A viewer paging through a transcript types nothing: it must not
                // hold the terminal's deliveries (#438).
                let sent = if matches!(key, InputKey::PageUp | InputKey::PageDown) {
                    self.send_page_key_to(tid, key_event_for(*key))
                } else {
                    self.send_viewer_key_to(tid, key_event_for(*key), input.subscriber)
                };
                let outcome = if sent.sent {
                    InputOutcome::Delivered
                } else {
                    InputOutcome::NotRunning
                };
                if sent.sent && self.state.active_terminal == Some(tid) {
                    self.schedule_frame_after_key(sent);
                }
                ("key", 1, outcome)
            }
            InputAction::Text(text) => {
                let outcome = match clean_reply_text(text) {
                    None => InputOutcome::Refused,
                    Some(clean) => {
                        // The panel sends text only as a reply, so nothing this viewer
                        // typed with its keys is taken to wait: they do not hold this
                        // reply or what queued behind them (#438). Up, Tab or an
                        // interrupt can still bring text back (spec 5.8).
                        if let Some(session) = self.sessions.get_mut(&tid) {
                            session.forget_viewer_input(input.subscriber);
                        }
                        // Enter goes after the closing bracket, never inside it,
                        // and as its own write `enter_delay` later (#288).
                        let delivery = Delivery {
                            text: clean,
                            enter: true,
                            allow_newlines: false,
                            source: DeliverySource::RemoteReply,
                        };
                        match self.enqueue_delivery(tid, delivery) {
                            Enqueued::Queued => {
                                if self.state.active_terminal == Some(tid) {
                                    self.schedule_frame_after_key(super::KeySent {
                                        sent: true,
                                        local_change: false,
                                    });
                                }
                                InputOutcome::Delivered
                            }
                            Enqueued::NotRunning => InputOutcome::NotRunning,
                            Enqueued::Full => InputOutcome::Refused,
                        }
                    }
                };
                ("text", text.len(), outcome)
            }
        };
        // A text is acknowledged when it is written, not here.
        let answers_now = matches!(
            &input.action,
            InputAction::Key(key) if !matches!(
                key,
                InputKey::PageUp | InputKey::PageDown | InputKey::ScrollUp | InputKey::ScrollDown
            )
        );
        if outcome == InputOutcome::Delivered && answers_now {
            self.acknowledge_wait(tid);
        }
        // Length only: the reply text never reaches a log.
        tracing::info!(
            host = %input.host,
            terminal = %short_id(&input.terminal),
            kind,
            len,
            ?outcome,
            "remote input"
        );
        outcome
    }
}

fn short_id(id: &[u8; 16]) -> String {
    id[..4].iter().map(|b| format!("{b:02x}")).collect()
}
