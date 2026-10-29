//! #155: looking at a remote terminal acknowledges its wait on the publisher.
//!
//! Publisher side (Phase A, after `sync_remote_input`): a `Seen` from a
//! viewer is applied through the local rules (`acknowledge_wait`) only for
//! the current wait epoch of a joined, sharing, alive terminal, so the next
//! `sync_mirror_publish` publishes the cleared state to every viewer.

use super::App;
use crate::messaging::remote_input::IncomingSeen;
use crate::state::ids::ProjectId;
use crate::state::project::TerminalStatus;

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
