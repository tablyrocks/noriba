//! v0.4.23: the App side of the attention state (spec §2.6, §3.5).

use std::time::Instant;

use super::App;
use crate::attention::{Attention, AttentionChange};
use crate::state::ids::TerminalId;
use crate::state::project::TerminalStatus;

impl App {
    /// Phase A's notification syncs, in order (spec §2.6). `render` and
    /// the test seam both call this one function.
    pub(super) fn run_notification_syncs(&mut self) {
        let finished = self.sync_shell_integration_events_inner();
        let session_bells = self.take_session_bells();
        // Before this frame's cues: a cue arriving as the user looks stays.
        self.acknowledge_newly_seen_wait();
        let mut texts = self.sync_attention_events(&session_bells, &finished);
        // #87: wait texts of remote terminals, queued by `sync_remote_terminals`.
        texts.append(&mut self.remote_texts);
        self.dispatch_bells(&session_bells);
        self.sync_focus_reports();
        // v0.5.2: last, once `AppState::attention` is final for the frame.
        self.sync_os_notifications(&texts);
    }

    /// A terminal that became looked at since the last sync (it became
    /// active while the window is focused, or the window came back with it
    /// active) has had its wait noticed: back to the plain idle look
    /// (2026-10-07). Being looked at is not enough: a wait that starts on
    /// the terminal already in front of the user stays until input or the
    /// agent moves on.
    fn acknowledge_newly_seen_wait(&mut self) {
        let seen = self
            .window_active_for_notify()
            .then_some(self.state.active_terminal)
            .flatten();
        let newly_seen = seen.filter(|s| self.attention_seen != Some(*s));
        self.attention_seen = seen;
        let Some(tid) = newly_seen else {
            return;
        };
        self.acknowledge_wait(tid);
    }

    /// The wait of `tid` has been answered or noticed: back to the plain idle
    /// look (what `acknowledge_newly_seen_wait` does for the terminal in front;
    /// v0.5.17 also uses it for a delivered remote reply, because
    /// `note_user_input` leaves a title-driven wait alone).
    pub(in crate::app) fn acknowledge_wait(&mut self, tid: TerminalId) {
        if let Some(session) = self.sessions.get_mut(&tid)
            && session.acknowledge_attention() == Some(AttentionChange::Exited)
        {
            self.state.attention.remove(&tid);
            self.invalidate();
        }
    }

    /// Feed every live session's tracker and mirror the changes into
    /// `AppState::attention`. Dead sessions stay in `sessions` after the
    /// reap, so they are skipped explicitly.
    pub(super) fn sync_attention_events(
        &mut self,
        session_bells: &[(TerminalId, u64)],
        finished: &[TerminalId],
    ) -> Vec<(TerminalId, crate::os_notify::NotificationText)> {
        let mut texts = Vec::new();
        let now = Instant::now();
        let window_active = self.window_active_for_notify();
        let mut entered = false;
        // #148: a change of a background terminal waits for the ambient tick.
        let mut changed = false;
        let mut changed_background = false;
        let tids: Vec<TerminalId> = self.sessions.keys().copied().collect();
        for tid in tids {
            let alive = self
                .state
                .find_terminal(tid)
                .is_some_and(|t| t.status == TerminalStatus::Alive);
            let Some(session) = self.sessions.get_mut(&tid) else {
                continue;
            };
            if !alive {
                session.discard_notifications();
                continue;
            }
            let bells = session_bells
                .iter()
                .find(|(t, _)| *t == tid)
                .map_or(0, |(_, n)| *n);
            let change = session.observe_attention(bells, finished.contains(&tid), now);
            if let Some(text) = session.take_notification_text() {
                texts.push((tid, text));
            }
            let current_attention = session.attention_state();
            let prev_kind = self
                .state
                .attention
                .get(&tid)
                .and_then(Attention::wait_kind);
            // #129: a kind change inside one wait is a new cue; without a new
            // text this frame the old wait text is stale and is dropped.
            if prev_kind.is_some()
                && current_attention.is_waiting()
                && prev_kind != current_attention.wait_kind()
            {
                entered = true;
                if !texts.iter().any(|(t, _)| *t == tid) {
                    self.last_wait_text.remove(&tid);
                }
            }
            if current_attention.is_waiting()
                && self.state.attention.get(&tid) != Some(&current_attention)
            {
                self.state.attention.insert(tid, current_attention);
                if Some(tid) == self.state.active_terminal {
                    changed = true;
                } else {
                    changed_background = true;
                }
            }
            match change {
                Some(AttentionChange::Entered) => {
                    entered = true;
                    if Some(tid) == self.state.active_terminal {
                        changed = true;
                    } else {
                        changed_background = true;
                    }
                }
                Some(AttentionChange::Exited) => {
                    self.state.attention.remove(&tid);
                    if Some(tid) == self.state.active_terminal {
                        changed = true;
                    } else {
                        changed_background = true;
                    }
                }
                None => {}
            }
        }
        for (tid, text) in &texts {
            if let Some(t) = text.body.clone().or_else(|| text.title.clone()) {
                self.last_wait_text.insert(*tid, t);
            }
        }
        if entered && !window_active {
            self.flash_taskbar_for_notify();
        }
        if changed {
            self.invalidate();
        } else if changed_background {
            self.request_ambient_frame();
        }
        texts
    }

    /// Send `ESC[I` / `ESC[O` to every live session that enabled DECSET
    /// 1004 and whose focus changed (spec §2.3). A session has focus when
    /// the window is focused and it is the active terminal; modals do not
    /// change it. Each report is one `send`, so ConPTY's win32-input-mode
    /// tail handling never splits it.
    pub(super) fn sync_focus_reports(&mut self) {
        let window_focused = self.state.window_state.focused;
        let active = self.state.active_terminal;
        for (tid, session) in self.sessions.iter_mut() {
            let alive = self
                .state
                .find_terminal(*tid)
                .is_some_and(|t| t.status == TerminalStatus::Alive);
            if !alive {
                continue;
            }
            let focused = window_focused && active == Some(*tid);
            if let Some(bytes) = session.focus_report_if_changed(focused)
                && let Err(err) = session.send(bytes)
            {
                tracing::warn!(?err, ?tid, "failed to send a focus report");
            }
        }
    }

    /// `Ctrl+Shift+J` / `⌘J` (spec §3.6): activate the next waiting
    /// terminal in any project. Returns whether the active terminal changed.
    pub fn jump_to_next_waiting(&mut self) -> bool {
        let waiting = self.state.waiting_terminals();
        let Some(target) = crate::attention::next_waiting(&waiting, self.state.active_terminal)
        else {
            return false;
        };
        self.set_active_terminal(target);
        true
    }

    /// The user sent input to `tid` (keys, IME commit, paste / drop, a
    /// mouse press reported to a mouse app). Ends a wait of any source
    /// unless the terminal's current title still classifies as waiting
    /// (spec §2.6, `AttentionTracker::user_input`). Not called for wheel reports, DSR / CPR replies,
    /// focus reports or shortcuts.
    pub(super) fn note_user_input(&mut self, tid: TerminalId) {
        let Some(session) = self.sessions.get_mut(&tid) else {
            return;
        };
        if session.note_user_input() == Some(AttentionChange::Exited) {
            self.state.attention.remove(&tid);
            self.invalidate();
        }
    }
}
