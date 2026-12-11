use std::collections::VecDeque;
use std::io::{self, Cursor, ErrorKind, Read};
use std::sync::mpsc::{self, RecvTimeoutError};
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
    let rx = spawn_inbox_from(Cursor::new(INPUT.to_vec()), ZeroRead::EndOfInput);
    assert_eq!(collect(&rx), expected());
}

#[test]
fn a_reader_returning_one_byte_per_read_yields_the_same_events() {
    let rx = spawn_inbox_from(OneByte(Cursor::new(INPUT.to_vec())), ZeroRead::EndOfInput);
    assert_eq!(collect(&rx), expected());
}

#[test]
fn the_channel_disconnects_after_eof() {
    let rx = spawn_inbox_from(Cursor::new(Vec::new()), ZeroRead::EndOfInput);
    assert_eq!(rx.recv_timeout(WAIT), Err(RecvTimeoutError::Disconnected));
}

/// A reader that plays a script of read results, then fails with BrokenPipe
/// (so a policy that keeps reading still ends), or repeats `forever` when set.
/// Dropping it sends on `dropped`.
struct Script {
    steps: VecDeque<io::Result<Vec<u8>>>,
    /// Answers every read after the script, so only something else can end the thread.
    forever: Option<&'static [u8]>,
    dropped: Option<mpsc::Sender<()>>,
    /// When set, the first read waits for this signal.
    gate: Option<mpsc::Receiver<()>>,
}

impl Script {
    fn new(steps: Vec<io::Result<Vec<u8>>>) -> Self {
        Self {
            steps: steps.into(),
            forever: None,
            dropped: None,
            gate: None,
        }
    }
}

impl Read for Script {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(gate) = self.gate.take() {
            let _ = gate.recv();
        }
        match self.steps.pop_front() {
            Some(Ok(bytes)) => {
                buf[..bytes.len()].copy_from_slice(&bytes);
                Ok(bytes.len())
            }
            Some(Err(e)) => Err(e),
            None => match self.forever {
                Some(bytes) => {
                    buf[..bytes.len()].copy_from_slice(bytes);
                    Ok(bytes.len())
                }
                None => Err(io::Error::from(ErrorKind::BrokenPipe)),
            },
        }
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        if let Some(tx) = self.dropped.take() {
            let _ = tx.send(());
        }
    }
}

const ONE: &[u8] = b"\x1b[200~[noriba msg from a@h 1]\nhi\x1b[201~\r";

#[test]
fn an_interrupted_read_is_retried() {
    let script = Script::new(vec![
        Err(io::Error::from(ErrorKind::Interrupted)),
        Ok(ONE.to_vec()),
        Ok(Vec::new()),
    ]);
    let rx = spawn_inbox_from(script, ZeroRead::EndOfInput);
    assert_eq!(collect(&rx), vec![msg("[noriba msg from a@h 1]\nhi")]);
}

#[test]
fn a_read_error_ends_the_input_after_the_events_before_it() {
    let script = Script::new(vec![
        Ok(ONE.to_vec()),
        Err(io::Error::from(ErrorKind::InvalidData)),
        Ok(ONE.to_vec()),
    ]);
    let rx = spawn_inbox_from(script, ZeroRead::RetryWhile(|| true));
    assert_eq!(collect(&rx), vec![msg("[noriba msg from a@h 1]\nhi")]);
}

#[test]
fn a_zero_read_ends_the_input_under_end_of_input() {
    let script = Script::new(vec![Ok(Vec::new()), Ok(ONE.to_vec())]);
    let rx = spawn_inbox_from(script, ZeroRead::EndOfInput);
    assert_eq!(collect(&rx), Vec::new());
}

#[test]
fn a_zero_read_is_skipped_while_the_check_says_console() {
    let script = Script::new(vec![Ok(Vec::new()), Ok(ONE.to_vec()), Ok(Vec::new())]);
    let rx = spawn_inbox_from(script, ZeroRead::RetryWhile(|| true));
    assert_eq!(collect(&rx), vec![msg("[noriba msg from a@h 1]\nhi")]);
}

#[test]
fn the_thread_ends_when_the_receiver_is_dropped() {
    let (dropped_tx, dropped_rx) = mpsc::channel();
    let (gate_tx, gate_rx) = mpsc::channel();
    // The reader never ends by itself, so only the disconnected channel can
    // end the thread (`tx.send(..).is_err()`).
    let mut script = Script::new(Vec::new());
    script.forever = Some(ONE);
    script.dropped = Some(dropped_tx);
    script.gate = Some(gate_rx);
    let rx = spawn_inbox_from(script, ZeroRead::RetryWhile(|| true));
    drop(rx);
    gate_tx.send(()).unwrap();
    // Only the thread ending drops the reader it owns.
    assert_eq!(dropped_rx.recv_timeout(WAIT), Ok(()));
}

#[test]
fn a_zero_read_ends_the_input_once_the_check_says_no_console() {
    let script = Script::new(vec![Ok(Vec::new()), Ok(ONE.to_vec())]);
    let rx = spawn_inbox_from(script, ZeroRead::RetryWhile(|| false));
    assert_eq!(collect(&rx), Vec::new());
}
