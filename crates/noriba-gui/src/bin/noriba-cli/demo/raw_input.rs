//! Raw console input for the rehearsal (#370): no line editing, no echo, no
//! signal keys, `\r` stays `\r`, and bracketed paste is switched on so a
//! delivered message arrives between `ESC[200~` and `ESC[201~`.

use std::io::{self, Write};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use self::unix as imp;
#[cfg(windows)]
use self::windows as imp;

/// Turns bracketed paste on (`ESC[?2004h`) / off (`ESC[?2004l`).
const PASTE_ON: &[u8] = b"\x1b[?2004h";
const PASTE_OFF: &[u8] = b"\x1b[?2004l";

/// Restores the console / termios state and turns bracketed paste off
/// (`ESC[?2004l`) on drop.
pub(crate) struct RawInputGuard {
    saved: imp::Saved,
}

/// True while stdin is a live Windows console (`GetConsoleMode` succeeds on it).
#[cfg(windows)]
pub(crate) fn stdin_is_console() -> bool {
    imp::stdin_is_console()
}

/// Puts stdin in raw mode and writes `ESC[?2004h` to stdout. Fails when stdin
/// is not a console / tty.
pub(crate) fn enter_raw_input() -> io::Result<RawInputGuard> {
    let saved = imp::enter()?;
    // From here the guard restores the mode, whatever the write below does.
    let guard = RawInputGuard { saved };
    write_stdout(PASTE_ON)?;
    Ok(guard)
}

impl Drop for RawInputGuard {
    fn drop(&mut self) {
        // Best effort: the terminal may already be gone.
        let _ = write_stdout(PASTE_OFF);
        imp::restore(&self.saved);
    }
}

fn write_stdout(bytes: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(bytes)?;
    out.flush()
}
