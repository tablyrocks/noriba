//! #357: the credential epoch of each project's messaging on the App side (spec 5.7 "資格の世代").
//!
//! The epoch is the pair of the project's name and passcode (both normalized by the key derivation). Phase A keeps
//! one `EpochCred` per project that has messaging on; when the project's running settings switch to another pair
//! (a dialog save of a new passcode or name, a cleared passcode, a deleted project) the old epoch is ended here,
//! in one fixed order, before anything of the new one exists.

use std::collections::HashMap;

use noriba_messaging::crypto::normalize_secret_input;
use zeroize::Zeroizing;

use super::delivery_queue::DeliverySource;
use crate::state::ids::ProjectId;

/// What the epoch's credential is: wiped when it goes.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct EpochCred {
    pub name: String,
    pub passcode: Zeroizing<String>,
}

/// One step of ending an epoch, reported to the test seam in the order it happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EpochStep {
    /// The old host left service: nothing new is accepted by it from here on.
    OldHostTakenOut,
    /// The old registry was cut over (`farewell`: the host's own cleanup does it after the flush instead).
    OldRegistryCutOver { farewell: bool },
    /// The project's guard moved to the next epoch.
    GuardAdvanced,
    /// The old host was dropped (its cleanup runs off the UI thread).
    OldHostDropped,
    /// The new epoch's host is about to be built.
    NewHostStarting,
}

/// The credential of every project's live epoch, and the test seam that watches the order of a cutover.
#[derive(Default)]
pub(crate) struct MessagingEpochs {
    pub creds: HashMap<ProjectId, EpochCred>,
    pub probe: Option<Box<dyn Fn(ProjectId, EpochStep)>>,
}

impl super::App {
    /// Report one step of a cutover to the test seam (nothing is listening in production).
    pub(super) fn note_epoch_step(&self, pid: ProjectId, step: EpochStep) {
        if let Some(probe) = &self.messaging_epochs.probe {
            probe(pid, step);
        }
    }

    /// Make `(name, passcode)` the credential of `pid`'s live epoch. When it is another pair than the epoch that is
    /// live, that epoch ends first (`end_messaging_epoch`, without a farewell: the peers of the old epoch are
    /// told nothing under a credential that no longer applies, and a write after a cutover is refused, spec 5.7).
    /// A first start is not the end of anything: the guard has already moved on when the epoch before it ended.
    pub(super) fn begin_messaging_epoch(
        &mut self,
        pid: ProjectId,
        name: &str,
        passcode: &Zeroizing<String>,
    ) {
        // The pair is compared as the key derivation sees it (trimmed, NFC): a re-save that differs only in the
        // Unicode form derives the same key and is the same epoch (spec 5.7).
        let cred = EpochCred {
            name: normalize_secret_input(name),
            passcode: Zeroizing::new(normalize_secret_input(passcode)),
        };
        if self.messaging_epochs.creds.get(&pid) == Some(&cred) {
            return;
        }
        self.end_messaging_epoch(pid, false);
        self.messaging_epochs.creds.insert(pid, cred);
    }

    /// End `pid`'s credential epoch, if one is live, in this order (spec 5.7 "区切り"):
    /// the old host leaves service; its registry is cut over (a host that says goodbye leaves that to its own
    /// cleanup, after the flush); the builder of a host that was still starting is let go; the project's guard
    /// advances (keys, backoff, hints, notice counts cleared, both budgets full); the old host's undelivered input is
    /// drained and counted; the old host is dropped (its cleanup runs off the UI thread). Only then may the caller build the next epoch's host. Messages and replies of the
    /// old epoch that were not pasted yet are dropped and counted; the Enter of a paste already written is still
    /// pressed (`delivery_queue::drop_source`).
    pub(super) fn end_messaging_epoch(&mut self, pid: ProjectId, farewell: bool) {
        let had_epoch = self.messaging_epochs.creds.remove(&pid).is_some();
        let old = self.messaging.remove(&pid);
        let starting = self.messaging_starting.remove(&pid);
        self.messaging_failed.remove(&pid);
        if !had_epoch && old.is_none() && starting.is_none() {
            return;
        }
        self.note_epoch_step(pid, EpochStep::OldHostTakenOut);
        if let Some(old) = &old {
            if !farewell {
                old.registry().cutover();
            }
            self.note_epoch_step(pid, EpochStep::OldRegistryCutOver { farewell });
        }
        // The builder of a host still starting is let go before the guard advances: nothing waits in its channel
        // to be installed, and the host it finishes is stale at once (its handle is pinned).
        drop(starting);
        if let Some(net) = self.messaging_nets.get(&pid) {
            let epoch = net.guard.advance_epoch();
            // The roster the old credentials authenticated goes with the epoch, in the same step.
            net.directory.begin_epoch(epoch);
            // An outcome under the old passcode (a BadTag above all) means nothing under the new one.
            net.outcomes.begin_epoch(epoch);
            net.lan_peers.begin_epoch(epoch);
            self.note_epoch_step(pid, EpochStep::GuardAdvanced);
        }
        // What the old host had received and nobody applied yet belongs to the old epoch. Drained only now, with
        // the guard already moved on: a push that raced the switch either got in before it (and is counted here) or
        // is refused and counted by the queue / `push_input`. Both take their stale check and their insert under
        // the one lock this drain takes, so no push falls between the two.
        let mut discarded = old.as_ref().map_or(0, |h| {
            h.drain_incoming().len() + h.take_remote_inputs().len()
        });
        if old.is_some() {
            drop(old);
            self.forget_remote_project(pid);
            self.note_epoch_step(pid, EpochStep::OldHostDropped);
        }
        discarded += self.drop_undelivered_of_project(pid);
        if let Some(net) = self.messaging_nets.get(&pid) {
            net.guard.add_epoch_discards(discarded);
        }
    }

    /// Drop the messages and remote replies not yet pasted into any terminal of `pid`; how many.
    fn drop_undelivered_of_project(&mut self, pid: ProjectId) -> usize {
        let tids: Vec<_> = self
            .state
            .projects
            .iter()
            .find(|p| p.id == pid)
            .map(|p| p.terminals.iter().map(|t| t.id).collect())
            .unwrap_or_default();
        let mut dropped = 0;
        for tid in tids {
            if let Some(q) = self.deliveries.get_mut(&tid) {
                dropped += q.drop_source(DeliverySource::Message);
                dropped += q.drop_source(DeliverySource::RemoteReply);
            }
        }
        dropped
    }

    /// Test seam: `observer` runs synchronously at every step of every epoch cutover from now on, in the order they
    /// happen, so a test can look at the state of the world at that very step.
    #[cfg(test)]
    pub(crate) fn test_watch_epoch_steps(
        &mut self,
        observer: impl Fn(ProjectId, EpochStep) + 'static,
    ) {
        self.messaging_epochs.probe = Some(Box::new(observer));
    }
}
