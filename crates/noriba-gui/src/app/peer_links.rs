//! The per-project list of other PCs and the sidebar mark (#375, spec 5.5 "project layer", 5.9).
//!
//! `peer_links` is pure: the caller passes copies of the hub's states, the project's directory, the LAN snapshot and
//! the outcome table, so nothing here locks or blocks (the UI thread builds the list). `gather_peer_links` takes
//! those copies, each under its own short lock, and `App` reaches it through `peer_links_of`.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddrV4;

use noriba_messaging::handshake::InstanceId;
use noriba_messaging::lookup::Tag;
use noriba_messaging::route::RouteError;

use crate::messaging::ProjectNet;
use crate::messaging::directory::DirectoryRow;
use crate::messaging::lan_peers::LanPeer;
use crate::messaging::link_outcomes::{LinkOutcome, OutcomeKind};
use crate::messaging::named::{NameStatus, NamedHub, TagLookup};
use crate::state::ids::ProjectId;
use crate::state::modal::ModalForm;

use super::App;
use super::named_status::{NamedRowState, row_state};

/// How the PC was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundVia {
    /// A name of Settings > Network (the second line reads `via name`).
    Name,
    /// An mDNS record on this LAN (`on this LAN`).
    Lan,
    /// Both, merged into one row once a handshake proved they are the same PC.
    Both,
}

/// What the project has with one PC (the project layer of spec 5.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerLink {
    /// The PC's instance is in this project's directory and live.
    Connected,
    /// The last real handshake with it ended in `BadTag`.
    PasscodeMismatch,
    /// The last handshake or dial failed otherwise; the reason is a short English phrase.
    CannotConnect(&'static str),
    /// Found, no result yet.
    Connecting,
    /// A named PC that answers probes but not this project's tag.
    NotThere,
    /// A named PC that is not `Reachable` and has no live proved instance: its PC-layer state, shown dimmed.
    Pc(NamedRowState),
}

/// One line of the project's "Other PCs" list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerLinkRow {
    /// The configured name, or the LAN PC's host.
    pub label: String,
    /// How the PC was found.
    pub found_via: FoundVia,
    /// What the project has with the PC.
    pub state: PeerLink,
    /// Failed reconnects in a row at the address that decided `state`; the sidebar mark needs 2 for `CannotConnect`.
    pub failures_in_a_row: u32,
}

/// What `peer_links` reads, all of it copies.
pub struct PeerLinkInputs<'a> {
    /// The project's lookup tag.
    pub tag: &'a Tag,
    /// The hub's name states, in Settings order.
    pub named: &'a [NameStatus],
    /// The instances proved under each name.
    pub proved: &'a HashMap<String, HashSet<InstanceId>>,
    /// The hub's answers for the project's tag: address and the name that answered.
    pub answers: &'a [(SocketAddrV4, String)],
    /// The project's roster.
    pub directory: &'a [DirectoryRow],
    /// The LAN PCs that advertise the project's tag.
    pub lan: &'a [LanPeer],
    /// The last outcome per dialled address.
    pub outcomes: &'a [(SocketAddrV4, LinkOutcome)],
}

fn reason_of(kind: OutcomeKind) -> &'static str {
    match kind {
        OutcomeKind::NoBudget | OutcomeKind::Paused => "waiting after too many tries",
        OutcomeKind::Unreachable | OutcomeKind::Silent => "no response",
        OutcomeKind::RouteRefused(RouteError::LeavesTunnel) => "route leaves the tunnel",
        OutcomeKind::RouteRefused(RouteError::LeavesLan) => "route leaves the LAN",
        OutcomeKind::RouteRefused(RouteError::SourceChanged) => "route changed",
        OutcomeKind::RouteRefused(RouteError::InterfacesUnavailable) => "network unavailable",
        OutcomeKind::Refused | OutcomeKind::WrongPeer => "refused",
        OutcomeKind::BadTag | OutcomeKind::Proved | OutcomeKind::Other => "connection failed",
    }
}

/// The link the outcomes at `addrs` stand for, with the failure count that decided it: a `BadTag` verdict (even
/// while the address waits or is paused) is a passcode mismatch, unless a proof at another address of the PC is
/// newer than that verdict; otherwise the latest outcome decides: a failure is
/// `CannotConnect`, a proof (the directory has not caught up) or no outcome at all is `Connecting`.
fn link_at(addrs: &[SocketAddrV4], outcomes: &[(SocketAddrV4, LinkOutcome)]) -> (PeerLink, u32) {
    let seen: Vec<&LinkOutcome> = outcomes
        .iter()
        .filter(|(a, _)| addrs.contains(a))
        .map(|(_, o)| o)
        .collect();
    // A verdict older than a proof at any address of the PC is stale: the passcode has worked since. The times
    // compared are those of the verdicts, so a later bare denial at either address changes neither.
    let proved_at = seen
        .iter()
        .filter(|o| o.verdict == Some(OutcomeKind::Proved))
        .map(|o| o.verdict_at)
        .max();
    if let Some(o) = seen
        .iter()
        .filter(|o| o.verdict == Some(OutcomeKind::BadTag))
        .filter(|o| proved_at.is_none_or(|p| o.verdict_at >= p))
        .max_by_key(|o| o.verdict_at)
    {
        return (PeerLink::PasscodeMismatch, o.failures_in_a_row);
    }
    // A stale `BadTag` was set aside: the proof is then the PC's last real result, so bare denials after it (at either
    // address) are not "can't connect" until a real failure comes.
    if let Some(p) = proved_at
        && seen.iter().any(|o| o.verdict == Some(OutcomeKind::BadTag))
        && !seen
            .iter()
            .any(|o| o.verdict.is_some_and(|v| v != OutcomeKind::Proved) && o.verdict_at > p)
    {
        return (PeerLink::Connecting, 0);
    }
    match seen.iter().max_by_key(|o| o.at) {
        Some(o) if o.kind != OutcomeKind::Proved => (
            PeerLink::CannotConnect(reason_of(o.kind)),
            o.failures_in_a_row,
        ),
        _ => (PeerLink::Connecting, 0),
    }
}

fn live_host_of<'a>(
    directory: &'a [DirectoryRow],
    instances: &HashSet<InstanceId>,
) -> Option<&'a str> {
    directory
        .iter()
        .find(|r| r.live && instances.contains(&r.instance))
        .map(|r| r.host.as_str())
}

/// The project's list: the named PCs in Settings order, then the LAN PCs by host. A LAN PC whose host is the host of
/// a named PC's live proved instance is that named PC (one row, `Both`, labelled by the name).
pub fn peer_links(inputs: &PeerLinkInputs<'_>) -> Vec<PeerLinkRow> {
    let mut rows = Vec::new();
    let mut merged: HashSet<String> = HashSet::new();
    let none = HashSet::new();
    for status in inputs.named {
        let state = row_state(status);
        if state == NamedRowState::ThisPc {
            continue;
        }
        let mut row = PeerLinkRow {
            label: status.name.clone(),
            found_via: FoundVia::Name,
            state: PeerLink::Pc(state.clone()),
            failures_in_a_row: 0,
        };
        // A live, proved instance in this project's directory is authenticated evidence: it wins over the UDP hints
        // (a lost probe answer or two lost query answers) of the PC and tag layers.
        let proved = inputs.proved.get(&status.name).unwrap_or(&none);
        if let Some(host) = live_host_of(inputs.directory, proved) {
            row.state = PeerLink::Connected;
            if let Some(lan) = inputs
                .lan
                .iter()
                .find(|l| l.host.eq_ignore_ascii_case(host))
            {
                row.found_via = FoundVia::Both;
                merged.insert(lan.host.clone());
            }
        } else if state == NamedRowState::Reachable {
            let not_there = status
                .tags
                .iter()
                .any(|(t, l)| t == inputs.tag && *l == TagLookup::NotThere);
            if not_there {
                row.state = PeerLink::NotThere;
            } else {
                let addrs: Vec<SocketAddrV4> = inputs
                    .answers
                    .iter()
                    .filter(|(_, n)| *n == status.name)
                    .map(|(a, _)| *a)
                    .collect();
                (row.state, row.failures_in_a_row) = link_at(&addrs, inputs.outcomes);
            }
        }
        rows.push(row);
    }
    let mut lan: Vec<&LanPeer> = inputs
        .lan
        .iter()
        .filter(|l| !merged.contains(&l.host))
        .collect();
    lan.sort_by(|a, b| a.host.cmp(&b.host));
    for peer in lan {
        let connected = inputs
            .directory
            .iter()
            .any(|r| r.live && r.host.eq_ignore_ascii_case(&peer.host));
        let (state, failures_in_a_row) = if connected {
            (PeerLink::Connected, 0)
        } else {
            link_at(&peer.addrs, inputs.outcomes)
        };
        rows.push(PeerLinkRow {
            label: peer.host.clone(),
            found_via: FoundVia::Lan,
            state,
            failures_in_a_row,
        });
    }
    rows
}

/// Whether the project's sidebar entry carries the ⚠ mark: a PC whose passcode does not match, or one that could not
/// be reached twice in a row. Never for `NotThere`, `Connecting` or a PC-layer state (not the project's problem).
pub fn needs_attention(rows: &[PeerLinkRow]) -> bool {
    attention_count(rows) > 0
}

/// How many PCs of the list make `needs_attention` true (the rail tooltip says "N PCs can't connect").
pub fn attention_count(rows: &[PeerLinkRow]) -> usize {
    rows.iter()
        .filter(|r| match r.state {
            PeerLink::PasscodeMismatch => true,
            PeerLink::CannotConnect(_) => r.failures_in_a_row >= 2,
            _ => false,
        })
        .count()
}

/// The rail tooltip's second part for a project with `n` PCs that cannot connect; `None` for none.
pub fn attention_tooltip_note(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 PC can't connect — open the project to see why".to_string()),
        n => Some(format!(
            "{n} PCs can't connect — open the project to see why"
        )),
    }
}

/// Copies the project's state (each under its own short lock) and builds its list. A name that does not hash to a
/// tag gives an empty list.
pub fn gather_peer_links(net: &ProjectNet, hub: &NamedHub, project_name: &str) -> Vec<PeerLinkRow> {
    let Some(tag) =
        noriba_messaging::lookup::tag_bytes(&noriba_messaging::crypto::project_tag(project_name))
    else {
        return Vec::new();
    };
    let (named, _port) = hub.states();
    let proved = hub.proved();
    let (_, answers) = hub.answers_for(&tag);
    let directory = net.directory.snapshot();
    let lan = net.lan_peers.snapshot();
    let outcomes = net.outcomes.snapshot();
    peer_links(&PeerLinkInputs {
        tag: &tag,
        named: &named,
        proved: &proved,
        answers: &answers,
        directory: &directory,
        lan: &lan,
        outcomes: &outcomes,
    })
}

impl App {
    /// The "Other PCs" list of one project (empty while it has no messaging state). Built on the UI thread from
    /// short-locked copies.
    pub fn peer_links_of(&self, pid: ProjectId) -> Vec<PeerLinkRow> {
        if let Some(rows) = &self.peer_rows_override {
            return rows.clone();
        }
        let Some(net) = self.messaging_nets.get(&pid) else {
            return Vec::new();
        };
        let Some(project) = self.state.projects.iter().find(|p| p.id == pid) else {
            return Vec::new();
        };
        gather_peer_links(net, &self.named_hub, &project.name)
    }

    /// Whether the project carries the sidebar's ⚠ mark.
    pub fn project_needs_attention(&self, pid: ProjectId) -> bool {
        needs_attention(&self.peer_links_of(pid))
    }

    /// Puts the ⚠ mark on the rail tiles and the active project's panel heading of a freshly built tree, from the
    /// peer state as it is now. Called at every paint, so no cached value can miss a change.
    pub(crate) fn mark_peer_attention(&self, tree: &mut crate::widget_tree::WidgetTree) {
        use crate::widget_tree::WidgetNode;
        for node in &mut tree.nodes {
            let WidgetNode::Sidebar {
                tiles,
                current_heading,
                current_attention,
                ..
            } = node
            else {
                continue;
            };
            for tile in tiles.iter_mut() {
                tile.needs_attention = self.project_needs_attention(tile.pid);
            }
            *current_attention = self
                .state
                .active_project
                .filter(|_| current_heading.is_some())
                .filter(|&pid| tiles.iter().any(|t| t.pid == pid && t.needs_attention));
        }
    }

    /// Hands every open Edit project modal its project's current list (spec 5.9). Returns whether any list changed.
    pub(crate) fn feed_project_peers(&mut self) -> bool {
        let pids: Vec<ProjectId> = self
            .state
            .modal_stack
            .iter()
            .filter_map(|m| match &m.form {
                ModalForm::RenameProject { pid, .. } => Some(*pid),
                _ => None,
            })
            .collect();
        let mut changed = false;
        for pid in pids {
            let rows = self.peer_links_of(pid);
            for modal in &mut self.state.modal_stack {
                if let ModalForm::RenameProject { pid: p, peers, .. } = &mut modal.form
                    && *p == pid
                {
                    changed |= peers.set_rows(rows.clone());
                }
            }
        }
        changed
    }

    /// Everything a paint of an open modal reads from the hub: the Network tab's states and the Edit project list.
    pub(crate) fn feed_modal_live(&mut self) {
        self.feed_network_live();
        self.feed_project_peers();
    }

    /// Repaints while an Edit project modal is open and its list changed (a handshake ended, a PC answered, the
    /// LAN changed). Called with the other per-frame syncs; returns whether it repainted.
    pub(crate) fn sync_project_peers_modal(&mut self) -> bool {
        let changed = self.feed_project_peers();
        if changed {
            self.invalidate();
        }
        changed
    }
}

#[cfg(test)]
#[path = "peer_links_tests.rs"]
mod tests;
