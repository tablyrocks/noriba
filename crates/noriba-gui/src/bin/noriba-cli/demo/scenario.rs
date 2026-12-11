//! The scenario of the rehearsal (#370): the 12 steps of the mini SDD story
//! (spec section 5.3) as a state machine over a `Stage` seam.
//!
//! Pure: no process, no console, no sleeping. The controller implements
//! `Stage` over `CliRunner` and the inbox; tests implement it over a script.
//! The scenario only ever sends to, waits on or closes a terminal ID it got
//! from `Stage::open` (spec section 4); `Stage::await_reply(from, ..)` promises
//! to return only a message whose (normalised) header id equals `from`.

use std::time::Duration;

use crate::args::AgentKind;

use super::cli_ops::CloseOutcome;
use super::clock::Clock;
use super::message::{DemoRequest, display_safe, ready_status, review_status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepName {
    OpenWorker,
    SendTask,
    WorkerReady1,
    OpenReviewer1,
    Review1,
    CloseReviewer1,
    SendFix,
    WorkerReady2,
    OpenReviewer2,
    Review2,
    CloseAll,
    CloseAgain,
}

impl StepName {
    /// The step name of spec section 5.3, as written in `result.json`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::OpenWorker => "open-worker",
            Self::SendTask => "send-task",
            Self::WorkerReady1 => "worker-ready-1",
            Self::OpenReviewer1 => "open-reviewer-1",
            Self::Review1 => "review-1",
            Self::CloseReviewer1 => "close-reviewer-1",
            Self::SendFix => "send-fix",
            Self::WorkerReady2 => "worker-ready-2",
            Self::OpenReviewer2 => "open-reviewer-2",
            Self::Review2 => "review-2",
            Self::CloseAll => "close-all",
            Self::CloseAgain => "close-again",
        }
    }
}

impl StepName {
    /// The steps in the order they run.
    pub(crate) const ALL: [StepName; 12] = [
        StepName::OpenWorker,
        StepName::SendTask,
        StepName::WorkerReady1,
        StepName::OpenReviewer1,
        StepName::Review1,
        StepName::CloseReviewer1,
        StepName::SendFix,
        StepName::WorkerReady2,
        StepName::OpenReviewer2,
        StepName::Review2,
        StepName::CloseAll,
        StepName::CloseAgain,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepResult {
    pub name: StepName,
    pub ok: bool,
    /// The time of the step's own work; the pacing of `before_step` is not in it.
    pub ms: u64,
    pub detail: String,
}

/// The effects the scenario needs; the controller implements it over
/// `CliRunner` and the inbox, tests over fakes. An `Err` carries the text the
/// step shows as its detail.
///
/// The scenario's cleanup relies on three promises, which every implementation
/// must keep:
/// - `open` returns `Err` only when no terminal is left open. An
///   implementation whose later setup fails after the terminal opened (say,
///   registering it) must close it itself or still return `Ok(tid)`; otherwise
///   the ID never reaches `Outcome::open_tids` and the terminal leaks. The one
///   exception: when `terminal open` succeeds but prints no terminal ID there
///   is nothing to close, so a terminal that did open is left to the user.
/// - `close` returning `Failed` means the terminal may still be open (it stays
///   in `open_tids` and the caller closes it again); `Closed` and
///   `AlreadyGone` mean it is gone.
/// - `await_reply` and `wait_unlisted` fail with a detail the step shows, as
///   documented on each method.
pub(crate) trait Stage {
    /// Opens a terminal running the fake agent of `kind` (its role is
    /// `role(kind)`); the new terminal ID. `Err` only when no terminal is left
    /// open. The `Ok` ID is normalised (`tid::normalise_tid`), because the
    /// scenario compares IDs as strings. When `terminal open` succeeds but
    /// prints no terminal ID, there is nothing to close: `open` returns `Err`
    /// naming the printed text, and that terminal, if one opened, is left to
    /// the user (the only case where an `Err` may leave a terminal open).
    fn open(&mut self, kind: AgentKind) -> Result<String, String>;
    /// Sends `req` to `tid` once; never retried (a failure may still have delivered it).
    fn send(&mut self, tid: &str, req: &DemoRequest) -> Result<(), String>;
    /// The body of the next message whose header id is `from` (`from` is
    /// always an ID `open` returned; the header id is normalised before the
    /// comparison). Messages from any other terminal are dropped, not
    /// buffered, and do not restart the wait: `timeout` is a deadline from the
    /// call (spec section 5.3, 30 s for one message), so a chatty stray sender
    /// cannot hold a step forever. An `Oversized` input is logged and the wait
    /// goes on. `Err` at the deadline, and on an `Interrupt` (Ctrl+C in the
    /// controller tab fails the current step and the caller cleans up). Only
    /// this method reads the inbox: a Ctrl+C that arrives during any other
    /// method (the `before_step` pacing, `wait_unlisted`, a slow `open`) stays
    /// queued for the next `await_reply` or for the final Enter wait; steps 11
    /// and 12 have no later `await_reply`, so there it is seen only by that
    /// final wait (demo) or not at all (check).
    fn await_reply(&mut self, from: &str, timeout: Duration) -> Result<String, String>;
    /// Closes `tid`: `Failed` means it may still be open; `Closed` and
    /// `AlreadyGone` mean it is gone.
    fn close(&mut self, tid: &str) -> CloseOutcome;
    /// Waits until none of `tids` is in the `msg list` table any more. A
    /// failing `msg list` is retried until the timeout, not an end of the wait.
    /// `Err` at the timeout names the IDs still listed, or the last list error.
    fn wait_unlisted(&mut self, tids: &[&str], timeout: Duration) -> Result<(), String>;
    /// Logs and shows the step; in demo mode also the sidebar update and the
    /// pacing. `results` are the steps that ran before it (all passed: the
    /// scenario stops at the first failure and never calls this again). Must
    /// not read the inbox.
    fn before_step(&mut self, step: StepName, results: &[StepResult]);
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    /// The steps that ran, the failed one last.
    pub steps: Vec<StepResult>,
    /// Every terminal ID still open, in the order opened (the caller closes them in reverse).
    pub open_tids: Vec<String>,
}

pub(crate) const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const UNLIST_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const TASK: &str = "demo-1";
pub(crate) const WORKER_ROLE: &str = "demo-worker";
pub(crate) const REVIEWER_ROLE: &str = "demo-reviewer";

/// The messaging role of the terminal that runs the agent of `kind`.
pub(crate) fn role(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Worker => WORKER_ROLE,
        AgentKind::Reviewer => REVIEWER_ROLE,
    }
}

/// Runs the scenario on the real clock; stops at the first failed step.
// The controller runs it on its own timing (`run_scenario_with`); test-only.
#[cfg(test)]
pub(crate) fn run_scenario(stage: &mut dyn Stage) -> Outcome {
    run_scenario_with(stage, &super::clock::SystemClock)
}

/// `run_scenario` with a clock of its own, so tests drive `ms`.
pub(crate) fn run_scenario_with(stage: &mut dyn Stage, clock: &dyn Clock) -> Outcome {
    let mut run = Run {
        stage,
        worker: None,
        reviewer1: None,
        reviewer2: None,
        open_tids: Vec::new(),
    };
    let mut steps = Vec::new();
    for name in StepName::ALL {
        run.stage.before_step(name, &steps);
        // Measured after `before_step` returns, so demo pacing does not count.
        let start = clock.now();
        let result = run.execute(name);
        let ms = clock.now().saturating_duration_since(start).as_millis();
        let ok = result.is_ok();
        let (Ok(detail) | Err(detail)) = result;
        steps.push(StepResult {
            name,
            ok,
            ms: u64::try_from(ms).unwrap_or(u64::MAX),
            detail,
        });
        if !ok {
            break;
        }
    }
    Outcome {
        steps,
        open_tids: run.open_tids,
    }
}

/// The state the steps share: the terminals opened so far.
struct Run<'a> {
    stage: &'a mut dyn Stage,
    worker: Option<String>,
    reviewer1: Option<String>,
    reviewer2: Option<String>,
    open_tids: Vec<String>,
}

/// A terminal the scenario opened.
enum Who {
    Worker,
    Reviewer1,
    Reviewer2,
}

/// A step's result: Ok / Err both carry the detail.
type StepOutcome = Result<String, String>;

impl Run<'_> {
    fn execute(&mut self, name: StepName) -> StepOutcome {
        match name {
            StepName::OpenWorker => {
                let tid = self.open(AgentKind::Worker)?;
                self.worker = Some(tid.clone());
                Ok(tid)
            }
            StepName::SendTask => self.send(&Who::Worker, &DemoRequest::Task { task: TASK.into() }),
            StepName::WorkerReady1 => self.expect(&Who::Worker, ready_status(TASK, 1)),
            StepName::OpenReviewer1 => {
                let tid = self.open(AgentKind::Reviewer)?;
                self.reviewer1 = Some(tid.clone());
                Ok(tid)
            }
            StepName::Review1 => self.review(&Who::Reviewer1, 1),
            StepName::CloseReviewer1 => self.close_reviewer1(),
            StepName::SendFix => self.send(
                &Who::Worker,
                &DemoRequest::Fix {
                    task: TASK.into(),
                    round: 1,
                },
            ),
            StepName::WorkerReady2 => self.expect(&Who::Worker, ready_status(TASK, 2)),
            StepName::OpenReviewer2 => self.open_reviewer2(),
            StepName::Review2 => self.review(&Who::Reviewer2, 2),
            StepName::CloseAll => self.close_all(),
            StepName::CloseAgain => self.close_again(),
        }
    }
}

impl Run<'_> {
    /// The ID a terminal got from `open`; the step order guarantees it is set.
    fn tid(&self, who: &Who) -> String {
        let slot = match who {
            Who::Worker => &self.worker,
            Who::Reviewer1 => &self.reviewer1,
            Who::Reviewer2 => &self.reviewer2,
        };
        slot.clone().expect("opened by an earlier step")
    }

    /// Opens a terminal; it counts as open from here on, whatever the step decides next.
    fn open(&mut self, kind: AgentKind) -> Result<String, String> {
        let tid = self.stage.open(kind)?;
        self.open_tids.push(tid.clone());
        Ok(tid)
    }

    /// `tid` is no longer open.
    fn forget(&mut self, tid: &str) {
        if let Some(at) = self.open_tids.iter().position(|t| t == tid) {
            self.open_tids.remove(at);
        }
    }

    fn send(&mut self, who: &Who, req: &DemoRequest) -> StepOutcome {
        let tid = self.tid(who);
        self.stage.send(&tid, req).map(|()| "sent".to_string())
    }

    /// Waits for a reply from `who` whose first non-empty line, trimmed, is `want`.
    fn expect(&mut self, who: &Who, want: String) -> StepOutcome {
        let tid = self.tid(who);
        let body = self.stage.await_reply(&tid, REPLY_TIMEOUT)?;
        let line = body
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("");
        if line == want {
            Ok(line.to_string())
        } else {
            // From a terminal the scenario opened, but still text nobody vouches for.
            Err(format!("unexpected reply: {}", display_safe(line, 1, 200)))
        }
    }

    /// The request, then the reply; a send failure fails the step without waiting.
    fn review(&mut self, who: &Who, round: u32) -> StepOutcome {
        let req = DemoRequest::Review {
            task: TASK.into(),
            round,
        };
        self.send(who, &req)?;
        self.expect(who, review_status(TASK, round))
    }

    /// What a close means for `open_tids`; Err is the bare reason.
    fn settle(&mut self, tid: &str, outcome: CloseOutcome) -> Result<(), String> {
        match outcome {
            CloseOutcome::Closed => {
                self.forget(tid);
                Ok(())
            }
            CloseOutcome::AlreadyGone => {
                self.forget(tid);
                Err("closed by itself before the controller closed it".to_string())
            }
            CloseOutcome::Failed(e) => Err(e),
        }
    }

    fn close_reviewer1(&mut self) -> StepOutcome {
        let tid = self.tid(&Who::Reviewer1);
        let outcome = self.stage.close(&tid);
        self.settle(&tid, outcome)?;
        self.stage
            .wait_unlisted(&[&tid], UNLIST_TIMEOUT)
            .map(|()| "closed and unlisted".to_string())
    }

    fn open_reviewer2(&mut self) -> StepOutcome {
        let tid = self.open(AgentKind::Reviewer)?;
        self.reviewer2 = Some(tid.clone());
        // Listed open first, so the caller still closes it.
        if Some(&tid) == self.reviewer1.as_ref() {
            return Err(format!(
                "reviewer 2 got the same terminal ID as reviewer 1: {tid}"
            ));
        }
        Ok(tid)
    }

    /// Reviewer 2, then the worker; both are attempted even when the first fails.
    fn close_all(&mut self) -> StepOutcome {
        let reviewer2 = self.tid(&Who::Reviewer2);
        let worker = self.tid(&Who::Worker);
        let outcome = self.stage.close(&reviewer2);
        let first = self.settle(&reviewer2, outcome);
        let outcome = self.stage.close(&worker);
        let second = self.settle(&worker, outcome);
        match (first, second) {
            (Ok(()), Ok(())) => self
                .stage
                .wait_unlisted(&[&reviewer2, &worker], UNLIST_TIMEOUT)
                .map(|()| "closed and unlisted".to_string()),
            (first, second) => {
                let mut why = Vec::new();
                if let Err(e) = first {
                    why.push(format!("reviewer 2: {e}"));
                }
                if let Err(e) = second {
                    why.push(format!("worker: {e}"));
                }
                Err(why.join("; "))
            }
        }
    }

    /// Passes only when the terminal is already gone.
    fn close_again(&mut self) -> StepOutcome {
        let tid = self.tid(&Who::Reviewer1);
        match self.stage.close(&tid) {
            CloseOutcome::AlreadyGone => Ok("terminal not found, as expected".to_string()),
            CloseOutcome::Closed => Err("closed again; expected terminal not found".to_string()),
            CloseOutcome::Failed(e) => Err(format!("expected terminal not found, got: {e}")),
        }
    }
}

#[cfg(test)]
mod tests;
