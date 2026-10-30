//! #155: looking at a remote terminal acknowledges its wait on the publisher.
//!
//! Publisher side (Phase A, after `sync_remote_input`): a `Seen` from a
//! viewer is applied through the local rules (`acknowledge_wait`) only for
//! the current wait epoch of a joined, sharing, alive terminal, so the next
//! `sync_mirror_publish` publishes the cleared state to every viewer.
//!
//! Viewer side: a remote terminal that becomes looked at sends `Seen` for its
//! current wait and clears its own ring at once only for Done / Error, the
//! kinds looking always clears; the publisher decides the rest.

use noriba_gallery::widgets::WaitKind;
use noriba_messaging::mirror::{TerminalUuid, supports_seen};

use super::App;
use crate::messaging::mirror_watch::PeerKey;
use crate::messaging::remote_input::IncomingSeen;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::TerminalStatus;
use crate::state::remote::LinkState;

/// One `Seen` the viewer sent: the peer, its terminal and the wait epoch.
pub(crate) type SeenSent = (PeerKey, TerminalUuid, u64);

/// Whether looking at a terminal always clears a wait of `kind`; the
/// publisher's tracker decides every other kind (`AttentionTracker::acknowledge`).
pub(crate) fn looking_clears(kind: Option<WaitKind>) -> bool {
    matches!(kind, Some(WaitKind::Done | WaitKind::Error))
}

impl App {
    /// Drain the queued `Seen` frames of every host and apply each.
    pub(crate) fn sync_remote_seen(&mut self) {
        let pids: Vec<ProjectId> = self.messaging.keys().copied().collect();
        for pid in pids {
            let seens = match self.messaging.get(&pid) {
                Some(host) => host.take_remote_seens(),
                None => continue,
            };
            for seen in seens {
                let applied = self.apply_remote_seen(pid, &seen);
                tracing::info!(
                    host = %seen.host,
                    terminal = %short_id(&seen.terminal),
                    applied,
                    "remote seen"
                );
            }
        }
    }

    /// The remote terminal `tid` became looked at: send `Seen` for its current
    /// wait to a live peer that takes it, and clear the ring at once when
    /// looking always clears its kind.
    pub(in crate::app) fn acknowledge_remote_wait(&mut self, tid: TerminalId) {
        let Some(t) = self.state.remote.get(tid) else {
            return;
        };
        let Some(epoch) = t.wait_epoch else {
            return;
        };
        let (peer, remote, project, kind) = (t.peer.clone(), t.remote_id, t.project, t.wait_kind);
        let takes_seen = self
            .state
            .remote
            .peer(&peer)
            .is_some_and(|p| p.link == LinkState::Live && supports_seen(&p.app_version));
        if takes_seen {
            match &mut self.remote_seen_recorder {
                Some(sent) => sent.push((peer, remote, epoch)),
                None => {
                    if let Some(host) = self.messaging.get(&project) {
                        host.send_remote_seen(&peer, remote, epoch);
                    }
                }
            }
        }
        if looking_clears(kind) && self.state.attention.remove(&tid).is_some() {
            self.invalidate();
        }
    }

    /// Test seam: record `Seen` sends instead of handing them to a host.
    #[doc(hidden)]
    pub fn test_record_remote_seen(&mut self) {
        self.remote_seen_recorder = Some(Vec::new());
    }

    /// Test seam: the `Seen` sends recorded so far.
    #[doc(hidden)]
    pub fn test_remote_seen_sent(&self) -> Vec<SeenSent> {
        self.remote_seen_recorder.clone().unwrap_or_default()
    }

    /// Acknowledge the wait `seen` names when it is still the current one of
    /// a joined, sharing, alive terminal of this host; `true` when it applied.
    fn apply_remote_seen(&mut self, pid: ProjectId, seen: &IncomingSeen) -> bool {
        let joined = self.messaging.get(&pid).and_then(|host| {
            host.joined()
                .find(|(tid, _)| tid.into_uuid().as_bytes() == &seen.terminal)
                .map(|(tid, info)| (tid, info.share_screen))
        });
        let Some((tid, true)) = joined else {
            return false;
        };
        let alive = self
            .state
            .find_terminal(tid)
            .is_some_and(|t| t.status == TerminalStatus::Alive);
        if !alive
            || !self.sessions.contains_key(&tid)
            || self.mirror_wait_epochs.get(&tid) != Some(&seen.epoch)
        {
            return false;
        }
        self.acknowledge_wait(tid);
        true
    }
}

fn short_id(id: &[u8; 16]) -> String {
    id[..4].iter().map(|b| format!("{b:02x}")).collect()
}
