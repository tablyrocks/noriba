//! The fake agent of the rehearsal (#370): a scripted worker or reviewer that
//! answers the controller's requests with fixed Status lines.
//!
//! `AgentState::on_message` is the pure decision for one delivered message;
//! `run_agent` is the loop around it (inbox, controller watch, idle limit,
//! display). The agent only ever replies to the controller it was started
//! for, never executes received text and shows it only after
//! `display_safe` (spec section 4).

use std::io::Write;
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::cli_ops::{CliRunner, listed_ids, send};
use super::message::{
    DemoRequest, display_safe, parse_request, ready_status, review_status, split_delivery,
};
use super::paste_reader::InputEvent;
use super::show::{self, Style};
use super::tid::normalise_tid;
use crate::args::AgentKind;

/// How many `msg list` calls in a row may fail before the agent gives up.
const MAX_LIST_FAILURES: u32 = 3;

/// How many successful `msg list` calls in a row may lack the controller
/// before the agent decides it left: one gap in the peer table (a record
/// registered again after a network change) must not close the tab mid-run.
const MISSES_BEFORE_LEFT: u32 = 2;

/// Exit codes of the agent (the `demo agent` row of the usage table).
const EXIT_CONTROLLER_LEFT: u8 = 0;
const EXIT_GAVE_UP: u8 = 1;
const EXIT_INTERRUPTED: u8 = 130;

pub(crate) struct AgentConfig {
    pub kind: AgentKind,
    /// The only terminal the agent answers (hyphenated lowercase).
    pub controller: String,
    /// Shows the "thinking" spinner before a reply; off in `--check` and in tests.
    pub paced: bool,
    /// How long the agent waits for an accepted request before it gives up.
    pub idle_limit: Duration,
}

/// What to do with one delivered message.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AgentAction {
    Reply(String),
    Ignore(&'static str),
}

#[derive(Default)]
pub(crate) struct AgentState {
    /// Accepted worker requests so far.
    attempts: u32,
}

impl AgentState {
    /// Decides on `text`, one `InputEvent::Message`. A message is accepted
    /// only from the controller, with a `demo:` line of the kind this agent
    /// plays; only an accepted worker request counts as an attempt.
    pub(crate) fn on_message(&mut self, cfg: &AgentConfig, text: &str) -> AgentAction {
        let Some((header, body)) = split_delivery(text) else {
            return AgentAction::Ignore("no sender header");
        };
        // A missing id (`-`) or one that is no terminal ID is not the controller.
        let from = header.id.as_deref().and_then(normalise_tid);
        if from.as_deref() != Some(cfg.controller.as_str()) {
            return AgentAction::Ignore("not from the controller");
        }
        let Some(request) = parse_request(body) else {
            return AgentAction::Ignore("no demo line");
        };
        match (cfg.kind, request) {
            (AgentKind::Worker, DemoRequest::Task { task } | DemoRequest::Fix { task, .. }) => {
                self.attempts += 1;
                AgentAction::Reply(ready_status(&task, self.attempts))
            }
            (AgentKind::Worker, DemoRequest::Review { .. }) => {
                AgentAction::Ignore("not a worker request")
            }
            (AgentKind::Reviewer, DemoRequest::Review { task, round }) => {
                AgentAction::Reply(review_status(&task, round))
            }
            (AgentKind::Reviewer, _) => AgentAction::Ignore("not a reviewer request"),
        }
    }
}

/// The loop's source of "now", so tests need no real sleeps to age the idle
/// limit or the tick.
pub(crate) trait Clock {
    fn now(&self) -> Instant;
}

pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The time of the loop; tests shorten it and replace the clock.
pub(crate) struct Timing<'a> {
    /// How often the controller is looked for, and so the longest wait for an event.
    pub tick: Duration,
    /// How long the spinner shows before a paced reply.
    pub thinking: Duration,
    /// The time between two spinner frames.
    pub spinner_step: Duration,
    pub clock: &'a dyn Clock,
}

const TIMING: Timing<'static> = Timing {
    tick: Duration::from_secs(5),
    thinking: Duration::from_millis(1500),
    spinner_step: show::SPINNER_STEP,
    clock: &SystemClock,
};

fn tag(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Worker => "[demo-worker]",
        AgentKind::Reviewer => "[demo-reviewer]",
    }
}

/// Runs the agent until it exits: 0 when the controller left, 1 when it gave
/// up (idle limit, `msg list` failing repeatedly, input closed), 130 on Ctrl+C.
pub(crate) fn run_agent(
    cfg: AgentConfig,
    inbox: Receiver<InputEvent>,
    runner: &dyn CliRunner,
    out: &mut dyn Write,
) -> ExitCode {
    ExitCode::from(agent_loop(cfg, inbox, runner, out, TIMING))
}

/// `run_agent` with a clock of its own. The idle limit counts from the start
/// or from the last ACCEPTED request: an ignored message does not reset it, so
/// a flood of foreign messages cannot keep the agent alive.
pub(crate) fn agent_loop(
    cfg: AgentConfig,
    inbox: Receiver<InputEvent>,
    runner: &dyn CliRunner,
    out: &mut dyn Write,
    timing: Timing<'_>,
) -> u8 {
    debug_assert_eq!(
        normalise_tid(&cfg.controller).as_deref(),
        Some(cfg.controller.as_str()),
        "the controller ID must be in hyphenated lowercase"
    );
    let tag = tag(cfg.kind);
    show::line(
        out,
        Style::Plain,
        &format!("{tag} waiting for a message..."),
    );
    let mut state = AgentState::default();
    let clock = timing.clock;
    let since = |at: Instant| clock.now().saturating_duration_since(at);
    let mut last_accepted = clock.now();
    let mut last_check: Option<Instant> = None;
    let mut list_failures = 0u32;
    // Consecutive successful lists without the controller; a failed list neither
    // counts as a miss nor clears the count.
    let mut misses = 0u32;
    loop {
        if last_check.is_none_or(|at| since(at) >= timing.tick) {
            last_check = Some(clock.now());
            match listed_ids(runner) {
                Ok(ids) => {
                    list_failures = 0;
                    if ids.contains(&cfg.controller) {
                        misses = 0;
                    } else {
                        misses += 1;
                        if misses >= MISSES_BEFORE_LEFT {
                            show::line(
                                out,
                                Style::Dim,
                                &format!("{tag} the controller left; exiting"),
                            );
                            return EXIT_CONTROLLER_LEFT;
                        }
                        show::line(
                            out,
                            Style::Dim,
                            &format!(
                                "{tag} the controller is not listed ({misses}/{MISSES_BEFORE_LEFT})"
                            ),
                        );
                    }
                }
                Err(e) => {
                    // Treated as "still there" a few times: one slow noriba call is not a reason to quit.
                    list_failures += 1;
                    let why = display_safe(&e, 3, 200);
                    show::line(
                        out,
                        Style::Red,
                        &format!("msg list failed ({list_failures}/{MAX_LIST_FAILURES}): {why}"),
                    );
                    if list_failures >= MAX_LIST_FAILURES {
                        return EXIT_GAVE_UP;
                    }
                }
            }
        }
        let idle = since(last_accepted);
        if idle >= cfg.idle_limit {
            let secs = cfg.idle_limit.as_secs_f32();
            show::line(
                out,
                Style::Red,
                &format!("{tag} idle for {secs:.0} s with no request; exiting"),
            );
            return EXIT_GAVE_UP;
        }
        let until_check = timing
            .tick
            .saturating_sub(last_check.map_or(Duration::ZERO, since));
        let wait = until_check.min(cfg.idle_limit - idle);
        match inbox.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                show::line(out, Style::Red, &format!("{tag} the input closed; exiting"));
                return EXIT_GAVE_UP;
            }
            Ok(InputEvent::Interrupt) => {
                show::line(out, Style::Dim, &format!("{tag} interrupted"));
                return EXIT_INTERRUPTED;
            }
            Ok(InputEvent::Oversized) => {
                show::line(
                    out,
                    Style::Yellow,
                    "a message over the size limit was dropped",
                );
            }
            Ok(InputEvent::Message(text)) => {
                show::line(out, Style::Cyan, &display_safe(&text, 20, 200));
                match state.on_message(&cfg, &text) {
                    AgentAction::Ignore(reason) => show_ignored(out, reason, &text),
                    AgentAction::Reply(status) => {
                        last_accepted = clock.now();
                        reply(&cfg, runner, out, &timing, &status);
                    }
                }
            }
        }
    }
}

/// One dim line; for a foreign sender it also names the sender.
fn show_ignored(out: &mut dyn Write, reason: &str, text: &str) {
    let line = match split_delivery(text) {
        Some((header, _)) if reason == "not from the controller" => {
            let id = header.id.as_deref().unwrap_or("-");
            format!("ignored: {reason} ({})", display_safe(id, 1, 64))
        }
        _ => format!("ignored: {reason}"),
    };
    show::line(out, Style::Dim, &line);
}

/// Sends `status` to the controller once; a failure is shown and never retried.
fn reply(
    cfg: &AgentConfig,
    runner: &dyn CliRunner,
    out: &mut dyn Write,
    timing: &Timing<'_>,
    status: &str,
) {
    if cfg.paced {
        show::thinking(out, timing.thinking, timing.spinner_step);
    }
    let shown = display_safe(status, 1, 200);
    match send(runner, &cfg.controller, status) {
        Ok(()) => show::line(out, Style::Green, &format!("replied: {shown}")),
        Err(e) => show::line(
            out,
            Style::Red,
            &format!("reply failed: {}", display_safe(&e, 3, 200)),
        ),
    }
}

#[cfg(test)]
mod tests;
