//! noriba operations of the rehearsal (#370), run as child processes of the
//! CLI itself: opening and closing terminals and the messaging calls. A
//! `CliRunner` seam lets tests script the answers.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use super::tid::normalise_tid;

/// What one `noriba-cli` child process produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CliOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub(crate) trait CliRunner {
    /// Runs `noriba-cli <args>` with `stdin` piped when given; a spawn failure is code -1 with the error in stderr.
    ///
    /// The real runner blocks until the child exits; noriba-cli's own IPC
    /// timeouts bound that, so callers check their deadlines between calls
    /// (a step can end up to one child call late).
    fn run(&self, args: &[String], stdin: Option<&str>) -> CliOutput;
}

pub(crate) struct ProcessRunner {
    exe: PathBuf,
}

impl ProcessRunner {
    pub(crate) fn current() -> std::io::Result<Self> {
        Ok(Self::with_exe(std::env::current_exe()?))
    }

    pub(crate) fn with_exe(path: PathBuf) -> Self {
        Self { exe: path }
    }
}

impl CliRunner for ProcessRunner {
    fn run(&self, args: &[String], stdin: Option<&str>) -> CliOutput {
        // The environment is inherited, so NORIBA_TERMINAL_ID / NORIBA_IPC pass through.
        let mut cmd = Command::new(&self.exe);
        cmd.args(args)
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return run_failure(&e),
        };
        // Write on a separate thread so a child that fills its output pipes
        // before it has read all of stdin cannot deadlock us.
        let writer = stdin.map(|text| {
            let mut pipe = child.stdin.take();
            let bytes = text.as_bytes().to_vec();
            std::thread::spawn(move || {
                if let Some(p) = pipe.as_mut() {
                    // A write error means the child stopped reading; its exit code reports the failure.
                    let _ = p.write_all(&bytes);
                }
                // Dropping the pipe closes the child's stdin.
            })
        });
        let result = child.wait_with_output();
        if let Some(w) = writer {
            let _ = w.join();
        }
        match result {
            Ok(o) => CliOutput {
                // A process killed without a code is -1.
                code: o.status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
            },
            // A wait / read failure after a successful spawn.
            Err(e) => run_failure(&e),
        }
    }
}

fn run_failure(e: &std::io::Error) -> CliOutput {
    CliOutput {
        code: -1,
        stdout: String::new(),
        stderr: e.to_string(),
    }
}

// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
pub(crate) struct OpenSpec {
    pub role: String,
    pub background: bool,
    pub command: Vec<String>,
}

// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
pub(crate) fn native_shell() -> &'static str {
    if cfg!(windows) { "powershell" } else { "login" }
}

/// TID on success (stdout parsed as a UUID, returned hyphenated lowercase); Err(stderr trimmed, or "exit <code>" when stderr is empty) otherwise.
// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
pub(crate) fn open_terminal(r: &dyn CliRunner, spec: &OpenSpec) -> Result<String, String> {
    let mut args = argv(&[
        "terminal",
        "open",
        "--role",
        &spec.role,
        "--close-on-exit",
        "--shell",
        native_shell(),
    ]);
    if spec.background {
        args.push("--background".to_string());
    }
    args.push("--".to_string());
    args.extend(spec.command.iter().cloned());
    let o = r.run(&args, None);
    if o.code == 0 {
        let printed = o.stdout.trim();
        match uuid::Uuid::parse_str(printed) {
            Ok(id) => Ok(id.hyphenated().to_string()),
            Err(_) => Err(format!("terminal open printed no terminal ID: {printed}")),
        }
    } else {
        Err(failure_text(&o))
    }
}

#[derive(Debug, PartialEq, Eq)]
// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
pub(crate) enum CloseOutcome {
    Closed,
    AlreadyGone,
    Failed(String),
}

// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
pub(crate) fn close_terminal(r: &dyn CliRunner, tid: &str) -> CloseOutcome {
    // A bare positional could be read as an option, so only a UUID is passed on.
    let tid = match checked_tid(tid) {
        Ok(t) => t,
        Err(e) => return CloseOutcome::Failed(e),
    };
    let o = r.run(&argv(&["terminal", "close", &tid]), None);
    if o.code == 0 {
        CloseOutcome::Closed
    } else if o.stderr.contains("terminal not found") {
        CloseOutcome::AlreadyGone
    } else {
        CloseOutcome::Failed(o.stderr.trim().to_string())
    }
}

/// `msg send <tid> -` with the text on stdin; Err on ANY non-zero code; never retries.
pub(crate) fn send(r: &dyn CliRunner, tid: &str, text: &str) -> Result<(), String> {
    let tid = checked_tid(tid)?;
    // A non-zero code may mean "uncertain", so the caller never resends.
    let o = r.run(&argv(&["msg", "send", &tid, "-"]), Some(text));
    if o.code == 0 {
        return Ok(());
    }
    // The controller records this text, so it keeps the exit code too.
    let e = failure_text(&o);
    Err(if o.stderr.trim().is_empty() {
        e
    } else {
        format!("exit {}: {e}", o.code)
    })
}

/// The full UUIDs listed by `msg list`: per line, the first whitespace-separated field that parses as a UUID.
pub(crate) fn listed_ids(r: &dyn CliRunner) -> Result<Vec<String>, String> {
    let o = r.run(&argv(&["msg", "list"]), None);
    if o.code != 0 {
        return Err(o.stderr.trim().to_string());
    }
    Ok(o.stdout
        .lines()
        .filter_map(|line| {
            let first = line.split_whitespace().next()?;
            let id = uuid::Uuid::parse_str(first).ok()?;
            Some(id.hyphenated().to_string())
        })
        .collect())
}

/// `msg status`: Ok(()) on exit 0, Err(stderr verbatim) otherwise.
// Used by the controller from Task 13; test-only until then.
#[cfg(test)]
pub(crate) fn messaging_ready(r: &dyn CliRunner) -> Result<(), String> {
    let o = r.run(&argv(&["msg", "status"]), None);
    if o.code == 0 { Ok(()) } else { Err(o.stderr) }
}

/// `tid` as the hyphenated lowercase UUID noriba prints when it is a UUID in any accepted spelling (simple, braced, uppercase); anything else (an option such as `--all`, an empty string) is refused before a child is spawned.
fn checked_tid(tid: &str) -> Result<String, String> {
    normalise_tid(tid).ok_or_else(|| format!("not a terminal ID: {tid}"))
}

fn argv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// Trimmed stderr, or `exit <code>` when the child said nothing.
fn failure_text(o: &CliOutput) -> String {
    let e = o.stderr.trim();
    if e.is_empty() {
        format!("exit {}", o.code)
    } else {
        e.to_string()
    }
}

#[cfg(test)]
mod tests;
