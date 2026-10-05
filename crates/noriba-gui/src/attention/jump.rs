//! "Next waiting terminal" (spec §3.6). Stateless: the order is the
//! waits' start times (oldest first, ties by id), and the target is the
//! one after the active terminal. Jumping makes the target active, so
//! pressing again moves on without remembering anything.

use std::time::Instant;

use crate::state::ids::TerminalId;

pub fn next_waiting(
    waiting: &[(TerminalId, Instant)],
    active: Option<TerminalId>,
) -> Option<TerminalId> {
    let mut order = waiting.to_vec();
    order.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    let position = active.and_then(|tid| order.iter().position(|(t, _)| *t == tid));
    match position {
        None => order.first().map(|(t, _)| *t),
        Some(_) if order.len() == 1 => None,
        Some(i) => Some(order[(i + 1) % order.len()].0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn ids(n: usize) -> Vec<TerminalId> {
        (0..n).map(|_| TerminalId::new()).collect()
    }

    #[test]
    fn nothing_waiting_goes_nowhere() {
        assert_eq!(next_waiting(&[], None), None);
        assert_eq!(next_waiting(&[], Some(TerminalId::new())), None);
    }

    #[test]
    fn from_outside_the_list_goes_to_the_oldest() {
        let t = ids(3);
        let t0 = Instant::now();
        let waiting = [
            (t[0], t0 + Duration::from_secs(2)),
            (t[1], t0),
            (t[2], t0 + Duration::from_secs(1)),
        ];
        assert_eq!(next_waiting(&waiting, None), Some(t[1]));
        assert_eq!(next_waiting(&waiting, Some(TerminalId::new())), Some(t[1]));
    }

    #[test]
    fn from_inside_the_list_goes_to_the_next_and_wraps() {
        let t = ids(3);
        let t0 = Instant::now();
        let waiting = [
            (t[0], t0),
            (t[1], t0 + Duration::from_secs(1)),
            (t[2], t0 + Duration::from_secs(2)),
        ];
        assert_eq!(next_waiting(&waiting, Some(t[0])), Some(t[1]));
        assert_eq!(next_waiting(&waiting, Some(t[1])), Some(t[2]));
        assert_eq!(next_waiting(&waiting, Some(t[2])), Some(t[0]));
    }

    #[test]
    fn a_single_waiting_terminal_that_is_active_goes_nowhere() {
        let t = ids(1);
        let waiting = [(t[0], Instant::now())];
        assert_eq!(next_waiting(&waiting, Some(t[0])), None);
        assert_eq!(next_waiting(&waiting, None), Some(t[0]));
    }

    #[test]
    fn equal_since_is_ordered_by_terminal_id() {
        let mut t = ids(2);
        t.sort();
        let t0 = Instant::now();
        let waiting = [(t[1], t0), (t[0], t0)];
        assert_eq!(next_waiting(&waiting, None), Some(t[0]));
        assert_eq!(next_waiting(&waiting, Some(t[0])), Some(t[1]));
    }
}
