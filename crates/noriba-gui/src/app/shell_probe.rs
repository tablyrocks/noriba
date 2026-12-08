//! #359: applies the shell probe's answer (which shells this PC can start).

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

use super::App;
use crate::shell_probe::{FakeProbe, ProbeWorker};
use crate::state::shell_choice::ShellAvailability;

impl App {
    /// Apply the newest probe answer (non-blocking): keep it in the state and
    /// hand it to every open shell picker.
    pub(super) fn sync_shell_probe(&mut self) {
        let Some(a) = self.shell_probe.try_latest() else {
            return;
        };
        if a == self.state.shell_availability {
            return;
        }
        self.state.shell_availability = a;
        let mut picker_changed = false;
        for m in &mut self.state.modal_stack {
            if m.shell_availability().is_some() {
                m.set_shell_availability(a);
                picker_changed = true;
            }
        }
        // Only an open picker shows the answer; a bare state update asks for
        // no frame (the boot probe must not force one).
        if picker_changed {
            // The notes change the picker's height: declare the new size so
            // its native window follows (the surface step resizes it).
            self.sync_modal_surfaces();
            self.invalidate();
        }
    }

    /// Test helper: wait (at most 5 s) for the probe worker to go idle, then
    /// apply its answer.
    #[doc(hidden)]
    pub fn test_wait_shell_probe(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.shell_probe.is_idle() {
            assert!(
                Instant::now() < deadline,
                "the shell probe worker did not go idle within 5 s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        self.sync_shell_probe();
    }

    /// Test helper: swap in a worker whose probe answers `a`; returns the
    /// counter of probe calls. The old worker is dropped.
    #[doc(hidden)]
    pub fn test_set_shell_probe_answer(&mut self, a: ShellAvailability) -> Arc<AtomicUsize> {
        let probe = FakeProbe::new(a);
        let calls = probe.calls.clone();
        let wake = self.wake_fn.clone().unwrap_or_else(|| Arc::new(|| {}));
        self.shell_probe = ProbeWorker::spawn(Box::new(probe), wake);
        calls
    }
}
