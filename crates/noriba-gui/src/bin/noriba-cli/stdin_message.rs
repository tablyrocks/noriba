//! Reading the message of `msg send` from stdin without waiting forever
//! (#294). An agent harness may attach a pipe whose writer never writes and
//! never closes; a plain `read_to_string` on it blocks until the harness
//! gives up.

use std::io::Read;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// Nothing arrived on stdin within the wait: no data and no EOF.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NoInput;

/// What a drained reader gave: the bytes read, and why it stopped early when
/// that was a read error rather than EOF.
struct Drained {
    bytes: Vec<u8>,
    failure: Option<String>,
}

enum Progress {
    /// The first read returned: data, EOF or an error.
    Arrived,
    Done(Drained),
}

/// Why `read_all_strict` gave no input.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StdinError {
    /// Nothing arrived within the wait: no data and no EOF.
    NoInput,
    /// A read failed; the reason as the OS gave it.
    Failed(String),
}

/// The stderr line for a failed read of stdin by `list set`.
pub(crate) fn list_read_failure(reason: &str) -> String {
    format!(
        "noriba-cli list set: cannot read stdin: {reason}
"
    )
}

/// Read the whole of `reader`. With `first_wait`, give up when neither data
/// nor EOF arrives within it; after the first arrival the read is unbounded.
/// A read error ends the input like EOF.
///
/// On `NoInput` the reader thread is still blocked in its read; the caller
/// is expected to exit the process, which ends the thread with it.
pub(crate) fn read_all<R: Read + Send + 'static>(
    reader: R,
    first_wait: Option<Duration>,
) -> Result<Vec<u8>, NoInput> {
    read_drained(reader, first_wait)
        .map(|d| d.bytes)
        .map_err(|NoInput| NoInput)
}

/// Like `read_all`, but a read error is reported instead of ending the input
/// like EOF, so a caller that acts on "no input" (`list set` clears the
/// list) can tell a broken stdin from an empty one. Data read before the
/// error is dropped with it.
pub(crate) fn read_all_strict<R: Read + Send + 'static>(
    reader: R,
    first_wait: Option<Duration>,
) -> Result<Vec<u8>, StdinError> {
    let drained = read_drained(reader, first_wait).map_err(|NoInput| StdinError::NoInput)?;
    match drained.failure {
        Some(reason) => Err(StdinError::Failed(reason)),
        None => Ok(drained.bytes),
    }
}

fn read_drained<R: Read + Send + 'static>(
    mut reader: R,
    first_wait: Option<Duration>,
) -> Result<Drained, NoInput> {
    let Some(wait) = first_wait else {
        return Ok(drain(&mut reader, || {}));
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let arrived = tx.clone();
        let all = drain(&mut reader, move || {
            let _ = arrived.send(Progress::Arrived);
        });
        let _ = tx.send(Progress::Done(all));
    });
    // The reader thread died without a result (only a panic can do that):
    // nothing can be read any more. `read_all_strict` reports it as a failure
    // so `list set` does not take it for an empty list; `read_all` only
    // looks at the bytes, so it still ends the input like EOF.
    let lost = || Drained {
        bytes: Vec::new(),
        failure: Some("the stdin reader stopped before it finished".into()),
    };
    match rx.recv_timeout(wait) {
        Ok(Progress::Done(all)) => return Ok(all),
        Ok(Progress::Arrived) => {}
        Err(RecvTimeoutError::Timeout) => return Err(NoInput),
        Err(RecvTimeoutError::Disconnected) => return Ok(lost()),
    }
    loop {
        match rx.recv() {
            Ok(Progress::Done(all)) => return Ok(all),
            Ok(Progress::Arrived) => {}
            Err(_) => return Ok(lost()),
        }
    }
}

/// Read to EOF or a read error, calling `on_first` once when the first read
/// returns.
fn drain(reader: &mut impl Read, on_first: impl FnOnce()) -> Drained {
    let mut all = Vec::new();
    let mut failure = None;
    let mut buf = [0u8; 8192];
    let mut on_first = Some(on_first);
    loop {
        let read = reader.read(&mut buf);
        if matches!(&read, Err(e) if e.kind() == std::io::ErrorKind::Interrupted) {
            continue;
        }
        if let Some(notify) = on_first.take() {
            notify();
        }
        match read {
            Ok(n) if n > 0 => all.extend_from_slice(&buf[..n]),
            Ok(_) => break,
            Err(e) => {
                failure = Some(e.to_string());
                break;
            }
        }
    }
    Drained {
        bytes: all,
        failure,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::io::Read;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::{NoInput, StdinError, list_read_failure, read_all, read_all_strict};

    /// Returns each chunk after its delay, then EOF.
    struct Script(VecDeque<(Duration, Vec<u8>)>);

    impl Script {
        fn new(steps: &[(u64, &str)]) -> Self {
            Script(
                steps
                    .iter()
                    .map(|(ms, text)| (Duration::from_millis(*ms), text.as_bytes().to_vec()))
                    .collect(),
            )
        }
    }

    impl Read for Script {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let Some((delay, bytes)) = self.0.pop_front() else {
                return Ok(0);
            };
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            buf[..bytes.len()].copy_from_slice(&bytes);
            Ok(bytes.len())
        }
    }

    /// An open pipe nobody writes to: blocks until the test lets go.
    struct Open(mpsc::Receiver<()>);

    impl Read for Open {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            let _ = self.0.recv();
            Ok(0)
        }
    }

    const WAIT: Option<Duration> = Some(Duration::from_millis(50));
    /// Long enough that a slow thread start never looks like silence.
    const GENEROUS: Option<Duration> = Some(Duration::from_secs(5));

    #[test]
    fn an_open_pipe_without_data_gives_up_after_the_wait() {
        let (release, held) = mpsc::channel();
        assert_eq!(read_all(Open(held), WAIT), Err(NoInput));
        drop(release);
    }

    #[test]
    fn an_immediate_end_is_an_empty_input() {
        assert_eq!(read_all(Script::new(&[]), GENEROUS), Ok(Vec::new()));
    }

    #[test]
    fn data_then_end_is_read_whole() {
        assert_eq!(
            read_all(Script::new(&[(0, "line1\n"), (0, "line2\n")]), GENEROUS),
            Ok(b"line1\nline2\n".to_vec())
        );
    }

    #[test]
    fn the_wait_only_bounds_the_first_arrival() {
        // The gap after the first chunk is twice the wait.
        assert_eq!(
            read_all(
                Script::new(&[(0, "a"), (1000, "b")]),
                Some(Duration::from_millis(500)),
            ),
            Ok(b"ab".to_vec())
        );
    }

    #[test]
    fn without_a_wait_a_late_first_chunk_is_still_read() {
        assert_eq!(
            read_all(Script::new(&[(200, "late")]), None),
            Ok(b"late".to_vec())
        );
    }

    #[test]
    fn a_read_error_ends_the_input_like_eof() {
        struct Failing(bool);
        impl Read for Failing {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0 {
                    return Err(std::io::ErrorKind::BrokenPipe.into());
                }
                self.0 = true;
                buf[0] = b'x';
                Ok(1)
            }
        }
        assert_eq!(read_all(Failing(false), GENEROUS), Ok(b"x".to_vec()));
    }

    /// Gives `first` once, then fails with BrokenPipe.
    struct FailsAfter(Option<&'static [u8]>);
    impl Read for FailsAfter {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.take() {
                Some(bytes) => {
                    buf[..bytes.len()].copy_from_slice(bytes);
                    Ok(bytes.len())
                }
                None => Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "pipe is gone",
                )),
            }
        }
    }

    #[test]
    fn strict_reading_reports_a_read_error_with_and_without_data() {
        for first in [None, Some(&b"x"[..])] {
            for wait in [None, GENEROUS] {
                assert_eq!(
                    read_all_strict(FailsAfter(first), wait),
                    Err(StdinError::Failed("pipe is gone".into())),
                    "{first:?} {wait:?}"
                );
            }
        }
    }

    #[test]
    fn strict_reading_keeps_eof_data_and_no_input_as_they_are() {
        assert_eq!(read_all_strict(Script::new(&[]), None), Ok(Vec::new()));
        assert_eq!(
            read_all_strict(
                Script::new(&[
                    (
                        0, "a
"
                    ),
                    (
                        0, "b
"
                    )
                ]),
                GENEROUS
            ),
            Ok(b"a
b
"
            .to_vec())
        );
        let (release, held) = mpsc::channel();
        assert_eq!(read_all_strict(Open(held), WAIT), Err(StdinError::NoInput));
        drop(release);
    }

    #[test]
    fn the_failure_line_names_the_command_and_the_reason() {
        assert_eq!(
            list_read_failure("pipe is gone"),
            "noriba-cli list set: cannot read stdin: pipe is gone
"
        );
    }

    /// A reader that panics in `read`, which ends its thread without a result.
    struct Panics;
    impl Read for Panics {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("a reader that panics (expected by the test)");
        }
    }

    #[test]
    fn a_reader_thread_lost_without_a_result_is_a_failure_for_strict_reading_only() {
        assert_eq!(
            read_all_strict(Panics, GENEROUS),
            Err(StdinError::Failed(
                "the stdin reader stopped before it finished".into()
            ))
        );
        // `msg send` keeps ending the input like EOF.
        assert_eq!(read_all(Panics, GENEROUS), Ok(Vec::new()));
    }
}
