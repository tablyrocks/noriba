//! The reader thread of the rehearsal (#370): stdin bytes go through a
//! `PasteReader` and come out as `InputEvent`s on a channel, so the main loop
//! can wait for a delivered message with a timeout.

use std::io::{ErrorKind, Read};
use std::sync::mpsc::{self, Receiver};

use super::paste_reader::{InputEvent, PasteReader};

/// What a zero-length read means.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ZeroRead {
    /// End of input.
    EndOfInput,
    /// Not the end while the check says so (the input is still a live console):
    /// read again. Once it says no, the input has ended. Only a Windows console
    /// needs it, so no other platform's build carries it (tests aside).
    #[cfg(any(test, windows))]
    RetryWhile(fn() -> bool),
}

/// Reads the process's stdin on a thread and feeds a `PasteReader`.
///
/// Windows console quirk: std reads a console through `ReadConsoleW` and drops
/// a trailing 0x1A (Ctrl+Z) from every result, and a read that holds back a
/// lone high surrogate returns nothing either. Both surface as `Ok(0)`, which
/// on a live console is not the end of input, so there a zero-length read is
/// skipped while stdin still is a console (`GetConsoleMode` succeeds). A lost
/// console is not an error in std either: it reads as `Ok(0)` too, forever and
/// without blocking, so the console check, repeated after every empty read, is
/// what ends the reader then. Everywhere else `Ok(0)` is EOF. A read error
/// always ends the reader.
///
/// The thread holds std's stdin lock while it waits in `read`: the process must
/// read stdin only through one inbox (a second inbox would race for the bytes,
/// any other `stdin().lock()` / `read_line` would block forever).
#[cfg(debug_assertions)]
pub(crate) fn spawn_inbox() -> Receiver<InputEvent> {
    spawn_inbox_from(std::io::stdin(), stdin_zero_read())
}

/// The zero-read policy of the process's stdin.
#[cfg(all(debug_assertions, windows))]
fn stdin_zero_read() -> ZeroRead {
    use super::raw_input::stdin_is_console;
    if stdin_is_console() {
        ZeroRead::RetryWhile(stdin_is_console)
    } else {
        ZeroRead::EndOfInput
    }
}

#[cfg(all(debug_assertions, not(windows)))]
fn stdin_zero_read() -> ZeroRead {
    ZeroRead::EndOfInput
}

/// Same over any reader; the testable core of `spawn_inbox`. The thread ends at
/// a read error, at a zero-length read when `zero_read` says that is the end,
/// or when the receiver is dropped (the channel then disconnects).
pub(crate) fn spawn_inbox_from<R: Read + Send + 'static>(
    mut reader: R,
    zero_read: ZeroRead,
) -> Receiver<InputEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut parser = PasteReader::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => match zero_read {
                    #[cfg(any(test, windows))]
                    ZeroRead::RetryWhile(still_live) if still_live() => continue,
                    _ => return,
                },
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return,
            };
            for event in parser.feed(&buf[..n]) {
                if tx.send(event).is_err() {
                    // The receiver is gone: nobody wants the input any more.
                    return;
                }
            }
        }
    });
    rx
}

#[cfg(test)]
mod tests;
