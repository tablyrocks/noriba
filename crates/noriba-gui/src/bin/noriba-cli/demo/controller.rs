//! The controller of the rehearsal (#370, spec section 5.3): it runs in its own
//! tab, opens the fake worker and reviewers, drives the 12 steps of the
//! scenario, closes every terminal it opened and writes `result.json`.
//!
//! `CliStage` is the `Stage` the scenario runs on: every noriba operation is a
//! child `noriba-cli` process behind `CliRunner`, every message comes through
//! the inbox, and a message is accepted only from a terminal this controller
//! opened and is waiting on (spec section 4). Received text reaches the log,
//! the screen and `result.json` only through `display_safe`.
//!
//! The entry command (`demo sdd`) can die without cleaning up: its tab is
//! closed or it is killed hard. This controller runs in a tab of its own that
//! noriba started, so it would play on with nobody watching. It therefore
//! watches the entry's process (`OriginWatch`), as the agents watch the
//! controller, and cleans up itself when the entry is gone (see `run_controller` and the
//! `CliStage` fields).

use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use super::cli_ops::{
    CliRunner, CloseOutcome, OpenSpec, close_terminal, listed_ids, native_shell, open_terminal,
    path_arg, send,
};
use super::clock::{Clock, SystemClock};
use super::message::{DemoRequest, display_safe, render_request, split_delivery};
use super::origin::OriginWatch;
use super::paste_reader::InputEvent;
use super::present::Presenter;
use super::report::{Mode, RunResult, result_json, summary};
use super::run_dir::RunDir;
use super::scenario::{Outcome, Stage, StepName, StepResult, role, run_scenario_with};
use super::show::{self, Style};
use super::tid::normalise_tid;
use crate::args::AgentKind;

/// The pause before each step in demo mode, so the story can be followed.
const STEP_PAUSE: Duration = Duration::from_millis(1500);

/// How often `wait_unlisted` asks `msg list` again.
const LIST_POLL: Duration = Duration::from_millis(200);

/// The longest single wait on the inbox, so a deadline is looked at often.
const RECV_SLICE: Duration = Duration::from_secs(1);

/// The width of a logged cleanup error.
const ERROR_COLS: usize = 400;

const EXIT_INTERRUPTED: u8 = 130;

/// The detail of the step that was running when the entry went away.
const ORIGIN_GONE: &str = "the demo sdd command that started this run is gone";

/// The line shown before the controller closes its own tab for that reason.
const ORIGIN_GONE_LINE: &str = "The demo sdd command that started this run has ended; closing.";

pub(crate) struct ControllerConfig {
    /// The `noriba-cli` the agent tabs run (the controller's own executable).
    pub exe: PathBuf,
    /// This terminal, hyphenated lowercase: the one terminal the agents answer.
    pub own_tid: String,
    /// The terminal of the entry command; only written once to the log.
    pub origin: String,
    /// The hermetic run: background tabs, no pacing, no final wait.
    pub check: bool,
}

/// The time of the controller; tests replace the clock and the sleep.
pub(crate) struct Timing<'a> {
    pub clock: &'a dyn Clock,
    pub sleep: &'a dyn Fn(Duration),
    /// The pause before a step in demo mode.
    pub step_pause: Duration,
    /// The time between two `msg list` calls of `wait_unlisted`.
    pub list_poll: Duration,
    /// The longest single wait on the inbox.
    pub recv_slice: Duration,
}

const TIMING: Timing<'static> = Timing {
    clock: &SystemClock,
    sleep: &std::thread::sleep,
    step_pause: STEP_PAUSE,
    list_poll: LIST_POLL,
    recv_slice: RECV_SLICE,
};

/// The `Stage` of the real run.
struct CliStage<'a> {
    cfg: &'a ControllerConfig,
    dir: &'a RunDir,
    runner: &'a dyn CliRunner,
    inbox: &'a Receiver<InputEvent>,
    timing: &'a Timing<'a>,
    /// The sidebar list and the viewer; demo mode only.
    presenter: Option<Presenter<'a>>,
    out: &'a mut dyn Write,
    /// A Ctrl+C arrived while a reply was awaited.
    interrupted: bool,
    /// The process of the entry command.
    watch: &'a dyn OriginWatch,
    /// The watch reported the entry gone. Once set it stays set, and every
    /// `Stage` call that can fail fails with `ORIGIN_GONE` at once:
    /// `before_step` cannot fail itself, so this is how the step it paces
    /// learns of it.
    origin_gone: bool,
}

impl CliStage<'_> {
    /// One line of `controller.log`. A log that cannot be written must not
    /// stop the run, so a failure is dropped.
    fn log(&self, line: &str) {
        let _ = self.dir.log(line);
    }

    /// Looks at the watch (once gone, always gone) and says whether the entry
    /// command is gone.
    fn entry_gone(&mut self) -> bool {
        if !self.origin_gone && !self.watch.alive() {
            self.origin_gone = true;
            self.log("the demo sdd command that started this run is gone");
        }
        self.origin_gone
    }

    /// `Err` for a call that must not start new work once the entry is gone.
    fn check_recorded(&self) -> Result<(), String> {
        if self.origin_gone {
            Err(ORIGIN_GONE.to_string())
        } else {
            Ok(())
        }
    }

    /// The tab command of an agent: the controller's own executable and fixed
    /// arguments only (spec section 4); nothing received is part of it.
    fn agent_command(&self, kind: AgentKind) -> Result<Vec<String>, String> {
        let kind = match kind {
            AgentKind::Worker => "worker",
            AgentKind::Reviewer => "reviewer",
        };
        let mut command = vec![
            path_arg(&self.cfg.exe)?,
            "demo".to_string(),
            "agent".to_string(),
            "--kind".to_string(),
            kind.to_string(),
            "--run-dir".to_string(),
            path_arg(self.dir.path())?,
            "--controller".to_string(),
            self.cfg.own_tid.clone(),
        ];
        if self.cfg.check {
            command.push("--check".to_string());
        }
        Ok(command)
    }
}

impl Stage for CliStage<'_> {
    fn open(&mut self, kind: AgentKind) -> Result<String, String> {
        self.check_recorded()?;
        let role = role(kind);
        let spec = OpenSpec {
            role: role.to_string(),
            background: self.cfg.check,
            command: self.agent_command(kind)?,
            close_on_exit: true,
            shell: Some(native_shell().to_string()),
            desc: None,
        };
        let tid = open_terminal(self.runner, &spec)?;
        // The terminal is open: a registry that cannot be written must not
        // make `open` fail, or the scenario would never learn of the tab.
        if let Err(e) = self.dir.register(&tid, role) {
            self.log(&format!("could not register {tid}: {e}"));
        }
        Ok(tid)
    }

    fn send(&mut self, tid: &str, req: &DemoRequest) -> Result<(), String> {
        self.check_recorded()?;
        send(self.runner, tid, &render_request(req))
    }

    fn await_reply(&mut self, from: &str, timeout: Duration) -> Result<String, String> {
        let clock = self.timing.clock;
        let deadline = clock.now() + timeout;
        loop {
            if self.entry_gone() {
                return Err(ORIGIN_GONE.to_string());
            }
            let left = deadline.saturating_duration_since(clock.now());
            if left.is_zero() {
                return Err(format!("no reply within {} s", timeout.as_secs()));
            }
            match self.inbox.recv_timeout(left.min(self.timing.recv_slice)) {
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err("input closed".to_string()),
                Ok(InputEvent::Interrupt) => {
                    self.interrupted = true;
                    return Err("interrupted".to_string());
                }
                Ok(InputEvent::Oversized) => {
                    self.log("dropped a message over the size limit");
                }
                // A key pressed in the controller's tab is not a reply.
                Ok(InputEvent::Enter) => {}
                Ok(InputEvent::Message(text)) => match split_delivery(&text) {
                    Some((header, body)) => {
                        let sender = header.id.as_deref().and_then(normalise_tid);
                        if sender.as_deref() == Some(from) {
                            return Ok(body.to_string());
                        }
                        let id = header.id.as_deref().unwrap_or("-");
                        self.log(&format!(
                            "dropped a message from {}",
                            display_safe(id, 1, 64)
                        ));
                    }
                    None => self.log("dropped a message with no sender header"),
                },
            }
        }
    }

    fn close(&mut self, tid: &str) -> CloseOutcome {
        let outcome = close_terminal(self.runner, tid);
        if matches!(outcome, CloseOutcome::Closed | CloseOutcome::AlreadyGone)
            && let Err(e) = self.dir.unregister(tid)
        {
            self.log(&format!("could not unregister {tid}: {e}"));
        }
        outcome
    }

    fn wait_unlisted(&mut self, tids: &[&str], timeout: Duration) -> Result<(), String> {
        let clock = self.timing.clock;
        let deadline = clock.now() + timeout;
        loop {
            if self.entry_gone() {
                return Err(ORIGIN_GONE.to_string());
            }
            let last = match listed_ids(self.runner) {
                Ok(listed) => {
                    let still: Vec<&str> = tids
                        .iter()
                        .copied()
                        .filter(|t| listed.iter().any(|l| l == t))
                        .collect();
                    if still.is_empty() {
                        return Ok(());
                    }
                    format!("still listed: {}", still.join(", "))
                }
                // A failing `msg list` is retried until the deadline.
                Err(e) => format!("msg list failed: {e}"),
            };
            if clock.now() >= deadline {
                return Err(last);
            }
            (self.timing.sleep)(self.timing.list_poll);
        }
    }

    fn before_step(&mut self, step: StepName, results: &[StepResult]) {
        let index = StepName::ALL.iter().position(|s| *s == step).unwrap_or(0);
        // Before the pause: nobody is there to follow the story any more.
        let gone = self.entry_gone();
        if !gone && let Some(presenter) = &self.presenter {
            // The display comes first, so the pause is spent looking at it.
            presenter.before(step, index, results);
        }
        if !gone && !self.cfg.check {
            (self.timing.sleep)(self.timing.step_pause);
        }
        let line = format!(
            "step {}/{} {}",
            index + 1,
            StepName::ALL.len(),
            step.as_str()
        );
        self.log(&line);
        show::line(self.out, Style::Cyan, &line);
    }
}

/// Runs the scenario in this tab and returns the internal outcome code: 0 for a
/// run that passed, 1 for one that did not, 130 after Ctrl+C. The process does
/// not exit with it (`demo::exit_for_tab` maps it to 0, see there). Every terminal opened is
/// closed whatever happens, and `result.json` is written last.
///
/// Deadlines (`REPLY_TIMEOUT` for a reply, `UNLIST_TIMEOUT` for a terminal to
/// leave `msg list`) are checked between child `noriba-cli` calls, and a child
/// call is bounded only by noriba-cli's own IPC timeouts: a step can end up to
/// one child call (about the reply timeout plus 11 s) later than its deadline.
///
/// The entry command can die without cleaning up (its tab closed, a hard
/// kill), and this controller then runs on alone: `watch` is looked at before
/// each pause, at every slice of a reply wait and at every `wait_unlisted`
/// poll. When it reports the entry gone the current step fails with
/// `ORIGIN_GONE`, the normal cleanup closes every agent tab, `result.json` is
/// written (ok false) and the controller returns 1 (the process exits 0, see
/// `exit_for_tab`) without the final Enter wait in either mode: nobody started
/// it any more, and its tab closes with it. A watch that reports gone only
/// after `result.json` is written changes nothing: the viewer may still be
/// reading, so the Enter wait stays.
///
/// Only `await_reply` reads the inbox while the scenario runs, so a Ctrl+C
/// pressed at any other time (pacing, closes, `wait_unlisted`) is seen only by
/// the final drain: the run goes on and returns its own code, not 130.
pub(crate) fn run_controller(
    dir: RunDir,
    cfg: &ControllerConfig,
    runner: &dyn CliRunner,
    inbox: Receiver<InputEvent>,
    out: &mut dyn Write,
    watch: &dyn OriginWatch,
) -> u8 {
    run_controller_with(dir, cfg, runner, inbox, out, &TIMING, watch)
}

/// `run_controller` with a timing of its own, so tests need no real sleeps.
pub(crate) fn run_controller_with(
    dir: RunDir,
    cfg: &ControllerConfig,
    runner: &dyn CliRunner,
    inbox: Receiver<InputEvent>,
    out: &mut dyn Write,
    timing: &Timing<'_>,
    watch: &dyn OriginWatch,
) -> u8 {
    let started = timing.clock.now();
    let mode = if cfg.check { Mode::Check } else { Mode::Demo };
    let _ = dir.log(&format!(
        "controller started (origin {}, mode {})",
        cfg.origin,
        mode.as_str()
    ));
    let mut stage = CliStage {
        cfg,
        dir: &dir,
        runner,
        inbox: &inbox,
        timing,
        // Check mode never touches the sidebar or the viewer.
        presenter: (!cfg.check).then_some(Presenter { runner, dir: &dir }),
        out: &mut *out,
        interrupted: false,
        watch,
        origin_gone: false,
    };
    if let Some(presenter) = &stage.presenter {
        presenter.start();
    }
    let outcome = run_scenario_with(&mut stage, timing.clock);
    // The failed row can only be drawn here: `before_step` is never called
    // after a failure.
    if let Some(presenter) = &stage.presenter {
        presenter.finish(&outcome.steps);
    }
    let error = clean_up(&mut stage, &outcome);
    let interrupted = stage.interrupted;
    let origin_gone = stage.origin_gone;
    // A loss first seen after the last failing point (a close cannot fail)
    // leaves every step ok: the result must still say it did not pass, so
    // `result.json`, the log line, the summary and the exit code agree.
    let error = error.or_else(|| origin_gone.then(|| ORIGIN_GONE.to_string()));
    let elapsed = timing.clock.now().saturating_duration_since(started);
    let result = RunResult::new(
        mode,
        &outcome.steps,
        elapsed,
        error.as_deref(),
        Some(dir.path()),
    );
    // `finish` logs first and writes `result.json` last (see its doc). The log
    // line is the scenario's verdict; the exit code also covers the write.
    let line = if result.ok {
        "finished: PASS"
    } else {
        "finished: FAIL"
    };
    let written = dir.finish(line, &result_json(&result));
    if let Err(e) = &written {
        show::line(
            out,
            Style::Red,
            &format!(
                "could not write result.json: {}",
                display_safe(&e.to_string(), 1, 200)
            ),
        );
    }
    show::line(out, Style::Plain, summary(&result).trim_end());
    if origin_gone {
        show::line(out, Style::Plain, ORIGIN_GONE_LINE);
    }
    if !cfg.check && !interrupted && !origin_gone {
        // What was typed before this point is not an answer to the prompt; a
        // Ctrl+C among it still ends the demo.
        let stopped = drain_queued(&inbox);
        show::line(out, Style::Dim, "Press Enter to close this demo");
        if !stopped {
            wait_for_enter(&inbox);
        }
    }
    if written.is_err() {
        return 1;
    }
    if interrupted {
        EXIT_INTERRUPTED
    } else if result.ok {
        0
    } else {
        1
    }
}

/// Closes what the scenario left open, newest first, then anything still in
/// the registry that was not tried (defence in depth). The controller's own
/// tab, which the entry registers too, is never closed here and stays listed
/// for the entry's own cleanup. `Some` text when a terminal could not be closed.
fn clean_up(stage: &mut CliStage<'_>, outcome: &Outcome) -> Option<String> {
    let mut failures = Vec::new();
    let mut tried = HashSet::new();
    let mut close = |stage: &mut CliStage<'_>, tid: &str| {
        if !tried.insert(tid.to_string()) {
            return;
        }
        // `AlreadyGone` is fine: the tab closed by itself.
        if let CloseOutcome::Failed(e) = stage.close(tid) {
            failures.push(format!("could not close {tid}: {e}"));
        }
    };
    for tid in outcome.open_tids.iter().rev() {
        close(stage, tid);
    }
    let own = normalise_tid(&stage.cfg.own_tid);
    match stage.dir.registered() {
        Ok(left) => {
            for tid in left {
                if normalise_tid(&tid) != own {
                    close(stage, &tid);
                }
            }
        }
        Err(e) => stage.log(&format!("could not read the registry: {e}")),
    }
    if failures.is_empty() {
        return None;
    }
    let text = format!("cleanup: {}", failures.join("; ")).replace('\n', " ");
    Some(display_safe(&text, 1, ERROR_COLS))
}

/// Drops what is already queued (an Enter typed early, a late message, an
/// oversized input); true when a Ctrl+C was among it, which ends the demo.
fn drain_queued(inbox: &Receiver<InputEvent>) -> bool {
    let mut interrupted = false;
    while let Ok(event) = inbox.try_recv() {
        interrupted |= event == InputEvent::Interrupt;
    }
    interrupted
}

/// The last thing a demo does: wait for Enter. Ctrl+C or a closed input end
/// the wait too; anything else is ignored.
fn wait_for_enter(inbox: &Receiver<InputEvent>) {
    loop {
        match inbox.recv() {
            Ok(InputEvent::Enter | InputEvent::Interrupt) | Err(_) => return,
            Ok(InputEvent::Message(_) | InputEvent::Oversized) => {}
        }
    }
}

#[cfg(test)]
mod tests;
