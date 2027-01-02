//! The mirror-facing side of `MessagingHost` (#87): publishing to
//! subscribers, the watcher's inbox and wants, and remote input.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use noriba_messaging::mirror::{
    FitTarget, InputAction, InputOutcome, TerminalState, TerminalUuid, WaitKinds, WireList,
};

use super::MessagingHost;
use crate::messaging::mirror_fits::FitSlot;
use crate::messaging::mirror_publish::ScreenSnapshot;
use crate::messaging::mirror_watch::{MirrorWatcher, PeerKey, RemoteInbox};
use crate::messaging::remote_input::{IncomingInput, IncomingSeen};

impl MessagingHost {
    /// This host's mirror instance id.
    pub fn instance(&self) -> [u8; 16] {
        self.instance
    }

    /// Makes this host the one the project's guard knows: its instance becomes the owner of every ticket, so the
    /// tickets of the host it replaces end (the peers bound theirs to the old instance). The App calls this when
    /// the host is installed, not when it is built: a build that is discarded must not end the installed host's
    /// tickets.
    pub fn adopt_instance(&self) {
        self.parts.guard.set_own_instance(self.instance);
    }

    /// Mirror subscribers connected right now.
    pub fn viewers(&self) -> usize {
        self.publishers.viewers()
    }

    /// Replies typed on viewing machines, in arrival order (UI thread).
    pub fn take_remote_inputs(&self) -> Vec<IncomingInput> {
        self.publishers.take_inputs()
    }

    /// #155: `Seen` frames from viewing machines, in arrival order (UI thread).
    pub fn take_remote_seens(&self) -> Vec<IncomingSeen> {
        self.publishers.take_seens()
    }

    /// #479: the newest fit of each viewing machine (UI thread).
    pub(crate) fn take_remote_fits(&self, now: Instant) -> Vec<FitSlot> {
        self.publishers.take_fits(now)
    }

    /// Answers the `Input` `seq` of `subscriber`; nothing when it is gone.
    pub fn reply_remote_input(&self, subscriber: u64, seq: u64, outcome: InputOutcome) {
        self.publishers.reply_input(subscriber, seq, outcome);
    }

    /// Test seam: pushes into the queue the subscriber reader uses (a full
    /// queue drops it). Used by the publisher-side App tests (Task 5); inert
    /// unless called.
    #[doc(hidden)]
    pub fn test_push_remote_input(&self, input: IncomingInput) {
        self.publishers.push_input(input, &self.parts.guard);
    }

    /// Test seam: the `app_version` this host announces in its mirror `Hello`
    /// (for an old-peer test). Set it before any subscriber connects; inert
    /// unless called.
    #[doc(hidden)]
    pub fn test_set_mirror_app_version(&self, version: &str) {
        self.mirror_gate.set_app_version(version);
    }

    /// The terminals any subscriber asked screens for.
    pub fn mirror_wants(&self) -> HashSet<TerminalUuid> {
        self.publishers.wants()
    }

    pub fn publish_terminals(&self, all: Vec<TerminalState>, kinds: WaitKinds) {
        self.publishers.publish_terminals(all, kinds);
    }

    pub fn publish_gone(&self, id: TerminalUuid) {
        self.publishers.publish_gone(id);
    }

    pub fn publish_screen(&self, snapshot: Arc<ScreenSnapshot>) {
        self.publishers.publish_screen(snapshot);
    }

    /// See `MirrorPublishers::publish_list`.
    pub fn publish_list(&self, id: TerminalUuid, list: Option<(u64, WireList)>) {
        self.publishers.publish_list(id, list);
    }

    /// See `MirrorPublishers::list_rev`.
    pub fn mirror_list_rev(&self, id: TerminalUuid) -> Option<u64> {
        self.publishers.list_rev(&id)
    }

    /// What the mirror watcher collected from other hosts; the UI thread drains it.
    pub fn remote_inbox(&self) -> Arc<Mutex<RemoteInbox>> {
        self.watcher
            .as_ref()
            .map(MirrorWatcher::inbox)
            .unwrap_or_default()
    }

    pub fn set_wants(&self, peer: &PeerKey, terminals: Vec<TerminalUuid>) {
        if let Some(w) = &self.watcher {
            w.set_wants(peer, terminals);
        }
    }

    /// See `MirrorWatcher::set_fit`.
    pub(crate) fn set_remote_fit(&self, peer: &PeerKey, target: Option<FitTarget>, operated: bool) {
        if let Some(w) = &self.watcher {
            w.set_fit(peer, target, operated);
        }
    }

    /// See `MirrorWatcher::settle_fit`.
    pub(crate) fn settle_remote_fit(&self, peer: &PeerKey) {
        if let Some(w) = &self.watcher {
            w.settle_fit(peer);
        }
    }

    /// See `MirrorWatcher::forget_peer`.
    pub fn forget_peer(&self, peer: &PeerKey) {
        if let Some(w) = &self.watcher {
            w.forget_peer(peer);
        }
    }

    /// See `MirrorWatcher::send_remote_input`.
    pub fn send_remote_input(
        &self,
        peer: &PeerKey,
        seq: u64,
        terminal: TerminalUuid,
        action: InputAction,
    ) -> bool {
        self.watcher
            .as_ref()
            .is_some_and(|w| w.send_remote_input(peer, seq, terminal, action))
    }

    /// See `MirrorWatcher::send_seen`.
    pub fn send_remote_seen(&self, peer: &PeerKey, terminal: TerminalUuid, epoch: u64) -> bool {
        self.watcher
            .as_ref()
            .is_some_and(|w| w.send_seen(peer, terminal, epoch))
    }

    /// Test seam: see `MirrorWatcher::test_hold_input_writers`.
    #[doc(hidden)]
    pub fn test_hold_remote_input_writers(&self, hold: bool) {
        if let Some(w) = &self.watcher {
            w.test_hold_input_writers(hold);
        }
    }

    /// See `MirrorWatcher::peer_last_heard`.
    pub fn peer_last_heard(&self, peer: &PeerKey) -> Option<Instant> {
        self.watcher.as_ref()?.peer_last_heard(peer)
    }

    /// Test seam: see `MirrorWatcher::test_desired_fit`.
    #[cfg(test)]
    pub(crate) fn test_desired_fit(&self, peer: &PeerKey) -> Option<(Option<FitTarget>, bool)> {
        self.watcher.as_ref()?.test_desired_fit(peer)
    }

    #[doc(hidden)]
    pub fn test_mirror_desired_len(&self) -> usize {
        self.watcher
            .as_ref()
            .map_or(0, MirrorWatcher::test_desired_len)
    }
}
