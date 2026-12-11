use std::io::{Cursor, Read};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use super::*;

const WAIT: Duration = Duration::from_secs(5);

/// One bracketed delivery + Enter, a plain delivery + Enter, then Ctrl+C.
const INPUT: &[u8] =
    b"\x1b[200~[noriba msg from a@h 1]\nhi\x1b[201~\r[noriba msg from b@h 2]\nyo\r\x03";

fn msg(text: &str) -> InputEvent {
    InputEvent::Message(text.to_string())
}

fn expected() -> Vec<InputEvent> {
    vec![
        msg("[noriba msg from a@h 1]\nhi"),
        msg("[noriba msg from b@h 2]\nyo"),
        InputEvent::Interrupt,
    ]
}

/// A reader that hands out one byte per `read` call.
struct OneByte(Cursor<Vec<u8>>);

impl Read for OneByte {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min(1);
        self.0.read(&mut buf[..n])
    }
}

fn collect(rx: &Receiver<InputEvent>) -> Vec<InputEvent> {
    let mut events = Vec::new();
    loop {
        match rx.recv_timeout(WAIT) {
            Ok(e) => events.push(e),
            Err(RecvTimeoutError::Disconnected) => return events,
            Err(RecvTimeoutError::Timeout) => panic!("inbox did not finish: {events:?}"),
        }
    }
}

#[test]
fn an_in_memory_reader_yields_the_events_in_order() {
    let rx = spawn_inbox_from(Cursor::new(INPUT.to_vec()));
    assert_eq!(collect(&rx), expected());
}

#[test]
fn a_reader_returning_one_byte_per_read_yields_the_same_events() {
    let rx = spawn_inbox_from(OneByte(Cursor::new(INPUT.to_vec())));
    assert_eq!(collect(&rx), expected());
}

#[test]
fn the_channel_disconnects_after_eof() {
    let rx = spawn_inbox_from(Cursor::new(Vec::new()));
    assert_eq!(rx.recv_timeout(WAIT), Err(RecvTimeoutError::Disconnected));
}
