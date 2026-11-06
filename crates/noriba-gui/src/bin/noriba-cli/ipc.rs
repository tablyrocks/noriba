//! The round trip to noriba's IPC endpoint (a named pipe on Windows, a Unix
//! socket elsewhere).

use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

use noriba_viewer::protocol::{MSG_STARTING, decode_response};

/// How long a request answered "messaging is starting, retry" is resent
/// (the host of its project is still being built, #74).
const STARTING_RETRY_BUDGET: Duration = Duration::from_secs(5);

/// `round_trip`, resending every 100 ms while noriba answers that the
/// project's messaging host is still starting, up to `STARTING_RETRY_BUDGET`;
/// the last answer is returned as usual after that.
pub(crate) fn round_trip_retrying(
    endpoint: &str,
    line: &str,
    timeout: Duration,
) -> std::io::Result<String> {
    let deadline = std::time::Instant::now() + STARTING_RETRY_BUDGET;
    loop {
        let answer = round_trip(endpoint, line, timeout)?;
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
fn round_trip(endpoint: &str, line: &str, timeout: Duration) -> std::io::Result<String> {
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
            Err(e) => return Err(e),
        }
    };
    pipe.write_all(line.as_bytes())?;
    read_line_with_timeout(pipe, timeout)
}

#[cfg(unix)]
fn round_trip(endpoint: &str, line: &str, timeout: Duration) -> std::io::Result<String> {
    let mut s = std::os::unix::net::UnixStream::connect(endpoint)?;
    s.set_read_timeout(Some(timeout + Duration::from_secs(1)))?;
    s.write_all(line.as_bytes())?;
    read_line_with_timeout(s, timeout)
}

fn read_line_with_timeout<R: std::io::Read + Send + 'static>(
    r: R,
    timeout: Duration,
) -> std::io::Result<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let res = BufReader::new(r).read_line(&mut out).map(|_| out);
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
