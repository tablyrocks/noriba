//! `noriba-cli demo sdd` (#370, spec section 5.2): the entry command. It runs
//! in the user's own terminal and is the only part of the rehearsal that does.
//!
//! It checks that messaging works, makes the run directory, opens the
//! controller in a tab of its own, then watches the directory: new
//! `controller.log` lines (demo mode), and `result.json`, which the controller
//! writes last through tmp + rename. A result ends the run with the summary
//! (or the JSON); a timeout or Ctrl+C closes every terminal the run registered,
//! newest first, and keeps the directory.
//!
//! A controller tab that leaves `msg list` without writing a result (its
//! command ended with exit 0 before the result, see `demo::exit_for_tab`)
//! ends the run at once: while
//! `result.json` is missing the entry looks at `msg list` about once a second,
//! and three looks in a row that do not list the controller, counted once it
//! was listed or 15 s after the open, close the run as on a timeout (exit 1,
//! directory kept, the tail of `controller.log` printed). A `msg list` that
//! fails is unknown, never absence. A tab whose command exits non-zero stays
//! in `msg list` as a Dead tab (#213), so that case still waits for
//! `--timeout`. This noriba lists its own tabs from their joins, not from the
//! mDNS peer table, so a listed tab does not drop out for a few seconds.
//!
//! Everything read from the directory is data written by another process of
//! ours: it is printed through `display_safe` and parsed without trust.
//!
//! After a timeout or Ctrl+C the controller's sidebar list stays at its `[>]`
//! row: its `Presenter::finish` never runs because its tab is closed under it.
//! That is accepted.
//!
//! Deadlines (`--timeout`, the check-mode leave limit) are looked at between
//! child `noriba-cli` calls, and a child call is bounded only by noriba-cli's
//! own IPC timeouts, so a run can end up to one child call later than its
//! limit. The `--timeout` clock starts at the top of the run, before the
//! messaging check and limits the run up to the result; the demo-mode Enter
//! wait and the check-mode leave limit come after it.
//!
//! Exit codes: 0 the rehearsal passed, 1 a step failed, the run timed out or
//! the entry itself failed (a controller tab that ended without a result
//! included), 2 messaging is not ready, 130 interrupted.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::cli_ops::{
    CliRunner, CloseOutcome, OpenSpec, close_terminal, listed_ids, messaging_ready, native_shell,
    open_terminal, path_arg,
};
use super::clock::{Clock, SystemClock};
use super::interrupt;
use super::message::display_safe;
use super::report::{RunResult, parse_result, result_json, summary};
use super::run_dir::RunDir;
use super::tid::normalise_tid;

/// The role of the controller's tab.
const CONTROLLER_ROLE: &str = "demo-controller";

/// Printed under noriba's own text when messaging is not ready.
const MESSAGING_HINT: &str = "noriba-cli: demo sdd needs messaging for this project (fix what the message above names in the project settings)";

/// How often the run directory is looked at.
const POLL: Duration = Duration::from_millis(200);

/// How often `msg list` is asked while the controller is still listed.
const LIST_POLL: Duration = Duration::from_millis(200);

/// How long check mode lets the controller tab leave by itself before it is closed.
const CHECK_LEAVE_LIMIT: Duration = Duration::from_secs(5);

/// How often `msg list` is asked while the entry waits for a result, to see
/// whether the controller tab is still there.
const CONTROLLER_CHECK: Duration = Duration::from_secs(1);

/// How long after the open an unlisted controller already counts as gone,
/// when it was never listed (a margin for a slow open; this noriba lists its
/// own tab as soon as it joins).
const CONTROLLER_GRACE: Duration = Duration::from_secs(15);

/// Looks in a row that must find the controller unlisted before the run fails.
const GONE_LOOKS: u32 = 3;

/// The lines of `controller.log` printed when the controller left without a result.
const LOG_TAIL_LINES: usize = 10;

/// `msg list` failures in a row after which the wait for the controller to
/// leave ends (noriba does not answer, so there is nothing left to wait on).
const MAX_LIST_FAILURES: u32 = 10;

/// The width of a printed log line, error or noriba text.
const LINE_COLS: usize = 300;

/// The lines of noriba's own messaging error that are printed.
const NORIBA_TEXT_LINES: usize = 20;

const EXIT_INTERRUPTED: u8 = 130;

pub(crate) struct EntryConfig {
    /// The `noriba-cli` the controller tab runs (this executable).
    pub exe: PathBuf,
    /// The terminal that started the rehearsal (hyphenated lowercase).
    pub origin: String,
    /// The hermetic run: background tab, no log echo, no waiting for a key.
    pub check: bool,
    /// The result JSON on stdout and nothing else there.
    pub json: bool,
    /// The limit up to the result, counted from the start of the run. It does
    /// not apply after `result.json` arrived: the demo waits for Enter without
    /// a limit, and check mode gives the controller tab 5 s more.
    pub timeout: Duration,
    /// Where the run directory is made (the temp dir; a test directory in tests).
    pub base: PathBuf,
}

/// The time of the entry; tests replace the clock and the sleep.
pub(crate) struct Timing<'a> {
    pub clock: &'a dyn Clock,
    pub sleep: &'a dyn Fn(Duration),
    /// The time between two looks at the run directory.
    pub poll: Duration,
    /// The time between two `msg list` calls while the controller is listed.
    pub list_poll: Duration,
    /// Check mode: how long the controller may stay listed before it is closed.
    pub check_leave_limit: Duration,
    /// The time between two `msg list` calls while waiting for a result.
    pub controller_check: Duration,
    /// How long after the open a never-listed controller counts as gone.
    pub controller_grace: Duration,
    /// Called once, right before the entry returns.
    pub done: &'a dyn Fn(),
}

const TIMING: Timing<'static> = Timing {
    clock: &SystemClock,
    sleep: &std::thread::sleep,
    poll: POLL,
    list_poll: LIST_POLL,
    check_leave_limit: CHECK_LEAVE_LIMIT,
    controller_check: CONTROLLER_CHECK,
    controller_grace: CONTROLLER_GRACE,
    done: &interrupt::signal_cleaned,
};

/// Runs `demo sdd` and returns its exit code. `interrupted` is the flag the
/// Ctrl+C handler sets; `out` is stdout and `err` stderr.
pub(crate) fn run_entry(
    cfg: &EntryConfig,
    runner: &dyn CliRunner,
    interrupted: &AtomicBool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    run_entry_with(cfg, runner, interrupted, out, err, &TIMING)
}

/// `run_entry` with a timing of its own, so tests need no real sleeps.
pub(crate) fn run_entry_with(
    cfg: &EntryConfig,
    runner: &dyn CliRunner,
    interrupted: &AtomicBool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    timing: &Timing<'_>,
) -> ExitCode {
    let started = timing.clock.now();
    let mut entry = Entry {
        cfg,
        runner,
        interrupted,
        timing,
        out,
        err,
    };
    let code = entry.run(started + cfg.timeout);
    // Right before returning: a Windows close handler may be holding the
    // process until its cleanup is done.
    (timing.done)();
    code
}

struct Entry<'a> {
    cfg: &'a EntryConfig,
    runner: &'a dyn CliRunner,
    interrupted: &'a AtomicBool,
    timing: &'a Timing<'a>,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

/// What `result.json` is right now.
enum Found {
    Missing,
    Text(String),
    /// Present, but not a plain file.
    Refused(String),
}

impl Entry<'_> {
    fn run(&mut self, deadline: Instant) -> ExitCode {
        if let Err(text) = messaging_ready(self.runner) {
            if self.is_interrupted() {
                return ExitCode::from(EXIT_INTERRUPTED);
            }
            // noriba's own words, with control characters taken out and
            // nothing reworded, then the hint.
            let text = text.trim_end();
            if !text.is_empty() {
                self.warn(&display_safe(text, NORIBA_TEXT_LINES, LINE_COLS));
            }
            self.warn(MESSAGING_HINT);
            return ExitCode::from(2);
        }
        // A Ctrl+C that came while `msg status` ran: nothing is open yet, so
        // nothing needs closing.
        if self.is_interrupted() {
            self.warn("noriba-cli: demo sdd interrupted");
            return ExitCode::from(EXIT_INTERRUPTED);
        }
        let dir = match RunDir::create(&self.cfg.base) {
            Ok(dir) => dir,
            Err(e) => {
                self.warn(&format!(
                    "noriba-cli: demo sdd: cannot create the run directory under {}: {}",
                    self.cfg.base.display(),
                    display_safe(&e.to_string(), 1, LINE_COLS)
                ));
                return ExitCode::from(1);
            }
        };
        let spec = match self.controller_spec(&dir) {
            Ok(spec) => spec,
            Err(e) => {
                // Nothing was opened: the directory is only ours.
                self.warn(&format!(
                    "noriba-cli: demo sdd: cannot build the controller tab command: {}",
                    display_safe(&e, 1, LINE_COLS)
                ));
                self.remove_or_warn(dir);
                return ExitCode::from(1);
            }
        };
        let controller = match open_terminal(self.runner, &spec) {
            Ok(tid) => tid,
            Err(e) => {
                // The open child runs in its own process group, so the user's
                // Ctrl+C does not end it; 130 is still reachable when the open
                // fails for another reason while the flag is set. noriba may
                // have opened the tab already and its ID is unknown, so the
                // directory stays for it.
                if self.is_interrupted() {
                    self.warn("noriba-cli: demo sdd interrupted");
                    self.warn(
                        "a controller tab may have opened; close it by hand (its ID is unknown)",
                    );
                    self.warn(&format!("run dir kept: {}", dir.path().display()));
                    return ExitCode::from(EXIT_INTERRUPTED);
                }
                self.warn(&format!(
                    "noriba-cli: demo sdd: could not open the controller tab: {}",
                    display_safe(&e, 1, LINE_COLS)
                ));
                self.remove_or_warn(dir);
                return ExitCode::from(1);
            }
        };
        // The controller goes first: the cleanup closes the registry newest
        // first, so the controller (the one tab that holds the others) goes last.
        if let Err(e) = dir.register(&controller, CONTROLLER_ROLE) {
            self.warn(&format!(
                "noriba-cli: demo sdd: could not register the controller tab: {}",
                display_safe(&e.to_string(), 1, LINE_COLS)
            ));
        }
        self.watch(dir, &controller, deadline)
    }

    /// The command of the controller tab: this executable and fixed arguments
    /// only (spec section 4). No working directory is passed, so the tab
    /// starts where the caller is and never inside the run directory (Windows
    /// cannot remove a directory that is some process's current directory).
    fn controller_spec(&self, dir: &RunDir) -> Result<OpenSpec, String> {
        let mut command = vec![
            path_arg(&self.cfg.exe)?,
            "demo".to_string(),
            "controller".to_string(),
            "--run-dir".to_string(),
            path_arg(dir.path())?,
            "--origin".to_string(),
            self.cfg.origin.clone(),
            "--origin-pid".to_string(),
            std::process::id().to_string(),
        ];
        if self.cfg.check {
            command.push("--check".to_string());
        }
        Ok(OpenSpec {
            role: CONTROLLER_ROLE.to_string(),
            background: self.cfg.check,
            command,
            close_on_exit: true,
            shell: Some(native_shell().to_string()),
            desc: None,
        })
    }

    /// Polls until a result, the deadline or Ctrl+C.
    fn watch(&mut self, dir: RunDir, controller: &str, deadline: Instant) -> ExitCode {
        let clock = self.timing.clock;
        let mut log = LogTail::new(dir.path().join("controller.log"));
        let mut presence = Presence::new(clock.now(), self.timing);
        loop {
            // The result is read before the log: the controller writes the
            // log first, so a result seen here means every line is readable.
            let found = result_file(&dir);
            self.echo(&mut log);
            match found {
                Found::Text(text) => return self.finish(dir, controller, &text),
                Found::Refused(why) => return self.defect(dir, controller, &why),
                Found::Missing => {}
            }
            if self.is_interrupted() {
                self.warn("noriba-cli: demo sdd interrupted");
                return self.abort(&dir, controller, EXIT_INTERRUPTED);
            }
            let now = clock.now();
            if now >= deadline {
                self.warn(&format!(
                    "noriba-cli: demo sdd timed out after {} s",
                    self.cfg.timeout.as_secs()
                ));
                return self.abort(&dir, controller, 1);
            }
            if presence.gone(now, self.runner, controller) {
                // The controller may have written its result and left between
                // the read above and the look at `msg list`: the result wins.
                match result_file(&dir) {
                    Found::Text(text) => {
                        self.echo(&mut log);
                        return self.finish(dir, controller, &text);
                    }
                    Found::Refused(why) => return self.defect(dir, controller, &why),
                    Found::Missing => {}
                }
                self.echo(&mut log);
                self.warn("noriba-cli: demo sdd: the controller tab ended without a result");
                self.print_log_tail(&dir);
                return self.abort(&dir, controller, 1);
            }
            (self.timing.sleep)(self.timing.poll);
        }
    }

    /// The last lines of `controller.log`, when there is one: what the
    /// controller managed before it ended.
    fn print_log_tail(&mut self, dir: &RunDir) {
        let path = dir.path().join("controller.log");
        let Ok(bytes) = fs::read(&path) else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let from = lines.len().saturating_sub(LOG_TAIL_LINES);
        if lines.is_empty() {
            return;
        }
        self.warn(&format!("last lines of {}:", path.display()));
        for line in &lines[from..] {
            self.warn(&format!("  > {}", display_safe(line, 1, LINE_COLS)));
        }
    }

    /// The controller's progress, demo mode only. With `--json` stdout holds
    /// only the result, so the echo goes to stderr then.
    fn echo(&mut self, log: &mut LogTail) {
        if self.cfg.check {
            return;
        }
        for line in log.new_lines() {
            self.progress(&format!("  > {}", display_safe(&line, 1, LINE_COLS)));
        }
    }

    /// `result.json` is there: print it, wait for the controller tab to leave
    /// and settle the run directory.
    fn finish(&mut self, dir: RunDir, controller: &str, text: &str) -> ExitCode {
        let result = match parse_result(text) {
            Ok(result) => result,
            Err(e) => return self.defect(dir, controller, &e),
        };
        self.print_result(&result);
        self.wait_controller_left(&dir, controller);
        if result.ok {
            self.remove_or_warn(dir);
            ExitCode::SUCCESS
        } else {
            self.warn(&format!("run dir kept: {}", dir.path().display()));
            ExitCode::from(1)
        }
    }

    fn print_result(&mut self, result: &RunResult) {
        if self.cfg.json {
            let json = serde_json::to_string_pretty(&result_json(result))
                .unwrap_or_else(|e| serde_json::json!({ "error": e.to_string() }).to_string());
            let _ = writeln!(self.out, "{json}");
            // The summary carries the error line; with `--json` it goes here.
            if let Some(error) = &result.error {
                self.warn(&format!(
                    "noriba-cli: demo sdd: {}",
                    display_safe(error, 1, LINE_COLS)
                ));
            }
        } else {
            let _ = write!(self.out, "{}", summary(result));
        }
    }

    /// A `result.json` that does not parse is a defect (it is written through
    /// tmp + rename, so it is never half a file): name it, keep the directory,
    /// close what the run opened and stop at once.
    fn defect(&mut self, dir: RunDir, controller: &str, why: &str) -> ExitCode {
        self.warn(&format!(
            "noriba-cli: demo sdd: result.json is not usable: {}",
            display_safe(why, 1, LINE_COLS)
        ));
        self.abort(&dir, controller, 1)
    }

    /// Timeout, Ctrl+C or a defect: close everything registered, newest first
    /// and the controller last, keep the directory and name it.
    fn abort(&mut self, dir: &RunDir, controller: &str, code: u8) -> ExitCode {
        let mut warned = false;
        let mut tids = self.registry_or_warn(dir, &mut warned);
        tids.retain(|t| normalise_tid(t).as_deref() != Some(controller));
        tids.reverse();
        tids.push(controller.to_string());
        let mut seen = Vec::new();
        for tid in tids {
            if seen.contains(&tid) {
                continue;
            }
            self.close_and_unregister(dir, &tid);
            seen.push(tid);
        }
        // The controller may have registered an agent after the first read;
        // with the controller closed nothing registers any more, so one more
        // read sees every tab left.
        for tid in self.registry_or_warn(dir, &mut warned) {
            if !seen.contains(&tid) {
                self.close_and_unregister(dir, &tid);
                seen.push(tid);
            }
        }
        self.warn(&format!("run dir kept: {}", dir.path().display()));
        ExitCode::from(code)
    }

    /// The registered TIDs; an unreadable registry is printed once (the tabs
    /// in it may still be open) and counts as empty.
    fn registry_or_warn(&mut self, dir: &RunDir, warned: &mut bool) -> Vec<String> {
        match dir.registered() {
            Ok(tids) => tids,
            Err(e) => {
                if !*warned {
                    *warned = true;
                    self.warn(&format!(
                        "noriba-cli: could not read the registry, tabs it lists may still be open: {}",
                        display_safe(&e.to_string(), 1, LINE_COLS)
                    ));
                }
                Vec::new()
            }
        }
    }

    /// Waits until the controller tab has left `msg list`: its viewer shows
    /// `<run dir>/intro.md` until then, and removing the directory earlier
    /// would show "Deleted" on the last screen. Check mode gives it a few
    /// seconds and then closes it; the demo waits as long as the user likes.
    /// Ctrl+C closes the tab and goes on.
    fn wait_controller_left(&mut self, dir: &RunDir, controller: &str) {
        let clock = self.timing.clock;
        let began = clock.now();
        let mut prompted = false;
        let mut failures = 0u32;
        loop {
            match listed_ids(self.runner) {
                Ok(ids) => {
                    failures = 0;
                    if !ids.iter().any(|id| id == controller) {
                        return;
                    }
                }
                Err(e) => {
                    failures += 1;
                    if failures >= MAX_LIST_FAILURES {
                        self.warn(&format!(
                            "noriba-cli: demo sdd: msg list keeps failing ({}), not waiting for the controller tab",
                            display_safe(&e, 1, LINE_COLS)
                        ));
                        return;
                    }
                }
            }
            if self.is_interrupted()
                || (self.cfg.check
                    && clock.now().saturating_duration_since(began)
                        >= self.timing.check_leave_limit)
            {
                self.close_and_unregister(dir, controller);
                return;
            }
            if !self.cfg.check && !prompted {
                self.progress("Press Enter in the demo tab to close it.");
                prompted = true;
            }
            (self.timing.sleep)(self.timing.list_poll);
        }
    }

    /// Closes one tab. `AlreadyGone` is fine: it closed by itself. A tab that
    /// is closed or gone leaves `terminals.txt`, so a kept directory lists
    /// only what may still be open; a failed close stays listed and is printed.
    fn close_and_unregister(&mut self, dir: &RunDir, tid: &str) {
        match close_terminal(self.runner, tid) {
            CloseOutcome::Closed | CloseOutcome::AlreadyGone => {
                if let Err(e) = dir.unregister(tid) {
                    self.warn(&format!(
                        "noriba-cli: could not update the registry: {}",
                        display_safe(&e.to_string(), 1, LINE_COLS)
                    ));
                }
            }
            CloseOutcome::Failed(e) => self.warn(&format!(
                "noriba-cli: could not close {}: {}",
                display_safe(tid, 1, 64),
                display_safe(&e, 1, LINE_COLS)
            )),
        }
    }

    /// Removes the run directory; a failure is only a warning.
    fn remove_or_warn(&mut self, dir: RunDir) {
        let path = dir.path().to_path_buf();
        if let Err(e) = dir.remove() {
            self.warn(&removal_warning(&e, &path));
        }
    }

    fn is_interrupted(&self) -> bool {
        self.interrupted.load(Ordering::SeqCst)
    }

    /// A line for the user on stderr.
    fn warn(&mut self, line: &str) {
        let _ = writeln!(self.err, "{line}");
    }

    /// A progress line: stdout, or stderr when stdout is the JSON.
    fn progress(&mut self, line: &str) {
        let _ = if self.cfg.json {
            writeln!(self.err, "{line}")
        } else {
            writeln!(self.out, "{line}")
        };
    }
}

/// The warning for a run directory that could not be removed.
fn removal_warning(e: &io::Error, dir: &Path) -> String {
    format!(
        "noriba-cli: warning: could not remove the run directory {}: {}",
        dir.display(),
        display_safe(&e.to_string(), 1, LINE_COLS)
    )
}

/// `result.json` as it is now. A symlink or a directory under that name is
/// refused (the controller only ever writes a plain file there); a read that
/// fails (a virus scanner holding the new file, say) counts as "not yet".
fn result_file(dir: &RunDir) -> Found {
    let path = dir.path().join("result.json");
    match fs::symlink_metadata(&path) {
        Err(_) => Found::Missing,
        Ok(meta) if !meta.is_file() => Found::Refused("it is not a plain file".to_string()),
        Ok(_) => match fs::read(&path) {
            Ok(bytes) => Found::Text(String::from_utf8_lossy(&bytes).into_owned()),
            Err(_) => Found::Missing,
        },
    }
}

/// Whether the controller tab has left `msg list` before it wrote a result.
/// Asked about once a second, not on every poll. A look counts as "absent"
/// only after the controller was listed once, or after the grace since the
/// open; a failing `msg list` is unknown, and breaks the run of looks.
struct Presence {
    opened: Instant,
    next: Instant,
    every: Duration,
    grace: Duration,
    listed: bool,
    absent: u32,
}

impl Presence {
    fn new(opened: Instant, timing: &Timing<'_>) -> Self {
        Self {
            opened,
            next: opened + timing.controller_check,
            every: timing.controller_check,
            grace: timing.controller_grace,
            listed: false,
            absent: 0,
        }
    }

    /// True once the controller has been unlisted for `GONE_LOOKS` looks in a row.
    fn gone(&mut self, now: Instant, runner: &dyn CliRunner, controller: &str) -> bool {
        if now < self.next {
            return false;
        }
        self.next = now + self.every;
        match listed_ids(runner) {
            Ok(ids) if ids.iter().any(|id| id == controller) => {
                self.listed = true;
                self.absent = 0;
            }
            Ok(_) if self.listed || now.saturating_duration_since(self.opened) >= self.grace => {
                self.absent += 1;
            }
            Ok(_) | Err(_) => self.absent = 0,
        }
        self.absent >= GONE_LOOKS
    }
}

/// The complete lines `controller.log` gained since the last look.
struct LogTail {
    path: PathBuf,
    offset: usize,
}

impl LogTail {
    fn new(path: PathBuf) -> Self {
        Self { path, offset: 0 }
    }

    /// A last line with no `\n` yet is left for the next look.
    fn new_lines(&mut self) -> Vec<String> {
        let Ok(bytes) = fs::read(&self.path) else {
            return Vec::new();
        };
        let Some(tail) = bytes.get(self.offset..) else {
            return Vec::new();
        };
        let Some(end) = tail.iter().rposition(|b| *b == b'\n') else {
            return Vec::new();
        };
        self.offset += end + 1;
        String::from_utf8_lossy(&tail[..=end])
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_string)
            .collect()
    }
}

#[cfg(test)]
mod gone_tests;
#[cfg(test)]
mod path_tests;
#[cfg(test)]
mod tests;
