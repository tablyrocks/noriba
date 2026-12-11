//! `noriba-cli demo`: the SDD terminal-flow rehearsal (#370).
//!
//! Child modules: `agent` (the fake worker / reviewer: the pure decision for a
//! delivered message and the loop around it), `show` (colours, the spinner and
//! step lines), `message` (the `demo:` request line, the status lines and the
//! helpers that read a delivered message), `cli_ops` (terminal and messaging
//! calls run as child `noriba-cli` processes behind a `CliRunner` seam), `clock`
//! (the shared source of "now"), `scenario` (the 12 steps as a state machine
//! over a `Stage` seam), `tid` (the one terminal ID rule), `paste_reader` (the
//! state machine that turns the bytes a terminal program reads into delivered
//! messages), `raw_input` (raw console mode with bracketed paste on) and
//! `inbox` (the reader thread).
//! `run` dispatches the parsed demo commands: `demo agent` is wired here,
//! `demo controller` and `demo sdd` are stubs until Tasks 11 and 13.

pub(crate) mod agent;
pub(crate) mod cli_ops;
pub(crate) mod clock;
pub(crate) mod inbox;
pub(crate) mod message;
pub(crate) mod paste_reader;
pub(crate) mod raw_input;
// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
pub(crate) mod report;
// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
pub(crate) mod scenario;
pub(crate) mod show;
#[cfg(test)]
pub(crate) mod test_support;
pub(crate) mod tid;

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use crate::args::{AgentKind, Cli};
use agent::{AgentConfig, run_agent};
use cli_ops::ProcessRunner;
use inbox::spawn_inbox;
use raw_input::enter_raw_input;

/// How long a fake agent waits for a request before it gives up.
const AGENT_IDLE_LIMIT: Duration = Duration::from_secs(120);

/// Run one of the rehearsal commands. `demo agent` runs the fake agent; until
/// Tasks 11 and 13 fill the others in, each prints that it is not implemented
/// and fails; none touches messaging or opens anything.
pub(crate) fn run(cli: Cli, _terminal: &str) -> ExitCode {
    let sub = match cli {
        Cli::DemoAgent {
            kind,
            run_dir,
            controller,
            check,
        } => return run_demo_agent(kind, &run_dir, controller, check),
        Cli::DemoSdd { .. } => "sdd",
        Cli::DemoController { .. } => "controller",
        _ => unreachable!("main dispatches only the demo commands here"),
    };
    eprintln!("noriba-cli demo {sub}: not implemented yet");
    ExitCode::from(1)
}

/// The agent's settings: `--check` turns the pacing off.
fn agent_config(kind: AgentKind, controller: String, check: bool) -> AgentConfig {
    AgentConfig {
        kind,
        controller,
        paced: !check,
        idle_limit: AGENT_IDLE_LIMIT,
    }
}

/// `demo agent`: raw input and one inbox for the whole process, replies through
/// child `noriba-cli msg send` calls, output on the process's own stdout (never
/// redirected, the Windows console input depends on it).
fn run_demo_agent(kind: AgentKind, run_dir: &Path, controller: String, check: bool) -> ExitCode {
    // `run_dir` is only checked for now: the controller writes there from
    // Task 11 and the agent has nothing to read or write in it yet.
    if !run_dir.is_dir() {
        eprintln!(
            "noriba-cli: demo agent: --run-dir is not an existing directory: {}",
            run_dir.display()
        );
        return ExitCode::from(2);
    }
    let runner = match ProcessRunner::current() {
        Ok(runner) => runner,
        Err(e) => {
            eprintln!("noriba-cli: demo agent: cannot find its own executable: {e}");
            return ExitCode::from(1);
        }
    };
    // Held until this function returns: its drop restores the console.
    let _raw = match enter_raw_input() {
        Ok(guard) => guard,
        Err(e) => {
            eprintln!("noriba-cli: demo agent needs a console on stdin: {e}");
            return ExitCode::from(1);
        }
    };
    let cfg = agent_config(kind, controller, check);
    // An unlocked handle: the guard's drop writes to stdout too.
    run_agent(cfg, spawn_inbox(), &runner, &mut std::io::stdout())
}

#[cfg(test)]
mod tests;
