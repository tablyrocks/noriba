//! The reader thread of the rehearsal (#370): stdin bytes go through a
//! `PasteReader` and come out as `InputEvent`s on a channel, so the main loop
//! can wait for a delivered message with a timeout.

use std::io::{ErrorKind, Read};
use std::sync::mpsc::{self, Receiver};

use super::paste_reader::{InputEvent, PasteReader};

/// Reads the process's stdin on a thread and feeds a `PasteReader`.
#[cfg(debug_assertions)]
pub(crate) fn spawn_inbox() -> Receiver<InputEvent> {
    spawn_inbox_from(std::io::stdin())
}

/// Same over any reader; the testable core of `spawn_inbox`. The thread ends at
/// EOF or a read error (the channel then disconnects).
pub(crate) fn spawn_inbox_from<R: Read + Send + 'static>(mut reader: R) -> Receiver<InputEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut parser = PasteReader::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => return,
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
