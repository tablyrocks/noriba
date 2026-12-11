//! Windows side of `interrupt`: a console control handler.
//!
//! Ctrl+C and Ctrl+Break only set the flag. The close, logoff and shutdown
//! events end the process when the handler returns (and Windows gives up on it
//! after about 5 s anyway), so for those the handler waits, up to
//! `CLOSE_WAIT`, until the entry's `CLEANED` flag says its cleanup is done and
//! only then returns.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::System::Console::{
    CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
    SetConsoleCtrlHandler,
};
use windows::core::BOOL;

/// How long a close / logoff / shutdown event is held for the cleanup, below
/// the roughly 5 s after which Windows ends the process regardless.
pub(super) const CLOSE_WAIT: Duration = Duration::from_secs(4);

/// How often the close handler looks at `cleaned`.
const WAIT_STEP: Duration = Duration::from_millis(20);

/// The flags the handler works on, set once by `install` before the handler is registered.
static FLAGS: OnceLock<(&'static AtomicBool, &'static AtomicBool)> = OnceLock::new();

/// What one console control event does. True: handled (Windows runs no other
/// handler and, for a close event, ends the process once this returns);
/// false: not ours.
pub(super) fn handle_event(
    event: u32,
    flag: &AtomicBool,
    cleaned: &AtomicBool,
    wait: Duration,
) -> bool {
    match event {
        CTRL_C_EVENT | CTRL_BREAK_EVENT => {
            flag.store(true, Ordering::SeqCst);
            true
        }
        CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT => {
            flag.store(true, Ordering::SeqCst);
            let started = Instant::now();
            while !cleaned.load(Ordering::SeqCst) && started.elapsed() < wait {
                std::thread::sleep(WAIT_STEP);
            }
            true
        }
        _ => false,
    }
}

/// The routine Windows calls on its own thread for each control event.
unsafe extern "system" fn handler(event: u32) -> BOOL {
    match FLAGS.get() {
        Some((flag, cleaned)) if handle_event(event, flag, cleaned, CLOSE_WAIT) => BOOL(1),
        _ => BOOL(0),
    }
}

pub(super) fn install(flag: &'static AtomicBool, cleaned: &'static AtomicBool) {
    let _ = FLAGS.set((flag, cleaned));
    // SAFETY: `handler` has the signature SetConsoleCtrlHandler expects. It
    // only reads the statics set above, stores into atomics and (for the close
    // events) sleeps for at most `CLOSE_WAIT`, which Windows allows on its
    // handler thread, so it is safe to run on whatever thread Windows picks.
    // A failed registration leaves the default behaviour (Ctrl+C ends the
    // process without cleanup); the result is ignored because nothing useful
    // can be done about it here.
    let _ = unsafe { SetConsoleCtrlHandler(Some(handler), true) };
}
