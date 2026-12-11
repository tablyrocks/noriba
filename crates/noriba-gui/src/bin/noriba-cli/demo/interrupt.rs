//! Ctrl+C and the other ways a console process is told to stop, for the entry
//! command of the rehearsal (#370).
//!
//! The entry is the only process of the rehearsal that runs in the user's own
//! shell, so it is the only one that needs a handler: the controller and the
//! agents run in `--close-on-exit` tabs with raw input and see Ctrl+C as the
//! byte 0x03.
//!
//! The handler only sets a flag. The entry's polling loop reads it, closes the
//! tabs it opened and exits with 130. On Windows the close, logoff and
//! shutdown events end the process as soon as the handler returns (or after
//! about 5 s), so for those the handler waits, bounded, until the entry says
//! its cleanup is done (`signal_cleaned`).

use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use self::unix as imp;
#[cfg(windows)]
use self::windows as imp;

/// Set by the handler; read by the entry's loops.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);
/// Set by the entry when its cleanup is done; the Windows close handler waits for it.
static CLEANED: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Installs the handler once (a second call changes nothing) and returns the
/// flag it sets.
pub(crate) fn install_interrupt_flag() -> &'static AtomicBool {
    if !INSTALLED.swap(true, Ordering::SeqCst) {
        imp::install(&INTERRUPTED, &CLEANED);
    }
    &INTERRUPTED
}

/// Tells a waiting close handler that the entry has cleaned up and may be ended.
pub(crate) fn signal_cleaned() {
    CLEANED.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests;
