//! Cleanup of a dropped `MessagingHost` off the UI thread (spec 5.7, "片付け").
//!
//! A host is dropped on the UI thread (a project rename / passcode change / delete in Phase A, or
//! exit). Joining its accept thread and the mDNS unregister with its confirmation wait can take
//! seconds, so `Drop` hands them to a cleanup thread through [`spawn_cleanup`] and returns. If that
//! thread cannot be spawned the work is detached and logged, still without a wait. Only app exit
//! waits, for at most [`EXIT_CLEANUP_WAIT`], through [`wait_for_cleanups`].

use std::io;
use std::sync::{Arc, Condvar, LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How long app exit waits for the cleanups still running. A cleanup is the farewell flush (up to
/// `FAREWELL_FLUSH_WAIT`, 500 ms, only while a subscriber's writer is stuck), one accept-thread join
/// (the listener polls every 50 ms) plus unregisters that each give up after `DAEMON_REPLY_WAIT`
/// (1 s) and the daemon shutdown wait; 2 s lets the common case (one or two hosts) say Goodbye
/// before the process ends, yet a wedged daemon never holds the exit longer. Past it the cleanup
/// is abandoned: the process ending takes its threads and sockets with it.
pub const EXIT_CLEANUP_WAIT: Duration = Duration::from_secs(2);

/// Counts the cleanups that are running, so exit can wait for them with a bound.
pub struct Tracker {
    running: Mutex<usize>,
    idle: Condvar,
}

impl Tracker {
    pub fn new() -> Self {
        Self {
            running: Mutex::new(0),
            idle: Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, usize> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Cleanups running now.
    pub fn running(&self) -> usize {
        *self.lock()
    }

    /// Waits until no cleanup runs or `bound` has passed; `true` when none is left. Never waits
    /// longer than `bound`: a cleanup still running after it is abandoned by the caller.
    pub fn wait(&self, bound: Duration) -> bool {
        let deadline = Instant::now() + bound;
        let mut n = self.lock();
        while *n > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            n = self
                .idle
                .wait_timeout(n, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    fn begin(&self) {
        *self.lock() += 1;
    }

    fn end(&self) {
        let mut n = self.lock();
        *n = n.saturating_sub(1);
        if *n == 0 {
            self.idle.notify_all();
        }
    }

    /// Runs `run(work)` on a new cleanup thread, counted until it ends (also by a panic). When the
    /// thread cannot be spawned, `work` comes back to `detach` on this thread; `detach` must not
    /// wait. Returns whether the thread was spawned.
    pub fn spawn<W: Send + 'static>(
        self: &Arc<Self>,
        work: W,
        run: impl FnOnce(W) + Send + 'static,
        detach: impl FnOnce(W),
    ) -> bool {
        // The closure given to the thread owns the work only through this slot: a failed spawn
        // drops the closure, and the work must survive that to be detached by hand.
        let slot = Arc::new(Mutex::new(Some(work)));
        let thread_slot = slot.clone();
        let tracker = self.clone();
        tracker.begin();
        let spawned = if seams().fail_spawn {
            Err(io::Error::other("cleanup thread spawn refused (test seam)"))
        } else {
            thread::Builder::new()
                .name("noriba-messaging-cleanup".into())
                .spawn(move || {
                    let _end = EndGuard(tracker);
                    let work = thread_slot
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    if let Some(work) = work {
                        run(work);
                    }
                })
        };
        match spawned {
            Ok(_) => true,
            Err(e) => {
                tracing::warn!("messaging: host cleanup thread not spawned, detaching: {e}");
                self.end();
                let work = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
                if let Some(work) = work {
                    detach(work);
                }
                false
            }
        }
    }
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

struct EndGuard(Arc<Tracker>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        self.0.end();
    }
}

static GLOBAL: LazyLock<Arc<Tracker>> = LazyLock::new(|| Arc::new(Tracker::new()));

/// The tracker every host's cleanup is counted in.
pub fn tracker() -> &'static Arc<Tracker> {
    &GLOBAL
}

/// App exit: waits for the outstanding host cleanups for at most `bound` (use
/// [`EXIT_CLEANUP_WAIT`]). `true` when none is left. Never call it from anywhere else.
pub fn wait_for_cleanups(bound: Duration) -> bool {
    GLOBAL.wait(bound)
}

/// Where a cleanup's steps happened, for tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanupEvent {
    /// The accept thread was joined, on this thread.
    Joined(thread::ThreadId),
    /// The mDNS unregisters of the host's terminals finished, on this thread.
    Unregistered(thread::ThreadId),
    /// The cleanup thread could not be spawned; the work was detached.
    Detached,
}

/// Test hooks, per calling thread (the host's `Drop` and its construction read them on the thread
/// that runs them, so parallel tests do not see each other's).
#[derive(Clone, Default)]
pub struct CleanupSeams {
    /// Every cleanup thread spawn on this thread fails while this is set.
    pub fail_spawn: bool,
    /// The accept loop of a host built on this thread sleeps this long every turn.
    pub listener_stall: Duration,
    /// The cleanup sleeps this long before the unregisters (a slow daemon).
    pub unregister_stall: Duration,
    /// How long the cleanup waits for the subscribers' farewell to leave before it cuts the epoch over; `None` is
    /// the production `FAREWELL_FLUSH_WAIT`. A test sets it well above the machine's scheduling jitter.
    pub farewell_flush: Option<Duration>,
    /// Receives a `CleanupEvent` as each cleanup step finishes, so a test can wait on it and see which thread
    /// ran it.
    pub probe: Option<std::sync::mpsc::Sender<CleanupEvent>>,
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static SEAMS: std::cell::RefCell<CleanupSeams> = std::cell::RefCell::new(CleanupSeams::default());
}

/// Installs `s` for this thread; `CleanupSeams::default()` clears it.
#[cfg(any(test, feature = "test-support"))]
pub fn set_cleanup_seams(s: CleanupSeams) {
    SEAMS.with(|c| *c.borrow_mut() = s);
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) fn seams() -> CleanupSeams {
    SEAMS.with(|c| c.borrow().clone())
}

#[cfg(not(any(test, feature = "test-support")))]
pub(crate) fn seams() -> CleanupSeams {
    CleanupSeams::default()
}

#[cfg(test)]
#[path = "host_cleanup_tests.rs"]
mod tests;
