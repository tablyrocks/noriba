//! #87: Phase A side of watching other noriba processes (spec §2.4). The
//! messaging hosts' watchers fill an inbox per project; this drains them into
//! `AppState::remote`, keeps `AppState::attention` in step with the remote
//! waits and tells each peer which screens are on show (`Wants`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use noriba_gallery::widgets::WaitKind;
use noriba_messaging::mirror::{TerminalState, TerminalUuid, WaitKinds, WireCursor};
use noriba_messaging::txt_value;

use super::App;
use super::ambient::FedSummary;
use super::frame_deadlines::DeadlineKind;
use super::remote_seen::looking_clears;
use crate::attention::{Attention, AttentionSource};
use crate::messaging::mirror_watch::{InboxEvent, PeerKey, RemoteInbox, ScreenUpdate};
use crate::os_notify::NotificationText;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::remote::{LinkState, RemotePeer, RemoteTerminal, wait_kind_from_wire};

/// A peer whose connection was lost this long ago is forgotten with its rows:
/// its mDNS record has outlived the SRV TTL (120 s) by then, so it is gone
/// rather than unreachable for a while.
pub const REMOTE_FORGET_AFTER: Duration = Duration::from_secs(150);
/// Longest wait text taken from a peer.
const MAX_WAIT_TEXT_CHARS: usize = 512;
/// How often the active remote terminal's header age is redrawn.
const REMOTE_AGE_REFRESH: Duration = Duration::from_secs(1);

/// A peer's wait text, cleaned like a TXT value but with a longer cap: it
/// reaches OS notifications and the header.
fn clean_text(s: &str) -> String {
    s.chars()
        .filter(|&c| !(c.is_control() || ('\u{80}'..='\u{9f}').contains(&c)))
        .take(MAX_WAIT_TEXT_CHARS)
        .collect()
}

/// The peer an inbox event is about.
fn event_peer(event: &InboxEvent) -> &PeerKey {
    match event {
        InboxEvent::Hello { peer, .. }
        | InboxEvent::Terminals { peer, .. }
        | InboxEvent::Gone { peer, .. }
        | InboxEvent::PeerLost { peer }
        | InboxEvent::PeerStale { peer, .. }
        | InboxEvent::InputResult { peer, .. }
        | InboxEvent::InputDropped { peer, .. } => peer,
    }
}

/// A peer's wait text as a notification body.
fn wait_text(text: &str) -> NotificationText {
    NotificationText {
        title: None,
        body: Some(clean_text(text)),
    }
}

impl App {
    /// Phase A, before `run_notification_syncs` (so an injected wait reaches
    /// the notification planner in the same frame). Reports whether the
    /// active terminal or only background ones changed (#148).
    pub(crate) fn sync_remote_terminals(&mut self, now: Instant) -> FedSummary {
        let mut changed = false;
        let mut fed = FedSummary::default();
        let active_before = self.state.active_terminal;
        // The active terminal when it is remote: an event of its peer, or a screen of it, is active.
        let active_remote: Option<(PeerKey, TerminalUuid)> = active_before
            .and_then(|tid| self.state.remote.get(tid))
            .map(|t| (t.peer.clone(), t.remote_id));
        let pids: Vec<ProjectId> = self.messaging.keys().copied().collect();
        for pid in pids {
            let Some(host) = self.messaging.get(&pid) else {
                continue;
            };
            let (events, screens, lists) = {
                let inbox = host.remote_inbox();
                let mut inbox = inbox.lock().unwrap_or_else(|e| e.into_inner());
                (
                    std::mem::take(&mut inbox.events),
                    std::mem::take(&mut inbox.screens),
                    std::mem::take(&mut inbox.lists),
                )
            };
            for event in events {
                let of_active = active_remote
                    .as_ref()
                    .is_some_and(|(p, _)| p == event_peer(&event));
                self.apply_event(pid, event, now);
                changed = true;
                fed.note(of_active);
            }
            for ((peer, remote), update) in screens {
                let of_active = active_remote
                    .as_ref()
                    .is_some_and(|(p, r)| *p == peer && *r == remote);
                if self.apply_screen_update(pid, &peer, remote, update, now) {
                    changed = true;
                    fed.note(of_active);
                }
            }
            if self.apply_remote_lists(pid, lists) {
                fed.note(true);
            }
            self.refresh_last_heard(pid);
        }
        if self.forget_lost_peers(now) {
            changed = true;
            fed.note(false);
        }
        if changed {
            self.frame_policy.note_external_change();
        }
        // A forgotten active terminal hands the selection to another one.
        if self.state.active_terminal != active_before {
            fed.note(true);
        }
        self.push_wants();
        self.sync_remote_input_panel(now);
        // The header's "last update N s ago" changes by time alone; a hidden window draws nothing, and restoring it draws.
        if !self.state.window_state.is_hidden()
            && self
                .state
                .active_terminal
                .is_some_and(|tid| self.state.remote.get(tid).is_some())
        {
            self.arm_frame_deadline(DeadlineKind::Mirror, now + REMOTE_AGE_REFRESH);
        }
        fed
    }

    /// The terminals each peer should stream screens for: the active
    /// project's remote terminals (the carousel shows that project) and the
    /// active terminal when it is remote. A hidden carousel (#139) wants no
    /// rows, only the active terminal. Every peer of the active project is
    /// named, with an empty list when none of its terminals is wanted. #474: a
    /// terminal that does not share its screen is never wanted, so `Wants`
    /// changes, and is sent again, once it starts to.
    pub(crate) fn remote_wants(&self) -> HashMap<PeerKey, Vec<TerminalUuid>> {
        let mut wants: HashMap<PeerKey, Vec<TerminalUuid>> = HashMap::new();
        let hub = &self.state.remote;
        if let Some(pid) = self.state.active_project {
            for (peer, _) in hub.peers().filter(|(_, p)| p.project == pid) {
                wants.entry(peer.clone()).or_default();
            }
            if self.state.previews_shown(pid) {
                for t in hub.of_project(pid).filter(|t| t.shares_screen) {
                    wants.entry(t.peer.clone()).or_default().push(t.remote_id);
                }
            }
        }
        if let Some(t) = self
            .state
            .active_terminal
            .and_then(|tid| hub.get(tid))
            .filter(|t| t.shares_screen)
        {
            wants.entry(t.peer.clone()).or_default().push(t.remote_id);
        }
        for list in wants.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        wants
    }

    /// The inbox `pid`'s host drains into (a fresh, unread one without a host).
    #[doc(hidden)]
    pub fn test_remote_inbox(&self, pid: ProjectId) -> Arc<Mutex<RemoteInbox>> {
        self.messaging
            .get(&pid)
            .map(|h| h.remote_inbox())
            .unwrap_or_default()
    }

    /// `pid`'s host went away or was replaced: its rows came through it.
    pub(crate) fn forget_remote_project(&mut self, pid: ProjectId) {
        let gone = self.state.remote.forget_project(pid);
        self.remote_last_wants.retain(|_, (p, _)| *p != pid);
        if !gone.is_empty() {
            self.forget_remote_terminals(pid, &gone);
            self.frame_policy.note_external_change();
        }
    }

    /// A heartbeat is a receipt too (spec §2.4): the header's "last update"
    /// of a live peer's terminals follows the watcher's last receipt time.
    /// No frame is asked: the header age deadline already redraws it.
    fn refresh_last_heard(&mut self, pid: ProjectId) {
        let Some(host) = self.messaging.get(&pid) else {
            return;
        };
        let heard: Vec<(PeerKey, Instant)> = self
            .state
            .remote
            .peers()
            .filter(|(_, p)| p.project == pid && p.link == LinkState::Live)
            .filter_map(|(k, _)| host.peer_last_heard(k).map(|at| (k.clone(), at)))
            .collect();
        for (peer, at) in heard {
            for tid in self.state.remote.terminals_of_peer(&peer) {
                if let Some(t) = self.state.remote.get_mut(tid)
                    && at > t.last_frame
                {
                    t.last_frame = at;
                }
            }
        }
    }

    /// Whether `peer` may be touched by an event from `pid`'s inbox: unknown
    /// to the hub, or already owned by `pid`. A peer found by another project's
    /// host (another passcode) is never reachable from this one.
    fn peer_open_to(&self, pid: ProjectId, peer: &PeerKey) -> bool {
        self.state
            .remote
            .peer(peer)
            .is_none_or(|p| p.project == pid)
    }

    /// Whether `pid` owns `peer` (it must have said `Hello` or listed terminals).
    fn peer_owned_by(&self, pid: ProjectId, peer: &PeerKey) -> bool {
        self.state
            .remote
            .peer(peer)
            .is_some_and(|p| p.project == pid)
    }

    fn apply_event(&mut self, pid: ProjectId, event: InboxEvent, now: Instant) {
        let peer_of_event = event_peer(&event).clone();
        let allowed = match &event {
            InboxEvent::Hello { .. } | InboxEvent::Terminals { .. } => {
                self.peer_open_to(pid, &peer_of_event)
            }
            _ => self.peer_owned_by(pid, &peer_of_event),
        };
        if !allowed {
            tracing::debug!(?pid, "ignored a mirror event for a peer of another project");
            return;
        }
        match event {
            InboxEvent::Hello {
                peer,
                host,
                os,
                app_version,
            } => {
                let host = txt_value(&host);
                // A restarted noriba comes back under a new instance: the
                // stale rows of the same host are its old ones.
                let replaced: Vec<PeerKey> = self
                    .state
                    .remote
                    .peers()
                    .filter(|(k, p)| {
                        **k != peer
                            && p.project == pid
                            && p.link == LinkState::Stale
                            && !host.is_empty()
                            && p.host.eq_ignore_ascii_case(&host)
                    })
                    .map(|(k, _)| k.clone())
                    .collect();
                for old in replaced {
                    self.forget_remote_peer(pid, &old);
                }
                self.state.remote.upsert_peer(
                    &peer,
                    RemotePeer {
                        project: pid,
                        host,
                        os,
                        app_version: txt_value(&app_version),
                        link: LinkState::Live,
                        lost_at: None,
                    },
                );
                self.state.remote.set_peer_link(&peer, LinkState::Live);
            }
            InboxEvent::Terminals { peer, all, kinds } => {
                self.apply_terminals(pid, &peer, all, &kinds, now);
            }
            InboxEvent::Gone { peer, terminal } => {
                if let Some(tid) = self.state.remote.known(&peer, terminal) {
                    self.state.remote.remove(tid);
                    self.forget_remote_terminals(pid, &[tid]);
                }
            }
            InboxEvent::PeerLost { peer } => {
                self.state.remote.set_peer_link(&peer, LinkState::Stale);
                if let Some(p) = self.state.remote.peer_mut(&peer) {
                    p.lost_at = Some(now);
                }
            }
            InboxEvent::PeerStale { peer, stale } => {
                let link = if stale {
                    LinkState::Stale
                } else {
                    LinkState::Live
                };
                self.state.remote.set_peer_link(&peer, link);
            }
            InboxEvent::InputResult { peer, seq, outcome } => {
                self.apply_remote_input_result(&peer, seq, outcome);
            }
            InboxEvent::InputDropped { peer, seqs } => {
                self.apply_remote_input_dropped(&peer, &seqs);
            }
        }
    }

    /// A peer's whole list: drop what left it, upsert the rest.
    fn apply_terminals(
        &mut self,
        pid: ProjectId,
        peer: &PeerKey,
        all: Vec<TerminalState>,
        kinds: &WaitKinds,
        now: Instant,
    ) {
        if self.state.remote.peer(peer).is_none() {
            // A list before any `Hello` (not expected): keep it, nameless.
            self.state.remote.upsert_peer(
                peer,
                RemotePeer {
                    project: pid,
                    host: String::new(),
                    os: noriba_messaging::mirror::HostOs::Other,
                    app_version: String::new(),
                    link: LinkState::Live,
                    lost_at: None,
                },
            );
        }
        let Some(info) = self.state.remote.peer(peer).cloned() else {
            return;
        };
        if info.project != pid {
            return;
        }
        let left: Vec<TerminalId> = self
            .state
            .remote
            .terminals_of_peer(peer)
            .into_iter()
            .filter(|tid| {
                self.state
                    .remote
                    .get(*tid)
                    .is_some_and(|t| !all.iter().any(|s| s.id == t.remote_id))
            })
            .collect();
        for tid in &left {
            self.state.remote.remove(*tid);
        }
        self.forget_remote_terminals(pid, &left);

        for s in all {
            let tid = self.state.remote.id_for(peer, s.id);
            if self.state.remote.get(tid).is_none() {
                self.state.remote.insert(RemoteTerminal {
                    id: tid,
                    remote_id: s.id,
                    project: pid,
                    peer: peer.clone(),
                    host: info.host.clone(),
                    os: info.os,
                    role: String::new(),
                    name: String::new(),
                    cols: s.cols,
                    lines: s.lines,
                    status: s.status,
                    waiting_since: None,
                    wait_epoch: None,
                    wait_kind: None,
                    wait_text: None,
                    shares_screen: s.shares_screen,
                    rows: Vec::new(),
                    cursor: WireCursor {
                        col: 0,
                        row: 0,
                        visible: false,
                        style: 0,
                    },
                    generation: 0,
                    last_frame: now,
                    link: info.link,
                });
            }
            // #474: a terminal that stops sharing takes its list with it.
            let stopped_sharing =
                !s.shares_screen && self.state.remote.get(tid).is_some_and(|t| t.shares_screen);
            if stopped_sharing {
                self.state.lists.forget(tid);
                if self.state.active_terminal == Some(tid) {
                    self.list_changed();
                }
            }
            let Some(t) = self.state.remote.get_mut(tid) else {
                continue;
            };
            t.host.clone_from(&info.host);
            t.os = info.os;
            t.name = txt_value(&s.name);
            t.role = txt_value(&s.role);
            t.cols = s.cols;
            t.lines = s.lines;
            t.status = s.status;
            t.shares_screen = s.shares_screen;
            t.last_frame = now;
            t.link = info.link;
            // The kind of this terminal's wait, if the peer named one; a kind
            // for an id `all` does not list never gets here.
            let kind = kinds
                .iter()
                .find(|(id, _)| *id == s.id)
                .map(|(_, k)| wait_kind_from_wire(*k));
            match s.waiting {
                Some(w) if t.wait_epoch != Some(w.epoch) => {
                    // Once per epoch, so `since` (the planner's "new wait"
                    // key) stays put while `age_ms` grows (R16).
                    let since = now
                        .checked_sub(Duration::from_millis(w.age_ms))
                        .unwrap_or(now);
                    t.waiting_since = Some(since);
                    t.wait_epoch = Some(w.epoch);
                    t.wait_kind = kind;
                    t.wait_text.clone_from(&w.text);
                    self.state.attention.insert(
                        tid,
                        Attention::Waiting {
                            since,
                            source: AttentionSource::Notification,
                            kind: kind.unwrap_or(WaitKind::Permission),
                        },
                    );
                    if let Some(text) = w.text {
                        self.remote_texts.push((tid, wait_text(&text)));
                    }
                }
                Some(w) => {
                    // Same epoch: a changed kind replaces the attention's kind
                    // in place (`since` and `source` stay, so the planner sees a
                    // kind change, not a new wait); a changed text goes out once.
                    if t.wait_kind != kind {
                        t.wait_kind = kind;
                        if let Some(Attention::Waiting { kind: k, .. }) =
                            self.state.attention.get_mut(&tid)
                        {
                            *k = kind.unwrap_or(WaitKind::Permission);
                        }
                    }
                    // #155: the viewer cleared its ring on looking; a kind looking does not clear brings it back.
                    if !looking_clears(kind) && !self.state.attention.contains_key(&tid) {
                        self.state.attention.insert(
                            tid,
                            Attention::Waiting {
                                since: t.waiting_since.unwrap_or(now),
                                source: AttentionSource::Notification,
                                kind: kind.unwrap_or(WaitKind::Permission),
                            },
                        );
                    }
                    if t.wait_text != w.text {
                        t.wait_text.clone_from(&w.text);
                        if let Some(text) = w.text {
                            self.remote_texts.push((tid, wait_text(&text)));
                        }
                    }
                }
                None => {
                    t.waiting_since = None;
                    t.wait_epoch = None;
                    t.wait_kind = None;
                    t.wait_text = None;
                    self.state.attention.remove(&tid);
                }
            }
        }
    }

    /// The newest screen of a known terminal; one nobody listed is ignored.
    fn apply_screen_update(
        &mut self,
        pid: ProjectId,
        peer: &PeerKey,
        remote: TerminalUuid,
        update: ScreenUpdate,
        now: Instant,
    ) -> bool {
        let Some(tid) = self.state.remote.known(peer, remote) else {
            return false;
        };
        let Some(t) = self.state.remote.get_mut(tid).filter(|t| t.project == pid) else {
            return false;
        };
        t.rows = update.rows;
        t.cols = update.cols;
        t.lines = update.lines;
        t.cursor = update.cursor;
        t.generation = update.generation;
        t.last_frame = now;
        true
    }

    /// Forget every peer lost for `REMOTE_FORGET_AFTER`.
    fn forget_lost_peers(&mut self, now: Instant) -> bool {
        let expired: Vec<(PeerKey, ProjectId)> = self
            .state
            .remote
            .peers()
            .filter(|(_, p)| {
                p.link == LinkState::Stale
                    && p.lost_at
                        .is_some_and(|t| now.saturating_duration_since(t) >= REMOTE_FORGET_AFTER)
            })
            .map(|(k, p)| (k.clone(), p.project))
            .collect();
        let any = !expired.is_empty();
        for (peer, pid) in expired {
            self.forget_remote_peer(pid, &peer);
        }
        any
    }

    /// Every way a peer is forgotten (the 150 s expiry, a new
    /// instance of the same host) ends here, so the host drops its `Wants`
    /// entry and receipt time too.
    fn forget_remote_peer(&mut self, pid: ProjectId, peer: &PeerKey) {
        let gone = self.state.remote.forget_peer(peer);
        self.remote_last_wants.remove(peer);
        if let Some(host) = self.messaging.get(&pid) {
            host.forget_peer(peer);
        }
        self.forget_remote_terminals(pid, &gone);
    }

    /// Clean up after remote terminals left the hub: their notifications,
    /// attention and pending texts, and the selection if one of them had it.
    fn forget_remote_terminals(&mut self, pid: ProjectId, gone: &[TerminalId]) {
        if gone.is_empty() {
            return;
        }
        for tid in gone {
            self.state.forget_terminal_notifications(*tid);
        }
        self.remote_texts.retain(|(t, _)| !gone.contains(t));
        if self
            .state
            .active_terminal
            .is_some_and(|tid| gone.contains(&tid))
        {
            self.activate_fallback_after_remote_removal(pid);
        }
    }

    /// The active remote terminal left: back to the first local terminal of
    /// its project (spec §2.4), or to none when the project has no local one.
    /// Goes through `set_active_terminal` so history, the gradient, the
    /// preview carousel and the repaint stay consistent.
    fn activate_fallback_after_remote_removal(&mut self, pid: ProjectId) {
        let first_local = self
            .state
            .projects
            .iter()
            .find(|p| p.id == pid)
            .and_then(|p| p.terminals.first())
            .map(|t| t.id);
        match first_local {
            Some(tid) => self.set_active_terminal(tid),
            None => {
                let prev = self.state.active_terminal.take();
                self.start_gradient_transition(prev, None);
                self.mark_dirty();
            }
        }
    }

    /// Hand each host the `Wants` of its peers that changed since last time.
    pub(super) fn push_wants(&mut self) {
        let wants = self.remote_wants();
        let mut peers: Vec<PeerKey> = wants.keys().cloned().collect();
        peers.extend(
            self.remote_last_wants
                .keys()
                .filter(|k| !wants.contains_key(*k))
                .cloned(),
        );
        for peer in peers {
            let new = wants.get(&peer).cloned().unwrap_or_default();
            let old = self.remote_last_wants.get(&peer);
            if old.map_or(&[][..], |(_, w)| w.as_slice()) == new.as_slice() {
                continue;
            }
            let pid = self
                .state
                .remote
                .peer(&peer)
                .map(|p| p.project)
                .or_else(|| old.map(|(p, _)| *p));
            let Some(pid) = pid else {
                continue;
            };
            if let Some(host) = self.messaging.get(&pid) {
                host.set_wants(&peer, new.clone());
            }
            if new.is_empty() {
                self.remote_last_wants.remove(&peer);
            } else {
                self.remote_last_wants.insert(peer, (pid, new));
            }
        }
    }
}
