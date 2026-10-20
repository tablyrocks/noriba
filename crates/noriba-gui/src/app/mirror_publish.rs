//! Phase A of the mirror publisher (#87): what this app tells the viewers
//! that subscribed to a project's `MessagingHost`.
//!
//! Terminal list changes and screen changes are detected here, on the UI
//! thread, and handed to the host, whose publisher threads diff per
//! subscriber and write. Nothing here blocks.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use noriba_messaging::mirror::{
    TerminalState, TerminalUuid, Wait, WireCursor, WireStatus, cursor_style_to_wire,
};

use super::{App, DeadlineKind};
use crate::messaging::mirror_publish::ScreenSnapshot;
use crate::session::Session;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::TerminalStatus;
use crate::state::session_status::SessionStatus;

/// A screen goes out at most this often per terminal.
pub const MIRROR_MIN_INTERVAL: Duration = Duration::from_millis(100);

/// The wire id of a terminal.
fn uuid_of(tid: TerminalId) -> TerminalUuid {
    tid.into_uuid().into_bytes()
}

/// The live screen of `session` as the publisher takes it (the viewport's
/// scroll position does not matter).
pub fn snapshot_of(session: &Session, id: TerminalUuid) -> ScreenSnapshot {
    let terminal = session.terminal();
    let cursor = terminal.cursor();
    ScreenSnapshot {
        id,
        generation: session.content_generation(),
        cols: session.cols(),
        lines: session.rows(),
        rows: terminal.live_rows().cloned().collect(),
        cursor: WireCursor {
            col: cursor.col,
            row: cursor.row,
            visible: terminal.cursor_visible(),
            style: cursor_style_to_wire(session.cursor_style()),
        },
    }
}

fn wire_status(status: &SessionStatus) -> WireStatus {
    match status {
        SessionStatus::Unknown => WireStatus::Unknown,
        SessionStatus::Idle => WireStatus::Idle,
        SessionStatus::Running { .. } => WireStatus::Running,
        SessionStatus::Finished { .. } => WireStatus::Finished,
    }
}

impl App {
    /// Publish terminal state and screens to every host that has viewers.
    ///
    /// Invariant: `publish_terminals`, `publish_gone` and `publish_screen`
    /// are called only from the UI thread (Phase A); the publisher does not
    /// reorder across threads otherwise.
    ///
    /// A host with no viewers publishes nothing and forgets what it sent, so
    /// the next viewer starts from a full publish.
    pub(crate) fn sync_mirror_publish(&mut self, now: Instant) {
        let waiting: HashSet<TerminalId> = self
            .state
            .attention
            .iter()
            .filter(|(_, a)| a.is_waiting())
            .map(|(t, _)| *t)
            .collect();
        // A text belongs to the wait it arrived with.
        self.last_wait_text.retain(|t, _| waiting.contains(t));

        let pids: Vec<ProjectId> = self.messaging.keys().copied().collect();
        for pid in pids {
            let Some(host) = self.messaging.get(&pid) else {
                continue;
            };
            let viewers = host.viewers();
            let joined: Vec<(TerminalId, bool)> = host
                .joined()
                .map(|(t, info)| (t, info.share_screen))
                .collect();
            if viewers == 0 {
                self.mirror_seen.remove(&pid);
                for (tid, _) in &joined {
                    self.mirror_forget(*tid);
                }
                continue;
            }
            let wants = host.mirror_wants();

            // A new viewer or a new want must get a screen even when the
            // generation did not move.
            let grew = self
                .mirror_seen
                .get(&pid)
                .is_none_or(|(v, w)| viewers > *v || !wants.is_subset(w));
            if grew {
                for (tid, _) in &joined {
                    self.mirror_last_screen.remove(tid);
                }
            }
            self.mirror_seen.insert(pid, (viewers, wants.clone()));

            // Wait epochs: one per entry into the waiting state.
            for (tid, share) in &joined {
                if waiting.contains(tid) {
                    if !self.mirror_wait_epochs.contains_key(tid) {
                        self.mirror_epoch_seq += 1;
                        let text = share
                            .then(|| self.last_wait_text.get(tid).cloned())
                            .flatten();
                        self.mirror_wait_epochs
                            .insert(*tid, (self.mirror_epoch_seq, text));
                    }
                } else {
                    self.mirror_wait_epochs.remove(tid);
                }
            }

            let mut all: Vec<(TerminalId, TerminalState)> = Vec::new();
            let mut changed = false;
            for (tid, _) in &joined {
                match self.terminal_state_of(*tid, now) {
                    Some(state) => {
                        let same = self
                            .mirror_last_state
                            .get(tid)
                            .is_some_and(|prev| prev.same_except_age(&state));
                        changed |= !same;
                        all.push((*tid, state));
                    }
                    None => changed |= self.mirror_last_state.remove(tid).is_some(),
                }
            }
            if changed {
                all.sort_by_key(|(_, s)| s.id);
                for (tid, s) in &all {
                    self.mirror_last_state.insert(*tid, s.clone());
                }
                if let Some(host) = self.messaging.get(&pid) {
                    host.publish_terminals(all.into_iter().map(|(_, s)| s).collect());
                }
            }

            let mut retry_at: Option<Instant> = None;
            for (tid, share) in &joined {
                let id = uuid_of(*tid);
                if !*share || !wants.contains(&id) {
                    continue;
                }
                let Some(session) = self.sessions.get(tid) else {
                    continue;
                };
                let generation = session.content_generation();
                let last = self.mirror_last_screen.get(tid).copied();
                if last.is_some_and(|(g, _)| g == generation) {
                    continue;
                }
                if let Some((_, at)) = last
                    && now.saturating_duration_since(at) < MIRROR_MIN_INTERVAL
                {
                    let due = at + MIRROR_MIN_INTERVAL;
                    retry_at = Some(retry_at.map_or(due, |r| r.min(due)));
                    continue;
                }
                let snapshot = Arc::new(snapshot_of(session, id));
                if let Some(host) = self.messaging.get(&pid) {
                    host.publish_screen(snapshot);
                }
                self.mirror_last_screen.insert(*tid, (generation, now));
            }
            if let Some(at) = retry_at {
                self.arm_frame_deadline(DeadlineKind::Mirror, at);
            }
        }
    }

    /// What the viewers see of `tid`: `None` when its spec or session is gone
    /// or it has not joined. Reads the wait epoch `sync_mirror_publish` keeps;
    /// `age_ms` is measured at `now`.
    pub(crate) fn terminal_state_of(&self, tid: TerminalId, now: Instant) -> Option<TerminalState> {
        let spec = self.state.find_terminal(tid)?;
        let session = self.sessions.get(&tid)?;
        let info = self.messaging.values().find_map(|h| h.get_info(tid))?;
        let status = if matches!(spec.status, TerminalStatus::Dead { .. }) {
            WireStatus::Dead
        } else {
            wire_status(session.status())
        };
        let waiting = self
            .state
            .attention
            .get(&tid)
            .and_then(|a| a.waiting_since())
            .zip(self.mirror_wait_epochs.get(&tid))
            .map(|(since, (epoch, text))| Wait {
                epoch: *epoch,
                age_ms: now.saturating_duration_since(since).as_millis() as u64,
                text: text.clone(),
            });
        Some(TerminalState {
            id: uuid_of(tid),
            name: spec.display_name(),
            role: info.role.clone(),
            cols: session.cols(),
            lines: session.rows(),
            status,
            waiting,
            shares_screen: info.share_screen,
        })
    }

    /// Drop everything remembered about what `tid` last published.
    fn mirror_forget(&mut self, tid: TerminalId) {
        self.mirror_last_state.remove(&tid);
        self.mirror_last_screen.remove(&tid);
        self.mirror_wait_epochs.remove(&tid);
        self.last_wait_text.remove(&tid);
    }

    /// `tid` is about to leave messaging (`msg leave`, or its terminal
    /// closes): tell the viewers of its host, then forget it. Call before
    /// `MessagingHost::leave`.
    pub(super) fn mirror_terminal_left(&mut self, tid: TerminalId) {
        for host in self.messaging.values() {
            if host.get_info(tid).is_some() {
                host.publish_gone(uuid_of(tid));
            }
        }
        self.mirror_forget(tid);
    }

    /// Test-only: put `tid` into the waiting state as a notification would,
    /// with `text` as the notification's text.
    #[doc(hidden)]
    pub fn test_set_waiting(&mut self, tid: TerminalId, text: Option<&str>) {
        use crate::attention::{Attention, AttentionSource};
        self.state.attention.insert(
            tid,
            Attention::Waiting {
                since: Instant::now(),
                source: AttentionSource::Notification,
            },
        );
        if let Some(t) = text {
            self.last_wait_text.insert(tid, t.to_string());
        }
    }
}
