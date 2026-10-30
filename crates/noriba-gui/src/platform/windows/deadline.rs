//! v0.5.10 (spec §5 D): frame requests that survive `wnd_proc`'s post-paint
//! `ValidateRect`, and deadline wake-ups.
//!
//! `Window::request_frame_after_render` posts `WM_NORIBA_WAKE`: a posted
//! message is handled after the current `WM_PAINT` returns (and after its
//! `ValidateRect`), where the wake arm turns it into an `InvalidateRect`.
//! An `InvalidateRect` made inside `render` is wiped by that `ValidateRect`.
//!
//! `Window::request_frame_at` hands a deadline to one process-wide thread
//! that sleeps on a `Condvar` until the earliest pending deadline and then
//! posts `WM_NORIBA_DEADLINE` (no thread per deadline; `SetTimer` is
//! unreliable in this app, see `timer.rs`). Each window keeps only its
//! earliest pending deadline; it is forgotten once posted.

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::thread;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, PostMessageW};

use super::Window;
use super::timer::{
    WAKE_WPARAM_DEFERRED_WAKE, WAKE_WPARAM_EXPLICIT, WM_NORIBA_DEADLINE, WM_NORIBA_WAKE,
};

/// HWND (squashed to `isize`, it crosses threads) -> earliest deadline.
static PENDING: Mutex<BTreeMap<isize, Instant>> = Mutex::new(BTreeMap::new());
static CHANGED: Condvar = Condvar::new();
static START: Once = Once::new();

fn pending() -> MutexGuard<'static, BTreeMap<isize, Instant>> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Spawn the deadline thread once per process. Called by `run_event_loop`
/// and on the first request (test windows run no event loop).
pub(super) fn start() {
    START.call_once(|| {
        if let Err(e) = thread::Builder::new()
            .name("noriba-deadline".into())
            .spawn(thread_body)
        {
            tracing::warn!(error = %e, "failed to start the deadline thread");
        }
    });
}

/// Keep `at` for `hwnd` unless an earlier (or equal) deadline is pending.
fn arm(hwnd: isize, at: Instant) {
    start();
    let mut pending = pending();
    if pending.get(&hwnd).is_some_and(|&cur| cur <= at) {
        return;
    }
    pending.insert(hwnd, at);
    CHANGED.notify_one();
}

fn thread_body() {
    let mut guard = pending();
    loop {
        let now = Instant::now();
        let due: Vec<isize> = guard
            .iter()
            .filter(|&(_, &at)| at <= now)
            .map(|(&hwnd, _)| hwnd)
            .collect();
        if !due.is_empty() {
            for hwnd in &due {
                guard.remove(hwnd);
            }
            drop(guard);
            for hwnd in due {
                // SAFETY: PostMessageW only queues a message and reads no
                // memory through the handle; a window destroyed meanwhile
                // makes it fail harmlessly (the result is ignored).
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd as *mut _)),
                        WM_NORIBA_DEADLINE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
            guard = pending();
            continue;
        }
        // Re-checked against the clock above, so an early or spurious
        // wake-up never posts before the deadline.
        guard = match guard.values().min().copied() {
            None => CHANGED.wait(guard).unwrap_or_else(PoisonError::into_inner),
            Some(at) => {
                CHANGED
                    .wait_timeout(guard, at - now)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
        };
    }
}

impl Window {
    /// Ask for one more frame after the current render returns. Unlike
    /// `invalidate`, this survives the `ValidateRect` that follows
    /// `WM_PAINT` (see the module doc). Counted as a full invalidate by
    /// the test-window records. The posted `wparam == 1` marks the frame
    /// explicit when `wnd_proc` dispatches it (#148).
    pub fn request_frame_after_render(&self) {
        super::test_invalidations::record(self.hwnd, false);
        // SAFETY: PostMessageW only queues a message for this window's
        // thread; it reads no memory through the handle.
        unsafe {
            let _ = PostMessageW(
                Some(self.hwnd),
                WM_NORIBA_WAKE,
                WPARAM(WAKE_WPARAM_EXPLICIT),
                LPARAM(0),
            );
        }
    }

    /// #148: ask for one more frame as a wake, the kind the `WakeFn` asks
    /// for (deferrable to the ambient tick, painted directly when iconic).
    /// The wake is marked when `wnd_proc` dispatches the posted message, so
    /// the render that asked for it cannot consume the mark.
    pub fn request_wake_frame(&self) {
        // SAFETY: PostMessageW only queues a message for this window's
        // thread; it reads no memory through the handle.
        unsafe {
            let _ = PostMessageW(
                Some(self.hwnd),
                WM_NORIBA_WAKE,
                WPARAM(WAKE_WPARAM_DEFERRED_WAKE),
                LPARAM(0),
            );
        }
    }

    /// Test seam: take this window's queued `WM_NORIBA_WAKE` messages and
    /// apply their frame-cause marks as `wnd_proc` would, without painting
    /// (`create_test` windows have no real `wnd_proc`).
    #[doc(hidden)]
    pub fn test_deliver_wake_requests(&self) {
        let flags = super::frame_flags::of(self.hwnd);
        let mut msg = MSG::default();
        // SAFETY: PeekMessageW only removes messages of this thread's own
        // window from its queue.
        unsafe {
            while PeekMessageW(
                &mut msg,
                Some(self.hwnd),
                WM_NORIBA_WAKE,
                WM_NORIBA_WAKE,
                PM_REMOVE,
            )
            .as_bool()
            {
                match msg.wParam.0 {
                    WAKE_WPARAM_EXPLICIT => flags.note_explicit(),
                    WAKE_WPARAM_DEFERRED_WAKE => flags.note_wake(),
                    _ => {}
                }
            }
        }
    }

    /// Ask for a `WM_NORIBA_DEADLINE` (`WindowHandler::on_deadline`) at
    /// `at`. Coalesced: only the earliest pending deadline of this window
    /// is kept; a deadline already reached is posted at once.
    pub fn request_frame_at(&self, at: Instant) {
        arm(self.hwnd.0 as isize, at);
    }

    /// Test seam: the deadline wake-up still pending for this window, if any.
    #[doc(hidden)]
    pub fn test_pending_frame_at(&self) -> Option<Instant> {
        pending().get(&(self.hwnd.0 as isize)).copied()
    }
}
