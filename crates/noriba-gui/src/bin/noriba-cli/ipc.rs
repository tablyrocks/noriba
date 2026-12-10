//! The round trip to noriba's IPC endpoint (a named pipe on Windows, a Unix
//! socket elsewhere).

use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

use noriba_viewer::protocol::{MSG_STARTING, decode_response};

/// How long a request answered "messaging is starting, retry" is resent
/// (the host of its project is still being built, #74).
const STARTING_RETRY_BUDGET: Duration = Duration::from_secs(5);

/// Why a round trip failed, by whether the request line had been written to noriba. A `msg send` that got
/// no answer after writing it cannot tell whether noriba acted on it (#357): it is reported as uncertain and
/// never resent.
#[derive(Debug)]
pub(crate) enum RoundTripError {
    /// The endpoint could not be opened or the request could not be written: noriba cannot have acted on it.
    NotWritten(std::io::Error),
    /// The request was written, then no answer came (a timeout, EOF, a reset).
    NoReply(std::io::Error),
}

/// `round_trip`, resending every 100 ms while noriba answers that the
/// project's messaging host is still starting, up to `STARTING_RETRY_BUDGET`;
/// the last answer is returned as usual after that.
pub(crate) fn round_trip_retrying(
    endpoint: &str,
    line: &str,
    timeout: Duration,
) -> Result<String, RoundTripError> {
    retrying_with(
        |l| round_trip(endpoint, l, timeout),
        line,
        STARTING_RETRY_BUDGET,
    )
}

/// The resend loop over any single round trip. Only an explicit "starting" answer is resent (the request was
/// refused before anything ran); a round trip that failed is never tried again, whatever the failure.
fn retrying_with(
    mut trip: impl FnMut(&str) -> Result<String, RoundTripError>,
    line: &str,
    budget: Duration,
) -> Result<String, RoundTripError> {
    let deadline = std::time::Instant::now() + budget;
    loop {
        let answer = trip(line)?;
        let starting = decode_response(answer.trim_end())
            .is_ok_and(|r| !r.ok && r.error.as_deref() == Some(MSG_STARTING));
        if !starting || std::time::Instant::now() >= deadline {
            return Ok(answer);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `ERROR_PIPE_BUSY`: every instance of the pipe is connected to another
/// client.
#[cfg(windows)]
const ERROR_PIPE_BUSY: i32 = 231;

/// Whether a failed pipe open is worth another try: only a busy pipe, and
/// only while the budget lasts. Without the deadline a wedged noriba (or a
/// crowd of agents) would spin the caller forever instead of failing with
/// "cannot communicate with noriba".
#[cfg(windows)]
fn retry_busy_pipe(err: &std::io::Error, deadline: std::time::Instant) -> bool {
    err.raw_os_error() == Some(ERROR_PIPE_BUSY) && std::time::Instant::now() < deadline
}

#[cfg(windows)]
fn round_trip(endpoint: &str, line: &str, timeout: Duration) -> Result<String, RoundTripError> {
    use std::fs::OpenOptions;
    // Several clients at once can find every pipe instance taken until the
    // server has created the next one: retry a busy pipe within the budget.
    let deadline = std::time::Instant::now() + timeout;
    let pipe = loop {
        match OpenOptions::new().read(true).write(true).open(endpoint) {
            Ok(f) => break f,
            Err(e) if retry_busy_pipe(&e, deadline) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(RoundTripError::NotWritten(e)),
        }
    };
    exchange(pipe, line, timeout)
}

#[cfg(unix)]
fn round_trip(endpoint: &str, line: &str, timeout: Duration) -> Result<String, RoundTripError> {
    let s =
        std::os::unix::net::UnixStream::connect(endpoint).map_err(RoundTripError::NotWritten)?;
    s.set_read_timeout(Some(timeout + Duration::from_secs(1)))
        .map_err(RoundTripError::NotWritten)?;
    exchange(s, line, timeout)
}

/// Write the request line, then wait for one answer line. A failed write means noriba cannot have acted on the
/// request; a failed read after a whole line was written means it may have (#357).
fn exchange<S: std::io::Read + Write + Send + 'static>(
    mut stream: S,
    line: &str,
    timeout: Duration,
) -> Result<String, RoundTripError> {
    stream
        .write_all(line.as_bytes())
        .map_err(RoundTripError::NotWritten)?;
    read_line_with_timeout(stream, timeout).map_err(RoundTripError::NoReply)
}

/// One answer line. An end of stream with nothing read is an error: noriba went away without answering.
fn read_line_with_timeout<R: std::io::Read + Send + 'static>(
    r: R,
    timeout: Duration,
) -> std::io::Result<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let res = BufReader::new(r).read_line(&mut out).and_then(|n| {
            if n == 0 {
                Err(std::io::ErrorKind::UnexpectedEof.into())
            } else {
                Ok(out)
            }
        });
        let _ = tx.send(res);
    });
    rx.recv_timeout(timeout + Duration::from_secs(1))
        .unwrap_or_else(|_| {
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                noriba_viewer::protocol::NOT_RESPONDING,
            ))
        })
}

#[cfg(all(test, windows))]
mod tests {
    #[cfg(windows)]
    #[test]
    fn a_busy_pipe_is_retried_only_until_the_deadline() {
        use super::{ERROR_PIPE_BUSY, retry_busy_pipe};
        use std::time::{Duration, Instant};
        let busy = std::io::Error::from_raw_os_error(ERROR_PIPE_BUSY);
        let other = std::io::Error::from_raw_os_error(2);
        let later = Instant::now() + Duration::from_secs(60);
        let passed = Instant::now() - Duration::from_millis(1);
        assert!(retry_busy_pipe(&busy, later));
        assert!(!retry_busy_pipe(&busy, passed));
        assert!(!retry_busy_pipe(&other, later));
    }
}

#[cfg(test)]
mod retry_tests {
    use std::cell::Cell;
    use std::time::Duration;

    use noriba_viewer::protocol::{IpcResponse, MSG_STARTING, encode_response};

    use super::{RoundTripError, retrying_with};

    fn reset() -> std::io::Error {
        std::io::ErrorKind::ConnectionReset.into()
    }

    #[test]
    fn a_lost_reply_is_never_resent() {
        // The request was written and no answer came: noriba may have sent the message, so trying again
        // could deliver it twice. Whatever the budget left, exactly one request goes out.
        let calls = Cell::new(0);
        let r = retrying_with(
            |_| {
                calls.set(calls.get() + 1);
                Err(RoundTripError::NoReply(reset()))
            },
            "req\n",
            Duration::from_secs(60),
        );
        assert!(matches!(r, Err(RoundTripError::NoReply(_))), "{r:?}");
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_request_that_was_not_written_is_not_resent_either() {
        let calls = Cell::new(0);
        let r = retrying_with(
            |_| {
                calls.set(calls.get() + 1);
                Err(RoundTripError::NotWritten(reset()))
            },
            "req\n",
            Duration::from_secs(60),
        );
        assert!(matches!(r, Err(RoundTripError::NotWritten(_))), "{r:?}");
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn only_an_explicit_starting_answer_is_resent() {
        let starting = encode_response(&IpcResponse::err(MSG_STARTING));
        let done = encode_response(&IpcResponse::ok_with_data(
            "Message delivered to 1 terminal(s)",
        ));
        let calls = Cell::new(0);
        let r = retrying_with(
            |_| {
                calls.set(calls.get() + 1);
                Ok(if calls.get() < 3 {
                    starting.clone()
                } else {
                    done.clone()
                })
            },
            "req\n",
            Duration::from_secs(60),
        );
        assert_eq!(r.unwrap(), done);
        assert_eq!(calls.get(), 3);
    }
}

#[cfg(test)]
mod read_tests {
    use std::io::{ErrorKind, Read};
    use std::time::{Duration, Instant};

    use super::read_line_with_timeout;

    struct Failing(ErrorKind);
    impl Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
    }

    /// Blocks for `0` before it would give anything: past the caller's timeout and its one second of slack.
    struct Stalled(Duration);
    impl Read for Stalled {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(self.0);
            buf[0] = b'\n';
            Ok(1)
        }
    }

    #[test]
    fn an_end_of_stream_with_nothing_read_is_an_error_not_an_empty_answer() {
        let e = read_line_with_timeout(std::io::empty(), Duration::from_secs(1)).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn a_line_is_returned_whole() {
        let r = std::io::Cursor::new(b"{\"ok\":true}\nrest".to_vec());
        assert_eq!(
            read_line_with_timeout(r, Duration::from_secs(1)).unwrap(),
            "{\"ok\":true}\n"
        );
    }

    #[test]
    fn a_reset_is_an_error() {
        let e = read_line_with_timeout(Failing(ErrorKind::ConnectionReset), Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(e.kind(), ErrorKind::ConnectionReset);
    }

    #[test]
    fn no_answer_in_time_is_a_timeout_after_the_slack() {
        let started = Instant::now();
        let e =
            read_line_with_timeout(Stalled(Duration::from_secs(4)), Duration::ZERO).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
        assert_eq!(e.to_string(), "noriba is not responding");
        assert!(
            started.elapsed() >= Duration::from_secs(1),
            "the one second of slack is kept"
        );
    }
}

#[cfg(test)]
mod exchange_tests {
    use std::io::{ErrorKind, Read, Write};
    use std::time::Duration;

    use super::{RoundTripError, exchange};

    /// A stream whose write and read each answer as told.
    struct Fake {
        write: Option<ErrorKind>,
        read: Result<&'static [u8], ErrorKind>,
    }
    impl Write for Fake {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            match self.write {
                Some(k) => Err(k.into()),
                None => Ok(b.len()),
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.read {
                Ok(bytes) => {
                    buf[..bytes.len()].copy_from_slice(bytes);
                    self.read = Ok(b"");
                    Ok(bytes.len())
                }
                Err(k) => Err(k.into()),
            }
        }
    }

    const T: Duration = Duration::from_secs(1);

    #[test]
    fn a_write_that_fails_is_not_written() {
        let s = Fake {
            write: Some(ErrorKind::BrokenPipe),
            read: Ok(b"x\n"),
        };
        assert!(matches!(
            exchange(s, "r\n", T),
            Err(RoundTripError::NotWritten(_))
        ));
    }

    #[test]
    fn a_read_that_fails_after_the_write_is_no_reply() {
        for k in [ErrorKind::ConnectionReset, ErrorKind::TimedOut] {
            let s = Fake {
                write: None,
                read: Err(k),
            };
            assert!(
                matches!(exchange(s, "r\n", T), Err(RoundTripError::NoReply(_))),
                "{k:?}"
            );
        }
    }

    #[test]
    fn an_end_of_stream_after_the_write_is_no_reply() {
        let s = Fake {
            write: None,
            read: Ok(b""),
        };
        assert!(matches!(
            exchange(s, "r\n", T),
            Err(RoundTripError::NoReply(_))
        ));
    }

    #[test]
    fn an_answer_line_is_returned() {
        let s = Fake {
            write: None,
            read: Ok(b"{\"ok\":true}\n"),
        };
        assert_eq!(exchange(s, "r\n", T).unwrap(), "{\"ok\":true}\n");
    }
}
