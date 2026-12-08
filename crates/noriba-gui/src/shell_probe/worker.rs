//! #359: runs every `ShellProbe` call on one background thread.
//!
//! A probe reads PATH entries and the registry, which can be slow (a network
//! drive on PATH), so the UI thread only calls `request` and later polls
//! `try_latest`. Requests made during a run collapse into one more run. The
//! worker wakes the UI after each result.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use noriba_pty::WakeFn;

use super::ShellProbe;
use crate::state::shell_choice::ShellAvailability;

/// Handle to the probe thread. Dropping it never joins: the thread ends once
/// its job channel closes.
pub struct ProbeWorker {
    /// `None` when the thread could not be spawned.
    jobs: Option<Sender<()>>,
    out_tx: Sender<ShellAvailability>,
    rx: Receiver<ShellAvailability>,
    wake: WakeFn,
    /// A probe is running or has been sent to the thread.
    in_flight: Arc<AtomicBool>,
    /// A request arrived during a run; one more run is owed.
    queued: Arc<AtomicBool>,
}

impl ProbeWorker {
    /// Spawn thread "noriba-shell-probe"; call `wake` after every result is sent.
    pub fn spawn(probe: Box<dyn ShellProbe>, wake: WakeFn) -> Self {
        let (job_tx, job_rx) = channel::<()>();
        let (out_tx, rx) = channel::<ShellAvailability>();
        let in_flight = Arc::new(AtomicBool::new(false));
        let queued = Arc::new(AtomicBool::new(false));
        let spawned = std::thread::Builder::new()
            .name("noriba-shell-probe".into())
            .spawn({
                let out_tx = out_tx.clone();
                let wake = wake.clone();
                let in_flight = in_flight.clone();
                let queued = queued.clone();
                move || {
                    let mut probe = probe;
                    // Set once the probe panicked: it is not called again, but
                    // every later request is still answered (every shell counts
                    // as available), so the UI never waits for a result.
                    //
                    // Where this applies: in the shipped app the crash panic
                    // hook runs first and ends the process, so a probe panic
                    // never reaches this catch. It matters only for a
                    // hook-less run (tests): defence in depth.
                    let mut broken = false;
                    while job_rx.recv().is_ok() {
                        loop {
                            let result = if broken {
                                ShellAvailability::default()
                            } else {
                                match std::panic::catch_unwind(AssertUnwindSafe(|| probe.probe()))
                                {
                                    Ok(r) => r,
                                    Err(_) => {
                                        tracing::warn!(
                                            "the shell probe panicked; shells now count as available"
                                        );
                                        broken = true;
                                        ShellAvailability::default()
                                    }
                                }
                            };
                            let _ = out_tx.send(result);
                            wake();
                            // Clear `in_flight` only after looking at `queued`,
                            // then look once more: a request that set `queued`
                            // between the two steps must not be lost.
                            if queued.swap(false, Ordering::SeqCst) {
                                continue;
                            }
                            in_flight.store(false, Ordering::SeqCst);
                            if queued.swap(false, Ordering::SeqCst)
                                && !in_flight.swap(true, Ordering::SeqCst)
                            {
                                continue;
                            }
                            break;
                        }
                    }
                }
            });
        let jobs = match spawned {
            Ok(_) => Some(job_tx),
            Err(e) => {
                tracing::warn!("cannot start the shell probe thread: {e}");
                None
            }
        };
        Self {
            jobs,
            out_tx,
            rx,
            wake,
            in_flight,
            queued,
        }
    }

    /// Ask for a probe. While one is running, at most one more is queued
    /// (any number of requests during a run collapse into that one).
    pub fn request(&self) {
        let Some(jobs) = &self.jobs else {
            // No thread: every shell counts as available.
            let _ = self.out_tx.send(ShellAvailability::default());
            (self.wake)();
            return;
        };
        if !self.in_flight.swap(true, Ordering::SeqCst) {
            self.send_job(jobs);
            return;
        }
        self.queued.store(true, Ordering::SeqCst);
        // The thread may have gone idle between our swap and the store above;
        // claim the queued run ourselves in that case.
        if !self.in_flight.load(Ordering::SeqCst)
            && self.queued.swap(false, Ordering::SeqCst)
            && !self.in_flight.swap(true, Ordering::SeqCst)
        {
            self.send_job(jobs);
        }
    }

    /// Hand one run to the thread; a dead thread answers like the no-thread path.
    fn send_job(&self, jobs: &Sender<()>) {
        if jobs.send(()).is_err() {
            tracing::warn!("the shell probe thread is gone; shells count as available");
            self.in_flight.store(false, Ordering::SeqCst);
            let _ = self.out_tx.send(ShellAvailability::default());
            (self.wake)();
        }
    }

    /// The newest finished result, if any; older unread results are dropped. Non-blocking.
    pub fn try_latest(&self) -> Option<ShellAvailability> {
        let mut latest = None;
        while let Ok(r) = self.rx.try_recv() {
            latest = Some(r);
        }
        latest
    }

    /// True when no probe is running or queued.
    pub fn is_idle(&self) -> bool {
        !self.in_flight.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    fn without_thread(wake: WakeFn) -> Self {
        let (out_tx, rx) = channel();
        Self {
            jobs: None,
            out_tx,
            rx,
            wake,
            in_flight: Arc::new(AtomicBool::new(false)),
            queued: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::shell_probe::FakeProbe;

    fn counting_wake() -> (WakeFn, Arc<AtomicUsize>) {
        let n = Arc::new(AtomicUsize::new(0));
        let n2 = n.clone();
        let wake: WakeFn = Arc::new(move || {
            n2.fetch_add(1, Ordering::SeqCst);
        });
        (wake, n)
    }

    fn wait_idle(w: &ProbeWorker) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !w.is_idle() {
            assert!(Instant::now() < deadline, "worker never went idle");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Sleeps 50 ms per call and counts calls.
    struct SlowProbe {
        calls: Arc<AtomicUsize>,
        answer: ShellAvailability,
    }

    impl ShellProbe for SlowProbe {
        fn probe(&mut self) -> ShellAvailability {
            self.calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(50));
            self.answer
        }
    }

    fn answer() -> ShellAvailability {
        ShellAvailability {
            ps5: Some(true),
            ps7: Some(false),
            wsl: Some(true),
        }
    }

    #[test]
    fn one_request_yields_one_result_and_one_wake() {
        let (wake, wakes) = counting_wake();
        let w = ProbeWorker::spawn(Box::new(FakeProbe::new(answer())), wake);
        w.request();
        wait_idle(&w);
        assert_eq!(w.try_latest(), Some(answer()));
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(w.try_latest(), None);
    }

    #[test]
    fn rapid_requests_collapse_into_at_most_one_extra_run() {
        let (wake, _) = counting_wake();
        let calls = Arc::new(AtomicUsize::new(0));
        let probe = SlowProbe {
            calls: calls.clone(),
            answer: answer(),
        };
        let w = ProbeWorker::spawn(Box::new(probe), wake);
        for _ in 0..10 {
            w.request();
        }
        wait_idle(&w);
        let n = calls.load(Ordering::SeqCst);
        assert!((1..=2).contains(&n), "probe ran {n} times");
        assert!(w.try_latest().is_some());
    }

    #[test]
    fn a_request_after_idle_runs_again() {
        let (wake, _) = counting_wake();
        let probe = FakeProbe::new(answer());
        let calls = probe.calls.clone();
        let w = ProbeWorker::spawn(Box::new(probe), wake);
        w.request();
        wait_idle(&w);
        w.request();
        wait_idle(&w);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_probe_that_panics_counts_every_shell_as_available_from_then_on() {
        let (wake, _) = counting_wake();
        let mut probe = FakeProbe::new(answer());
        probe.panic_on_call = Some(1);
        let calls = probe.calls.clone();
        let w = ProbeWorker::spawn(Box::new(probe), wake);
        w.request();
        wait_idle(&w);
        assert_eq!(w.try_latest(), Some(ShellAvailability::default()));
        w.request();
        wait_idle(&w);
        assert_eq!(w.try_latest(), Some(ShellAvailability::default()));
        assert_eq!(calls.load(Ordering::SeqCst), 1, "probe is not called again");
        assert!(w.is_idle());
    }

    #[test]
    fn a_worker_without_a_thread_answers_with_the_default() {
        let (wake, wakes) = counting_wake();
        let w = ProbeWorker::without_thread(wake);
        w.request();
        assert_eq!(w.try_latest(), Some(ShellAvailability::default()));
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert!(w.is_idle());
    }
}
