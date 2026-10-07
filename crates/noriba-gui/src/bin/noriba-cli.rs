//! `noriba-cli`: console front end for the file viewer (spec §6.1, D14).
//! A console-subsystem program so PowerShell and cmd wait for it and see
//! its output and exit code (the GUI `noriba.exe` is GUI-subsystem).

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use noriba_viewer::protocol::{IpcRequest, decode_response, encode_request};

const USAGE: &str = "usage:\n  noriba-cli open <file>   show <file> in this terminal's viewer\n  noriba-cli close         close this terminal's viewer\n  noriba-cli --help | --version\n";
const TIMEOUT: Duration = Duration::from_secs(5);

/// Writes `text` ignoring any error: `print!` would panic (exit 101) when the
/// stream is closed, e.g. `noriba-cli --help | head -0`.
fn emit(w: &mut impl Write, text: &str) {
    let _ = w.write_all(text.as_bytes());
    let _ = w.flush();
}

fn out(text: &str) {
    emit(&mut std::io::stdout(), text);
}

fn err(text: &str) {
    emit(&mut std::io::stderr(), text);
}

enum Op {
    Open(OsString),
    Close,
}

fn main() -> ExitCode {
    // `args_os` so a non-UTF-8 file name does not panic; only the file
    // argument of `open` may be non-UTF-8.
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let words: Vec<Option<&str>> = args.iter().map(|a| a.to_str()).collect();
    let op = match words.as_slice() {
        [Some("--help")] | [Some("-h")] => {
            out(USAGE);
            return ExitCode::SUCCESS;
        }
        [Some("--version")] => {
            out(&format!(
                "noriba-cli {}
",
                env!("CARGO_PKG_VERSION")
            ));
            return ExitCode::SUCCESS;
        }
        [Some("open"), _] => Op::Open(args[1].clone()),
        [Some("close")] => Op::Close,
        _ => {
            err(USAGE);
            return ExitCode::from(2);
        }
    };
    let (Ok(terminal), Ok(endpoint)) = (
        std::env::var("NORIBA_TERMINAL_ID"),
        std::env::var("NORIBA_IPC"),
    ) else {
        err("noriba-cli: run this inside a noriba terminal (NORIBA_TERMINAL_ID / NORIBA_IPC are not set)
");
        return ExitCode::from(2);
    };
    let request = match op {
        Op::Open(file) => {
            let cwd = std::env::current_dir().unwrap_or_default();
            let distro = std::env::var("WSL_DISTRO_NAME").ok();
            IpcRequest::Open {
                terminal,
                path: resolve_path(&file, &cwd, distro.as_deref()),
            }
        }
        Op::Close => IpcRequest::Close { terminal },
    };
    let line = match encode_request(&request) {
        Ok(line) => line,
        Err(e) => {
            err(&format!(
                "noriba-cli: {e}
"
            ));
            return ExitCode::from(1);
        }
    };
    match round_trip(&endpoint, &line) {
        Ok(answer) => match decode_response(answer.trim_end()) {
            Ok(r) if r.ok => ExitCode::SUCCESS,
            Ok(r) => {
                err(&format!(
                    "noriba-cli: {}
",
                    r.error.unwrap_or_else(|| "refused".into())
                ));
                ExitCode::from(1)
            }
            Err(e) => {
                err(&format!(
                    "noriba-cli: bad answer from noriba: {e}
"
                ));
                ExitCode::from(1)
            }
        },
        Err(e) => {
            err(&format!(
                "noriba-cli: cannot reach noriba: {e}
"
            ));
            ExitCode::from(1)
        }
    }
}

/// Resolves `file` like the viewer does; a non-UTF-8 name skips the
/// string-based resolver and is joined to the cwd as is (the encoder then
/// reports it).
fn resolve_path(file: &OsString, cwd: &Path, distro: Option<&str>) -> PathBuf {
    match file.to_str() {
        Some(s) => noriba_viewer::resolve::absolutize(s, cwd, distro),
        None => cwd.join(file),
    }
}

/// `ERROR_PIPE_BUSY`: every instance is connected to another client.
#[cfg(windows)]
const ERROR_PIPE_BUSY: i32 = 231;

#[cfg(windows)]
fn round_trip(endpoint: &str, line: &str) -> std::io::Result<String> {
    // Several clients at once can find every pipe instance taken until the
    // server has created the next one: retry a busy pipe within the budget.
    let deadline = std::time::Instant::now() + TIMEOUT;
    let mut pipe = loop {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(endpoint)
        {
            Ok(p) => break p,
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY)
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    };
    pipe.write_all(line.as_bytes())?;
    read_line_with_timeout(pipe)
}

#[cfg(unix)]
fn round_trip(endpoint: &str, line: &str) -> std::io::Result<String> {
    let mut s = std::os::unix::net::UnixStream::connect(endpoint)?;
    s.set_read_timeout(Some(TIMEOUT + Duration::from_secs(1)))?;
    s.write_all(line.as_bytes())?;
    read_line_with_timeout(s)
}

fn read_line_with_timeout<R: std::io::Read + Send + 'static>(r: R) -> std::io::Result<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let res = BufReader::new(r).read_line(&mut out).map(|_| out);
        let _ = tx.send(res);
    });
    rx.recv_timeout(TIMEOUT + Duration::from_secs(1))
        .unwrap_or_else(|_| {
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "noriba is not responding",
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::emit;

    struct Broken;
    impl std::io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn emit_ignores_write_errors() {
        emit(
            &mut Broken,
            "hello
",
        );
    }
}
