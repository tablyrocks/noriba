//! #87: terminals of other noriba processes, seen through the mirror stream
//! (spec §2.4). Filled only by `App::sync_remote_terminals` in Phase A from
//! the messaging hosts' inboxes; every string here was sanitised on the way in.

use std::collections::HashMap;
use std::time::Instant;

use noriba_gallery::widgets::{BadgeKind, WaitKind};
use noriba_messaging::mirror::{HostOs, TerminalUuid, WireCursor, WireStatus, WireWaitKind};
use noriba_terminal::Row;

use crate::messaging::mirror_watch::PeerKey;
use crate::state::ids::{ProjectId, TerminalId};

/// Whether the connection a remote terminal came through is still heard from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Live,
    /// Nothing heard for `MIRROR_STALE`, or the connection closed: the rows
    /// stay (D11) until the peer comes back, is replaced or is forgotten.
    Stale,
}

/// The mark that tells a host's OS apart on drawn surfaces.
pub fn badge_for_os(os: HostOs) -> BadgeKind {
    match os {
        HostOs::MacOs => BadgeKind::RemoteMac,
        HostOs::Windows => BadgeKind::RemoteWindows,
        HostOs::Linux => BadgeKind::RemoteLinux,
        HostOs::Other => BadgeKind::RemoteOther,
    }
}

/// The emoji that tells a host's OS apart in OS notification text (drawn surfaces use the
/// monochrome marks of `badge_for_os`, #158).
pub fn os_icon(os: HostOs) -> &'static str {
    match os {
        HostOs::MacOs => "🍎",
        HostOs::Windows => "🪟",
        HostOs::Linux => "🐧",
        HostOs::Other => "🖥️",
    }
}

/// The local wait kind a peer's wire kind stands for.
pub fn wait_kind_from_wire(kind: WireWaitKind) -> WaitKind {
    match kind {
        WireWaitKind::Permission => WaitKind::Permission,
        WireWaitKind::Question => WaitKind::Question,
        WireWaitKind::Auth => WaitKind::Auth,
        WireWaitKind::Done => WaitKind::Done,
        WireWaitKind::Error => WaitKind::Error,
    }
}

/// One terminal of another noriba process.
#[derive(Clone, Debug)]
pub struct RemoteTerminal {
    /// Local id (widget ids, hit test, attention keys; D21).
    pub id: TerminalId,
    /// The id the peer knows the terminal by.
    pub remote_id: TerminalUuid,
    /// The local project whose messaging host found it.
    pub project: ProjectId,
    pub peer: PeerKey,
    pub host: String,
    pub os: HostOs,
    pub role: String,
    pub name: String,
    pub cols: u16,
    pub lines: u16,
    pub status: WireStatus,
    pub waiting_since: Option<Instant>,
    /// The peer's epoch of the current wait: `waiting_since` is computed once per epoch.
    pub wait_epoch: Option<u64>,
    /// The kind the peer named for the current wait (`None`: a plain hand, e.g. a legacy wait).
    pub wait_kind: Option<WaitKind>,
    /// The wait text last handed to the notification, to tell a changed one from a repeat.
    pub wait_text: Option<String>,
    pub shares_screen: bool,
    pub rows: Vec<Row>,
    pub cursor: WireCursor,
    pub generation: u64,
    /// Last update received for this terminal.
    pub last_frame: Instant,
    pub link: LinkState,
}

/// What a peer's `Hello` said, and how its connection is doing.
#[derive(Clone, Debug)]
pub struct RemotePeer {
    pub project: ProjectId,
    pub host: String,
    pub os: HostOs,
    /// The noriba version its `Hello` named (empty before any `Hello`).
    pub app_version: String,
    pub link: LinkState,
    /// When the connection was lost (`PeerLost`); a peer lost for long enough is forgotten.
    pub lost_at: Option<Instant>,
}

impl RemotePeer {
    /// Whether this peer's noriba takes replies (0.5.17 or newer).
    pub fn accepts_input(&self) -> bool {
        noriba_messaging::mirror::supports_input(&self.app_version)
    }
}

#[derive(Default, Debug)]
pub struct RemoteHub {
    pub terminals: HashMap<TerminalId, RemoteTerminal>,
    ids: HashMap<(PeerKey, TerminalUuid), TerminalId>,
    peers: HashMap<PeerKey, RemotePeer>,
}

impl RemoteHub {
    /// The local id of `remote` on `peer`, made up on first sight (D21).
    pub fn id_for(&mut self, peer: &PeerKey, remote: TerminalUuid) -> TerminalId {
        *self
            .ids
            .entry((peer.clone(), remote))
            .or_insert_with(TerminalId::new)
    }

    /// The remote terminals found by `pid`'s host, by host then name.
    pub fn of_project(&self, pid: ProjectId) -> impl Iterator<Item = &RemoteTerminal> {
        let mut rows: Vec<&RemoteTerminal> = self
            .terminals
            .values()
            .filter(|t| t.project == pid)
            .collect();
        rows.sort_by(|a, b| (&a.host, &a.name, a.remote_id).cmp(&(&b.host, &b.name, b.remote_id)));
        rows.into_iter()
    }

    pub fn get(&self, tid: TerminalId) -> Option<&RemoteTerminal> {
        self.terminals.get(&tid)
    }

    pub fn get_mut(&mut self, tid: TerminalId) -> Option<&mut RemoteTerminal> {
        self.terminals.get_mut(&tid)
    }

    pub fn insert(&mut self, terminal: RemoteTerminal) {
        self.ids
            .insert((terminal.peer.clone(), terminal.remote_id), terminal.id);
        self.terminals.insert(terminal.id, terminal);
    }

    pub fn remove(&mut self, tid: TerminalId) -> Option<RemoteTerminal> {
        let t = self.terminals.remove(&tid)?;
        self.ids.remove(&(t.peer.clone(), t.remote_id));
        Some(t)
    }

    /// The known terminal `remote` of `peer`, if any (never makes up an id).
    pub fn known(&self, peer: &PeerKey, remote: TerminalUuid) -> Option<TerminalId> {
        self.ids
            .get(&(peer.clone(), remote))
            .copied()
            .filter(|t| self.terminals.contains_key(t))
    }

    /// Everything `pid`'s host found; returns the removed terminals.
    pub fn forget_project(&mut self, pid: ProjectId) -> Vec<TerminalId> {
        self.peers.retain(|_, p| p.project != pid);
        let gone: Vec<TerminalId> = self
            .terminals
            .values()
            .filter(|t| t.project == pid)
            .map(|t| t.id)
            .collect();
        for tid in &gone {
            self.remove(*tid);
        }
        self.ids.retain(|_, tid| !gone.contains(tid));
        gone
    }

    /// `peer` and its terminals; returns the removed terminals.
    pub fn forget_peer(&mut self, peer: &PeerKey) -> Vec<TerminalId> {
        self.peers.remove(peer);
        let gone = self.terminals_of_peer(peer);
        for tid in &gone {
            self.remove(*tid);
        }
        self.ids.retain(|(p, _), _| p != peer);
        gone
    }

    pub fn set_peer_link(&mut self, peer: &PeerKey, link: LinkState) {
        if let Some(p) = self.peers.get_mut(peer) {
            p.link = link;
        }
        for t in self.terminals.values_mut().filter(|t| &t.peer == peer) {
            t.link = link;
        }
    }

    pub fn terminals_of_peer(&self, peer: &PeerKey) -> Vec<TerminalId> {
        self.terminals
            .values()
            .filter(|t| &t.peer == peer)
            .map(|t| t.id)
            .collect()
    }

    pub fn peer(&self, peer: &PeerKey) -> Option<&RemotePeer> {
        self.peers.get(peer)
    }

    pub fn peer_mut(&mut self, peer: &PeerKey) -> Option<&mut RemotePeer> {
        self.peers.get_mut(peer)
    }

    pub fn peers(&self) -> impl Iterator<Item = (&PeerKey, &RemotePeer)> {
        self.peers.iter()
    }

    /// Record a peer's `Hello`: it is live again.
    pub fn upsert_peer(&mut self, peer: &PeerKey, info: RemotePeer) {
        self.peers.insert(peer.clone(), info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(n: u8) -> PeerKey {
        PeerKey { instance: [n; 16] }
    }

    fn terminal(hub: &mut RemoteHub, pid: ProjectId, p: &PeerKey, id: u8, host: &str, name: &str) {
        let tid = hub.id_for(p, [id; 16]);
        hub.insert(RemoteTerminal {
            id: tid,
            remote_id: [id; 16],
            project: pid,
            peer: p.clone(),
            host: host.into(),
            os: HostOs::Linux,
            role: String::new(),
            name: name.into(),
            cols: 80,
            lines: 24,
            status: WireStatus::Unknown,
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
    }

    #[test]
    fn each_host_os_has_its_own_icon() {
        assert_eq!(os_icon(HostOs::MacOs), "🍎");
        assert_eq!(os_icon(HostOs::Windows), "🪟");
        assert_eq!(os_icon(HostOs::Linux), "🐧");
        assert_eq!(os_icon(HostOs::Other), "🖥️");
    }

    #[test]
    fn ids_are_stable_per_peer_and_uuid_and_never_the_remote_uuid() {
        let mut hub = RemoteHub::default();
        let a = hub.id_for(&peer(1), [5; 16]);
        assert_eq!(hub.id_for(&peer(1), [5; 16]), a);
        assert_ne!(hub.id_for(&peer(2), [5; 16]), a);
        assert_ne!(a.into_uuid().as_bytes(), &[5; 16]);
    }

    #[test]
    fn of_project_sorts_by_host_then_name() {
        let mut hub = RemoteHub::default();
        let (pid, other) = (ProjectId::new(), ProjectId::new());
        terminal(&mut hub, pid, &peer(1), 1, "b-host", "a");
        terminal(&mut hub, pid, &peer(2), 2, "a-host", "z");
        terminal(&mut hub, pid, &peer(2), 3, "a-host", "m");
        terminal(&mut hub, other, &peer(3), 4, "a-host", "a");
        let names: Vec<_> = hub.of_project(pid).map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["m", "z", "a"]);
    }

    #[test]
    fn forgetting_a_peer_or_project_removes_only_its_rows() {
        let mut hub = RemoteHub::default();
        let (pid, other) = (ProjectId::new(), ProjectId::new());
        terminal(&mut hub, pid, &peer(1), 1, "h", "a");
        terminal(&mut hub, pid, &peer(2), 2, "h", "b");
        terminal(&mut hub, other, &peer(3), 3, "h", "c");
        assert_eq!(hub.forget_peer(&peer(1)).len(), 1);
        assert!(hub.known(&peer(1), [1; 16]).is_none());
        assert_eq!(hub.forget_project(pid).len(), 1);
        assert_eq!(hub.terminals.len(), 1);
        hub.set_peer_link(&peer(3), LinkState::Stale);
        assert!(hub.terminals.values().all(|t| t.link == LinkState::Stale));
    }
}
