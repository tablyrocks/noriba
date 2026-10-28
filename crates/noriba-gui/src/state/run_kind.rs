//! Who is running in a terminal, local or remote (#144): an AI agent or a plain process.

use std::collections::HashMap;

use noriba_messaging::mirror::WireStatus;

use crate::session::Session;
use crate::state::RunBy;
use crate::state::ids::TerminalId;
use crate::state::remote::{LinkState, RemoteHub};
use crate::state::session_status::SessionStatus;

/// What runs in `tid`: a live session's status, or a remote terminal's last
/// reported one (#87). `None` when nothing runs or the terminal is unknown; a
/// stale remote runs nothing, since its last report can no longer be trusted.
pub fn run_kind(
    sessions: &HashMap<TerminalId, Session>,
    remote: &RemoteHub,
    tid: TerminalId,
) -> Option<RunBy> {
    match sessions.get(&tid) {
        Some(session) => match session.status() {
            SessionStatus::Running { by, .. } => Some(*by),
            _ => None,
        },
        None => remote.get(tid).and_then(|r| match r.status {
            _ if r.link == LinkState::Stale => None,
            WireStatus::AgentWorking => Some(RunBy::Agent),
            WireStatus::Running => Some(RunBy::Process),
            _ => None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messaging::mirror_watch::PeerKey;
    use crate::state::remote::RemoteTerminal;
    use noriba_messaging::mirror::{HostOs, WireCursor};
    use std::time::Instant;

    fn running(by: RunBy) -> SessionStatus {
        SessionStatus::Running {
            command: None,
            start: Instant::now(),
            by,
        }
    }

    fn remote_with(status: WireStatus) -> (RemoteHub, TerminalId) {
        let mut hub = RemoteHub::default();
        let id = TerminalId::new();
        hub.insert(RemoteTerminal {
            id,
            remote_id: [2; 16],
            project: crate::state::ids::ProjectId::new(),
            peer: PeerKey { instance: [1; 16] },
            host: "penkichi".into(),
            os: HostOs::MacOs,
            role: String::new(),
            name: "remote".into(),
            cols: 80,
            lines: 24,
            status,
            waiting_since: None,
            wait_epoch: None,
            wait_kind: None,
            wait_text: None,
            shares_screen: true,
            rows: Vec::new(),
            cursor: WireCursor {
                col: 0,
                row: 0,
                visible: false,
                style: 0,
            },
            generation: 0,
            last_frame: Instant::now(),
            link: LinkState::Live,
        });
        (hub, id)
    }

    #[test]
    fn local_agent_and_process_and_idle() {
        let tid = TerminalId::new();
        let mut sessions = HashMap::new();
        sessions.insert(tid, Session::new_for_test());
        let hub = RemoteHub::default();
        assert_eq!(run_kind(&sessions, &hub, tid), None);
        sessions
            .get_mut(&tid)
            .unwrap()
            .set_status(running(RunBy::Agent));
        assert_eq!(run_kind(&sessions, &hub, tid), Some(RunBy::Agent));
        sessions
            .get_mut(&tid)
            .unwrap()
            .set_status(running(RunBy::Process));
        assert_eq!(run_kind(&sessions, &hub, tid), Some(RunBy::Process));
        sessions
            .get_mut(&tid)
            .unwrap()
            .set_status(SessionStatus::Idle);
        assert_eq!(run_kind(&sessions, &hub, tid), None);
    }

    #[test]
    fn remote_agent_working_and_running_map_to_agent_and_process() {
        let sessions = HashMap::new();
        for (status, want) in [
            (WireStatus::AgentWorking, Some(RunBy::Agent)),
            (WireStatus::Running, Some(RunBy::Process)),
            (WireStatus::Idle, None),
            (WireStatus::Dead, None),
        ] {
            let (hub, id) = remote_with(status);
            assert_eq!(run_kind(&sessions, &hub, id), want, "{status:?}");
        }
    }

    #[test]
    fn a_stale_remote_runs_nothing() {
        let sessions = HashMap::new();
        for status in [WireStatus::AgentWorking, WireStatus::Running] {
            let (mut hub, id) = remote_with(status);
            hub.get_mut(id).expect("remote").link = LinkState::Stale;
            assert_eq!(run_kind(&sessions, &hub, id), None, "{status:?}");
        }
    }

    #[test]
    fn unknown_terminal_is_none() {
        assert_eq!(
            run_kind(&HashMap::new(), &RemoteHub::default(), TerminalId::new()),
            None
        );
    }
}
