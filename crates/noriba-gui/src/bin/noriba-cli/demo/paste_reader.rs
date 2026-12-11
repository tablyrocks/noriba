//! The delivered-message reader (#370): a pure state machine over the bytes a
//! program reads from its terminal.
//!
//! noriba delivers a message as text (bracketed `ESC[200~` ... `ESC[201~` when
//! the program turned the mode on, plain otherwise) followed by a separate
//! Enter (`\r`) a moment later. One rule covers both forms: inside a paste
//! every byte is content; outside, `\r` ends the current text, which counts as
//! a message only when it starts with the sender header.

use noriba_messaging::header::SENDER_HEADER_PREFIX;

/// The most bytes of one message the reader keeps (as large as the whole
/// delivery queue, `MAX_QUEUED_BYTES` in `app/delivery_queue.rs`).
pub(crate) const MAX_MESSAGE_BYTES: usize = 256 * 1024;

const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum InputEvent {
    /// A delivered message: the text from the header line on, `\r` excluded.
    Message(String),
    /// Ctrl+C (0x03) outside a paste.
    Interrupt,
    /// A message larger than MAX_MESSAGE_BYTES was dropped.
    Oversized,
    /// `\r` outside a paste that did not complete a message: an Enter key
    /// (typed text, an escape sequence, an empty paste or a paste without the
    /// header, a `--raw` delivery, before it is dropped).
    /// The controller's "press Enter to close" waits for it; the agent ignores it.
    Enter,
}

/// Reads delivered messages out of terminal input. Ctrl+C outside a paste
/// abandons whatever is buffered, an overflowed message being dropped included.
/// A paste start outside a paste also begins a fresh message: it clears the
/// buffered text and the overflow state, so text typed before a delivery, or a
/// delivery that never got its Enter, cannot leak into (or swallow) the next one.
pub(crate) struct PasteReader {
    in_paste: bool,
    /// Content of the message being read.
    buf: Vec<u8>,
    /// The bytes of a possible marker seen so far (a prefix of the marker
    /// that matters in the current state), possibly split across reads.
    pending: Vec<u8>,
    /// The message grew past the limit: everything up to the next `\r`
    /// outside a paste is dropped.
    overflowed: bool,
}

impl PasteReader {
    pub(crate) fn new() -> Self {
        Self {
            in_paste: false,
            buf: Vec::new(),
            pending: Vec::new(),
            overflowed: false,
        }
    }

    pub(crate) fn feed(&mut self, bytes: &[u8]) -> Vec<InputEvent> {
        let mut events = Vec::new();
        for &b in bytes {
            self.byte(b, &mut events);
        }
        events
    }

    /// The marker that ends the current state: a paste start outside a paste,
    /// a paste end inside one.
    fn marker(&self) -> &'static [u8] {
        if self.in_paste {
            PASTE_END
        } else {
            PASTE_START
        }
    }

    fn byte(&mut self, b: u8, events: &mut Vec<InputEvent>) {
        if !self.pending.is_empty() || b == 0x1b {
            self.pending.push(b);
            let marker = self.marker();
            if self.pending == marker {
                self.pending.clear();
                if !self.in_paste {
                    // A paste is a message of its own: text typed before it
                    // (or a paste that never got its Enter) is not part of it.
                    self.buf.clear();
                    self.overflowed = false;
                }
                self.in_paste = !self.in_paste;
                return;
            }
            if marker.starts_with(&self.pending) {
                return;
            }
            // Not a marker after all: what was held back is content, and the
            // byte that broke the match is looked at again on its own (it
            // may start a marker itself).
            let mut held = std::mem::take(&mut self.pending);
            held.pop();
            for c in held {
                self.content_checked(c, events);
            }
            self.byte(b, events);
            return;
        }
        self.plain(b, events);
    }

    /// A byte that is not part of a marker.
    fn plain(&mut self, b: u8, events: &mut Vec<InputEvent>) {
        if self.in_paste {
            self.content_checked(b, events);
            return;
        }
        match b {
            b'\r' => self.finish(events),
            0x03 => {
                self.buf.clear();
                self.overflowed = false;
                events.push(InputEvent::Interrupt);
            }
            _ => self.content_checked(b, events),
        }
    }

    fn content_checked(&mut self, b: u8, events: &mut Vec<InputEvent>) {
        if self.content(b) {
            events.push(InputEvent::Oversized);
        }
    }

    /// Append a content byte; true when this byte made the message too large.
    fn content(&mut self, b: u8) -> bool {
        if self.overflowed {
            return false;
        }
        self.buf.push(b);
        if self.buf.len() > MAX_MESSAGE_BYTES {
            self.buf.clear();
            self.overflowed = true;
            return true;
        }
        false
    }

    /// `\r` outside a paste: the text read so far is complete.
    fn finish(&mut self, events: &mut Vec<InputEvent>) {
        let text = std::mem::take(&mut self.buf);
        if std::mem::take(&mut self.overflowed) {
            return;
        }
        let text = String::from_utf8_lossy(&text);
        if text.starts_with(SENDER_HEADER_PREFIX) {
            events.push(InputEvent::Message(text.into_owned()));
        } else {
            // Whatever was typed before is dropped with it, so it cannot
            // swallow the next Enter.
            events.push(InputEvent::Enter);
        }
    }
}

#[cfg(test)]
mod tests;
