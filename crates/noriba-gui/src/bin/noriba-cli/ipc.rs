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
    let mut pipe = loop {
        match OpenOptions::new().read(true).write(true).open(endpoint) {
            Ok(f) => break f,
            Err(e) if retry_busy_pipe(&e, deadline) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(RoundTripError::NotWritten(e)),
        }
    };
    pipe.write_all(line.as_bytes())
        .map_err(RoundTripError::NotWritten)?;
    read_line_with_timeout(pipe, timeout).map_err(RoundTripError::NoReply)
}

#[cfg(unix)]
fn round_trip(endpoint: &str, line: &str, timeout: Duration) -> Result<String, RoundTripError> {
    let mut s =
        std::os::unix::net::UnixStream::connect(endpoint).map_err(RoundTripError::NotWritten)?;
    s.set_read_timeout(Some(timeout + Duration::from_secs(1)))
        .map_err(RoundTripError::NotWritten)?;
    s.write_all(line.as_bytes())
        .map_err(RoundTripError::NotWritten)?;
    read_line_with_timeout(s, timeout).map_err(RoundTripError::NoReply)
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
                "noriba is not responding",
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
