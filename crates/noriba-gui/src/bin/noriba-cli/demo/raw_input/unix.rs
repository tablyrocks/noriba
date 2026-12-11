//! Unix side of `raw_input`: termios on file descriptor 0.

use std::io;
use std::mem::MaybeUninit;

/// The termios found at entry.
pub(super) struct Saved(libc::termios);

pub(super) fn enter() -> io::Result<Saved> {
    let mut term = MaybeUninit::<libc::termios>::uninit();
    // SAFETY: `term` is a valid out-pointer for one termios; the call fails
    // with ENOTTY when fd 0 is not a terminal and then leaves it unread.
    if unsafe { libc::tcgetattr(0, term.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: tcgetattr returned 0, so it filled the whole struct.
    let old = unsafe { term.assume_init() };
    let mut raw = old;
    raw.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG | libc::IEXTEN);
    // `\r` must stay `\r` (it ends a delivered message: no ICRNL / INLCR /
    // IGNCR), Ctrl+S / Ctrl+Q are plain bytes and bit 7 is kept (no ISTRIP).
    raw.c_iflag &= !(libc::ICRNL | libc::INLCR | libc::IGNCR | libc::ISTRIP | libc::IXON);
    raw.c_cc[libc::VMIN] = 1;
    raw.c_cc[libc::VTIME] = 0;
    // SAFETY: `raw` is a valid termios derived from the one tcgetattr returned.
    if unsafe { libc::tcsetattr(0, libc::TCSANOW, &raw) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Saved(old))
}

pub(super) fn restore(saved: &Saved) {
    // SAFETY: `saved.0` is the termios tcgetattr returned for fd 0. Best
    // effort: a failure (the terminal is gone) leaves nothing to restore.
    unsafe { libc::tcsetattr(0, libc::TCSANOW, &saved.0) };
}
