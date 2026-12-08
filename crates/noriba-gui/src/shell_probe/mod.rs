//! #359: finds out which shells this machine has (PowerShell 5 / 7, WSL).

pub mod path_search;
pub mod worker;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::state::shell_choice::ShellAvailability;

pub use path_search::find_on_path;
pub use worker::ProbeWorker;

/// Finds out which shells this machine has; run on the probe worker thread.
pub trait ShellProbe: Send {
    fn probe(&mut self) -> ShellAvailability;
}

/// macOS / other OSes: nothing to probe; every shell counts as available.
pub struct NullProbe;

impl ShellProbe for NullProbe {
    fn probe(&mut self) -> ShellAvailability {
        ShellAvailability::default()
    }
}

/// Tests: answers `answer`, counts calls, panics on call number `panic_on_call` (1-based).
pub struct FakeProbe {
    pub answer: ShellAvailability,
    pub calls: Arc<AtomicUsize>,
    pub panic_on_call: Option<usize>,
}

impl FakeProbe {
    pub fn new(answer: ShellAvailability) -> Self {
        Self {
            answer,
            calls: Arc::new(AtomicUsize::new(0)),
            panic_on_call: None,
        }
    }

    /// Every shell present (`Some(true)` for all three).
    pub fn available() -> Self {
        Self::new(ShellAvailability {
            ps5: Some(true),
            ps7: Some(true),
            wsl: Some(true),
        })
    }
}

impl ShellProbe for FakeProbe {
    fn probe(&mut self) -> ShellAvailability {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if self.panic_on_call == Some(n) {
            panic!("FakeProbe: panic on call {n}");
        }
        self.answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_probe_answers_the_default() {
        assert_eq!(NullProbe.probe(), ShellAvailability::default());
    }

    #[test]
    fn fake_probe_answers_and_counts() {
        let a = ShellAvailability {
            ps5: Some(false),
            ps7: None,
            wsl: Some(true),
        };
        let mut p = FakeProbe::new(a);
        let calls = p.calls.clone();
        assert_eq!(p.probe(), a);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(p.probe(), a);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn available_is_all_some_true() {
        let a = FakeProbe::available().probe();
        assert_eq!((a.ps5, a.ps7, a.wsl), (Some(true), Some(true), Some(true)));
    }

    #[test]
    fn panics_only_on_the_chosen_call() {
        let mut p = FakeProbe::available();
        p.panic_on_call = Some(2);
        p.probe();
        let second = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.probe()));
        assert!(second.is_err());
        p.probe();
    }
}
