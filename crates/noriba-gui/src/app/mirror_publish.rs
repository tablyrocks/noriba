//! Phase A of the mirror publisher (#87): what this app tells the viewers
//! that subscribed to a project's `MessagingHost`.
//!
//! Terminal list, screen and sidebar list (#474) changes are detected here, on
//! the UI thread, and handed to the host, whose publisher threads diff per
//! subscriber and write. Nothing here blocks.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use noriba_gallery::widgets::WaitKind;
use noriba_messaging::mirror::{
    TerminalState, TerminalUuid, Wait, WaitKinds, WireCursor, WireList, WireStatus, WireWaitKind,
    cursor_style_to_wire,
};

use super::{App, DeadlineKind};
use crate::attention::{Attention, AttentionSource};
use crate::messaging::mirror_publish::ScreenSnapshot;
use crate::session::Session;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::TerminalStatus;
use crate::state::session_status::{RunBy, SessionStatus};

/// A screen goes out at most this often per terminal.
pub const MIRROR_MIN_INTERVAL: Duration = Duration::from_millis(100);

/// The wire id of a terminal.
fn uuid_of(tid: TerminalId) -> TerminalUuid {
    tid.into_uuid().into_bytes()
}

/// The screen of `session` as the publisher takes it. When the session is
/// scrolled into history, the visible rows are captured and the cursor is
/// hidden; otherwise live rows are captured with the live cursor visibility.
pub fn snapshot_of(session: &Session, id: TerminalUuid) -> ScreenSnapshot {
    let terminal = session.terminal();
    let cursor = terminal.cursor();
    let (rows, visible) = if session.is_scrolled() {
        (
            (0..session.rows())
                .filter_map(|r| terminal.visible_row(r).cloned())
                .collect(),
            false,
        )
    } else {
        (
            terminal.live_rows().cloned().collect(),
            terminal.cursor_visible(),
        )
    };
    ScreenSnapshot {
        id,
        generation: session.content_generation(),
        cols: session.cols(),
        lines: session.rows(),
        rows,
        cursor: WireCursor {
            col: cursor.col,
            row: cursor.row,
            visible,
            style: cursor_style_to_wire(session.cursor_style()),
        },
    }
}

fn wire_status(status: &SessionStatus) -> WireStatus {
    match status {
        SessionStatus::Unknown => WireStatus::Unknown,
        SessionStatus::Idle => WireStatus::Idle,
        SessionStatus::Running {
            by: RunBy::Agent, ..
        } => WireStatus::AgentWorking,
        SessionStatus::Running {
            by: RunBy::Process, ..
        } => WireStatus::Running,
        SessionStatus::Finished { .. } => WireStatus::Finished,
    }
}

/// The kind a viewer sees for `attention`: only an OSC 7501 wait names its
/// kind; every other wait (title, bell, notification) has none on the wire.
pub(crate) fn wire_wait_kind(attention: &Attention) -> Option<WireWaitKind> {
    match attention {
        Attention::Waiting {
            source: AttentionSource::Osc7501,
            kind,
            ..
        } => Some(match kind {
            WaitKind::Permission => WireWaitKind::Permission,
            WaitKind::Question => WireWaitKind::Question,
            WaitKind::Auth => WireWaitKind::Auth,
            WaitKind::Done => WireWaitKind::Done,
            WaitKind::Error => WireWaitKind::Error,
        }),
        _ => None,
    }
}

impl App {
    /// Publish terminal state and screens to every host that has viewers, and sidebar lists to every host.
    ///
    /// Invariant: `publish_terminals`, `publish_gone`, `publish_screen` and `publish_list`
    /// are called only from the UI thread (Phase A); the publisher does not
    /// reorder across threads otherwise.
    ///
    /// A host with no viewers is still given the terminal list when it changes (the publisher keeps the last list
    /// for the next subscriber and sends it once on registration, empty when there is no terminal), but no screens;
    /// wait epochs and texts stay with the wait. A screen is published only
    /// when the generation moved (at most every `MIRROR_MIN_INTERVAL`); the
    /// publisher replays its cached screen to a subscriber that newly wants one.
    ///
    /// #474: the sidebar list of every terminal that shares its screen is handed over, viewers or not, when its
    /// revision differs from the publisher's own record; nothing about it is remembered here.
    pub(crate) fn sync_mirror_publish(&mut self, now: Instant) {
        let waiting: HashSet<TerminalId> = self
            .state
            .attention
            .iter()
            .filter(|(_, a)| a.is_waiting())
            .map(|(t, _)| *t)
            .collect();
        // A text and an epoch belong to the wait they arrived with, whether
        // or not anyone watches: a viewer that reconnects mid-wait sees the
        // same epoch (no second notification) and the same text.
        self.last_wait_text.retain(|t, _| waiting.contains(t));
        self.mirror_wait_epochs.retain(|t, _| waiting.contains(t));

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
            let wants = if viewers == 0 {
                // The list is still handed to the publisher (it keeps the last one for the next subscriber, and
                // sends it once on registration); screens start over for the next viewer.
                for (tid, _) in &joined {
                    self.mirror_last_screen.remove(tid);
                }
                HashSet::new()
            } else {
                host.mirror_wants()
            };

            // Wait epochs: one per entry into the waiting state. The text is
            // not frozen with it: it is read fresh when the state is built.
            for (tid, _) in &joined {
                if waiting.contains(tid) && !self.mirror_wait_epochs.contains_key(tid) {
                    self.mirror_epoch_seq += 1;
                    self.mirror_wait_epochs.insert(*tid, self.mirror_epoch_seq);
                }
            }

            let mut all: Vec<(TerminalId, TerminalState)> = Vec::new();
            let mut kinds: Vec<(TerminalId, WireWaitKind)> = Vec::new();
            let mut changed = false;
            for (tid, _) in &joined {
                match self.terminal_state_of(*tid, now) {
                    Some(state) => {
                        let kind = self.state.attention.get(tid).and_then(wire_wait_kind);
                        let same = self
                            .mirror_last_state
                            .get(tid)
                            .is_some_and(|prev| prev.same_except_age(&state))
                            && kind == self.mirror_last_kinds.get(tid).copied();
                        changed |= !same;
                        if let Some(kind) = kind {
                            kinds.push((*tid, kind));
                        }
                        all.push((*tid, state));
                    }
                    None => {
                        changed |= self.mirror_last_state.remove(tid).is_some();
                        self.mirror_last_kinds.remove(tid);
                    }
                }
            }
            if changed {
                all.sort_by_key(|(_, s)| s.id);
                kinds.sort_by_key(|(t, _)| uuid_of(*t));
                for (tid, s) in &all {
                    self.mirror_last_state.insert(*tid, s.clone());
                    self.mirror_last_kinds.remove(tid);
                }
                for (tid, kind) in &kinds {
                    self.mirror_last_kinds.insert(*tid, *kind);
                }
                let wire_kinds: WaitKinds =
                    kinds.into_iter().map(|(t, k)| (uuid_of(t), k)).collect();
                if let Some(host) = self.messaging.get(&pid) {
                    host.publish_terminals(all.into_iter().map(|(_, s)| s).collect(), wire_kinds);
                }
            }

            // #474: only the title and the shown text of each row leave this function.
            for (tid, share) in &joined {
                if !*share {
                    continue;
                }
                let Some(host) = self.messaging.get(&pid) else {
                    continue;
                };
                let list = self.state.lists.get(*tid).filter(|l| !l.rows.is_empty());
                let id = uuid_of(*tid);
                if list.map(|l| l.rev) == host.mirror_list_rev(id) {
                    continue;
                }
                let wire = list.map(|l| {
                    let labels = l.rows.iter().map(|row| row.label.clone()).collect();
                    let title = l.title.clone();
                    (l.rev, WireList { title, labels })
                });
                host.publish_list(id, wire);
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
        } else if session.is_osc7501_idle() {
            WireStatus::AgentIdle
        } else {
            wire_status(session.status())
        };
        let waiting = self
            .state
            .attention
            .get(&tid)
            .and_then(|a| a.waiting_since())
            .zip(self.mirror_wait_epochs.get(&tid))
            .map(|(since, epoch)| Wait {
                epoch: *epoch,
                age_ms: now.saturating_duration_since(since).as_millis() as u64,
                text: info
                    .share_screen
                    .then(|| self.last_wait_text.get(&tid).cloned())
                    .flatten(),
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

    /// Forget the list state last handed to a publisher, so the next pass hands it again (a host was installed).
    pub(super) fn mirror_forget_published(&mut self, tid: TerminalId) {
        self.mirror_last_state.remove(&tid);
        self.mirror_last_kinds.remove(&tid);
    }

    /// Drop everything remembered about what `tid` last published.
    fn mirror_forget(&mut self, tid: TerminalId) {
        self.mirror_last_state.remove(&tid);
        self.mirror_last_screen.remove(&tid);
        self.mirror_wait_epochs.remove(&tid);
        self.mirror_last_kinds.remove(&tid);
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
        self.state.attention.insert(
            tid,
            Attention::Waiting {
                since: Instant::now(),
                source: AttentionSource::Notification,
                kind: WaitKind::Permission,
            },
        );
        if let Some(t) = text {
            self.last_wait_text.insert(tid, t.to_string());
        }
    }

    /// Test-only: put `tid` into an OSC 7501 wait of `kind`, with `text` as
    /// its text. A wait already in progress keeps its `since`, as the tracker does.
    #[doc(hidden)]
    pub fn test_set_waiting_osc7501(
        &mut self,
        tid: TerminalId,
        kind: WaitKind,
        text: Option<&str>,
    ) {
        let since = self
            .state
            .attention
            .get(&tid)
            .and_then(|a| a.waiting_since())
            .unwrap_or_else(Instant::now);
        self.state.attention.insert(
            tid,
            Attention::Waiting {
                since,
                source: AttentionSource::Osc7501,
                kind,
            },
        );
        if let Some(t) = text {
            self.last_wait_text.insert(tid, t.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_status_maps_agent_to_agent_working() {
        let running = |by| SessionStatus::Running {
            command: None,
            start: Instant::now(),
            by,
        };
        assert_eq!(
            wire_status(&running(RunBy::Agent)),
            WireStatus::AgentWorking
        );
        assert_eq!(wire_status(&running(RunBy::Process)), WireStatus::Running);
    }
}
