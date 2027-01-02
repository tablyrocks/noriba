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

#[derive(Default)]
pub(crate) struct FitSlots {
    /// By instance, each with the number of the `put` that made it.
    slots: HashMap<[u8; 16], (FitSlot, u64)>,
    puts: u64,
}

impl FitSlots {
    /// The newest fit replaces the older; `operated` is kept while the terminal stays the same.
    pub(crate) fn put(&mut self, mut slot: FitSlot) {
        match self.slots.get(&slot.instance) {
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
        self.puts += 1;
        self.slots.insert(slot.instance, (slot, self.puts));
    }

    /// The number of the `put` behind the slot of `instance`.
    pub(crate) fn stamp(&self, instance: &[u8; 16]) -> Option<u64> {
        self.slots.get(instance).map(|(_, n)| *n)
    }

    pub(crate) fn lost(&mut self, instance: &[u8; 16], now: Instant) {
        if let Some((slot, _)) = self.slots.get_mut(instance) {
            slot.lost_at = Some(now);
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
        fits.put(slot(1, 2, 160, true));
        fits.put(slot(1, 2, 150, false));
        assert_eq!(fits.take(Instant::now()), vec![slot(1, 2, 150, true)]);
    }

    #[test]
    fn a_fit_of_another_terminal_does_not_inherit_operated() {
        let mut fits = FitSlots::default();
        fits.put(slot(1, 2, 160, true));
        fits.put(slot(1, 3, 160, false));
        assert_eq!(fits.take(Instant::now()), vec![slot(1, 3, 160, false)]);
    }

    #[test]
    fn take_clears_operated_and_keeps_the_target() {
        let mut fits = FitSlots::default();
        fits.put(slot(1, 2, 160, true));
        let now = Instant::now();
        assert_eq!(fits.take(now), vec![slot(1, 2, 160, true)]);
        assert_eq!(fits.take(now), vec![slot(1, 2, 160, false)]);
    }

    #[test]
    fn a_lost_slot_stays_for_ten_seconds() {
        let mut fits = FitSlots::default();
        let start = Instant::now();
        fits.put(slot(1, 2, 160, false));
        fits.lost(&[1; 16], start);
        let kept = fits.take(start + Duration::from_millis(9900));
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].lost_at, Some(start));
        fits.put(slot(1, 2, 160, false));
        assert_eq!(fits.take(start + FIT_GRACE), vec![slot(1, 2, 160, false)]);
        fits.lost(&[1; 16], start);
        assert!(fits.take(start + FIT_GRACE).is_empty());
    }

    #[test]
    fn a_full_table_drops_the_longest_lost_slot_first() {
        let mut fits = FitSlots::default();
        let start = Instant::now();
        for n in 0..MAX_FIT_SLOTS as u8 {
            fits.put(slot(n, n, 160, false));
        }
        fits.lost(&[7; 16], start + Duration::from_secs(2));
        fits.lost(&[9; 16], start + Duration::from_secs(1));
        fits.put(slot(200, 1, 160, false));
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
}
