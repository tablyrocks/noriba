//! #479: the publisher's newest `Fit` of each viewing PC. One value per authenticated peer instance: a newer fit
//! replaces the older one, so nothing queues up however fast a peer sends.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use noriba_messaging::mirror::{FitTarget, TerminalUuid};

/// How long the slot of a lost connection is kept, so a reconnect does not resize twice.
pub(crate) const FIT_GRACE: Duration = Duration::from_secs(10);
/// Slots kept at most; more than the connected peers can be, so only lost ones ever make room.
pub(crate) const MAX_FIT_SLOTS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FitSlot {
    pub(crate) instance: [u8; 16],
    pub(crate) host: String, // through `clean_host`
    pub(crate) target: Option<FitTarget>,
    /// A person operated it since the last `take`.
    pub(crate) operated: bool,
    pub(crate) epoch: u64,
    /// When its connection ended; `None` while connected.
    pub(crate) lost_at: Option<Instant>,
}

/// What a peer is to be told; the writer sends it when `rev` differs from the last one this connection sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DesiredFit {
    pub(crate) target: Option<FitTarget>,
    pub(crate) operated: bool,
    pub(crate) rev: u64,
}

#[derive(Default)]
pub(crate) struct FitSlots {
    /// By instance, each with the subscriber (connection) that put it.
    slots: HashMap<[u8; 16], (FitSlot, u64)>,
}

impl FitSlots {
    /// The newest fit replaces the older; `operated` is kept while the terminal stays the same. `owner` is the
    /// subscriber that sent it; subscriber ids only grow, so a late fit of a replaced connection is dropped.
    pub(crate) fn put(&mut self, mut slot: FitSlot, owner: u64) {
        match self.slots.get(&slot.instance) {
            Some((_, newer)) if *newer > owner => return,
            Some((old, _)) => {
                let terminal = |t: Option<FitTarget>| t.map(|t| t.terminal);
                slot.operated |= old.operated && terminal(old.target) == terminal(slot.target);
            }
            None if self.slots.len() >= MAX_FIT_SLOTS => {
                let longest_lost = self
                    .slots
                    .values()
                    .filter_map(|(s, _)| s.lost_at.map(|at| (at, s.instance)))
                    .min();
                let Some((_, instance)) = longest_lost else {
                    return;
                };
                self.slots.remove(&instance);
            }
            None => {}
        }
        self.slots.insert(slot.instance, (slot, owner));
    }

    /// The connection of `owner` ended: marks its slot, unless a newer connection has put a fit since. The first
    /// loss stays; answers whether a slot was marked.
    pub(crate) fn lost(&mut self, owner: u64, now: Instant) -> bool {
        let own = self
            .slots
            .values_mut()
            .find(|(slot, by)| *by == owner && slot.lost_at.is_none());
        match own {
            Some((slot, _)) => {
                slot.lost_at = Some(now);
                true
            }
            None => false,
        }
    }

    /// Forget the target of `instance` unless it is in `wants`.
    pub(crate) fn retain_wanted(&mut self, instance: &[u8; 16], wants: &HashSet<TerminalUuid>) {
        if let Some((slot, _)) = self.slots.get_mut(instance)
            && slot.target.is_some_and(|t| !wants.contains(&t.terminal))
        {
            slot.target = None;
            slot.operated = false;
        }
    }

    pub(crate) fn drop_terminal(&mut self, id: &TerminalUuid) {
        for (slot, _) in self.slots.values_mut() {
            if slot.target.is_some_and(|t| t.terminal == *id) {
                slot.target = None;
                slot.operated = false;
            }
        }
    }

    /// How many slots name a terminal: a change tells the caller that the UI thread has something to see.
    pub(crate) fn targeted(&self) -> usize {
        self.slots
            .values()
            .filter(|(s, _)| s.target.is_some())
            .count()
    }

    /// Every slot, `operated` cleared behind it; slots lost for `FIT_GRACE` are removed first.
    pub(crate) fn take(&mut self, now: Instant) -> Vec<FitSlot> {
        self.slots.retain(|_, (s, _)| {
            s.lost_at
                .is_none_or(|at| now.saturating_duration_since(at) < FIT_GRACE)
        });
        self.slots
            .values_mut()
            .map(|(s, _)| {
                let taken = s.clone();
                s.operated = false;
                taken
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(n: u8, terminal: u8, cols: u16, operated: bool) -> FitSlot {
        FitSlot {
            instance: [n; 16],
            host: "h".into(),
            target: Some(FitTarget {
                terminal: [terminal; 16],
                cols,
                lines: 45,
            }),
            operated,
            epoch: 0,
            lost_at: None,
        }
    }

    #[test]
    fn a_newer_fit_of_the_same_terminal_keeps_operated() {
        let mut fits = FitSlots::default();
        fits.put(slot(1, 2, 160, true), 1);
        fits.put(slot(1, 2, 150, false), 1);
        assert_eq!(fits.take(Instant::now()), vec![slot(1, 2, 150, true)]);
    }

    #[test]
    fn a_fit_of_another_terminal_does_not_inherit_operated() {
        let mut fits = FitSlots::default();
        fits.put(slot(1, 2, 160, true), 1);
        fits.put(slot(1, 3, 160, false), 1);
        assert_eq!(fits.take(Instant::now()), vec![slot(1, 3, 160, false)]);
    }

    #[test]
    fn take_clears_operated_and_keeps_the_target() {
        let mut fits = FitSlots::default();
        fits.put(slot(1, 2, 160, true), 1);
        let now = Instant::now();
        assert_eq!(fits.take(now), vec![slot(1, 2, 160, true)]);
        assert_eq!(fits.take(now), vec![slot(1, 2, 160, false)]);
    }

    #[test]
    fn a_lost_slot_stays_for_ten_seconds() {
        let mut fits = FitSlots::default();
        let start = Instant::now();
        fits.put(slot(1, 2, 160, false), 1);
        fits.lost(1, start);
        let kept = fits.take(start + Duration::from_millis(9900));
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].lost_at, Some(start));
        fits.put(slot(1, 2, 160, false), 1);
        assert_eq!(fits.take(start + FIT_GRACE), vec![slot(1, 2, 160, false)]);
        fits.lost(1, start);
        assert!(fits.take(start + FIT_GRACE).is_empty());
    }

    #[test]
    fn a_full_table_drops_the_longest_lost_slot_first() {
        let mut fits = FitSlots::default();
        let start = Instant::now();
        for n in 0..MAX_FIT_SLOTS as u8 {
            fits.put(slot(n, n, 160, false), n.into());
        }
        fits.lost(7, start + Duration::from_secs(2));
        fits.lost(9, start + Duration::from_secs(1));
        fits.put(slot(200, 1, 160, false), 200);
        let kept: HashSet<u8> = fits
            .take(start + Duration::from_secs(3))
            .iter()
            .map(|s| s.instance[0])
            .collect();
        let expected: HashSet<u8> = (0..MAX_FIT_SLOTS as u8)
            .filter(|n| *n != 9)
            .chain([200])
            .collect();
        assert_eq!(kept, expected);
    }

    #[test]
    fn a_second_loss_does_not_restart_the_grace() {
        let mut fits = FitSlots::default();
        let start = Instant::now();
        fits.put(slot(1, 2, 160, false), 1);
        fits.lost(1, start);
        fits.lost(1, start + Duration::from_secs(9));
        assert!(fits.take(start + FIT_GRACE).is_empty());
    }

    #[test]
    fn the_end_of_a_subscriber_that_is_no_longer_the_owner_marks_nothing() {
        let mut fits = FitSlots::default();
        let now = Instant::now();
        fits.put(slot(1, 2, 160, false), 1);
        fits.put(slot(1, 2, 150, false), 2);
        assert!(!fits.lost(1, now));
        assert_eq!(fits.take(now), vec![slot(1, 2, 150, false)]);
        assert!(fits.lost(2, now));
    }

    #[test]
    fn a_late_fit_of_a_replaced_connection_is_dropped() {
        let mut fits = FitSlots::default();
        fits.put(slot(1, 2, 150, false), 2);
        fits.put(slot(1, 3, 160, true), 1);
        assert_eq!(fits.take(Instant::now()), vec![slot(1, 2, 150, false)]);
    }

    #[test]
    fn a_cleared_target_takes_operated_with_it() {
        let now = Instant::now();
        let mut fits = FitSlots::default();
        fits.put(slot(1, 2, 160, true), 1);
        fits.retain_wanted(&[1; 16], &HashSet::new());
        fits.put(slot(3, 4, 160, true), 3);
        fits.drop_terminal(&[4; 16]);
        let got = fits.take(now);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|s| s.target.is_none() && !s.operated));
    }
}
