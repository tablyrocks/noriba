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
//! messages), `raw_input` (raw console mode with bracketed paste on),
//! `inbox` (the reader thread), `report` (the result of a run: `result.json`
//! and the summary), `run_dir` (the directory a run writes into),
//! `controller` (the `Stage` over real terminals and the cleanup around it) and
//! `present` (the sidebar list and the viewer page of the demo mode).
//! `entry` (`demo sdd`: the command the user runs, which opens the controller
//! and watches the run directory) and `interrupt` (the Ctrl+C handler of the
//! entry).
//! `run` dispatches the parsed demo commands: `demo sdd`, `demo controller`
//! and `demo agent` are wired here.
//!
//! The tab commands (`demo controller`, `demo agent`) end the process with exit
//! 0 whenever they finish on their own, whatever the outcome (`exit_for_tab`):
//! noriba closes a `--close-on-exit` tab only on exit 0 (#213), and a failed
//! tab would stay Dead in `msg list`. `run_controller` / `run_agent` keep
//! returning their internal codes, printed at the boundary. The one exception
//! is a usage error (exit 2) from a launch the entry never makes.

pub(crate) mod agent;
pub(crate) mod cli_ops;
pub(crate) mod clock;
pub(crate) mod controller;
pub(crate) mod entry;
pub(crate) mod inbox;
pub(crate) mod interrupt;
pub(crate) mod message;
pub(crate) mod origin;
pub(crate) mod paste_reader;
pub(crate) mod present;
pub(crate) mod raw_input;
pub(crate) mod report;
pub(crate) mod run_dir;
pub(crate) mod scenario;
pub(crate) mod show;
#[cfg(test)]
pub(crate) mod test_support;
pub(crate) mod tid;

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use crate::args::{AgentKind, Cli};
use agent::{AgentConfig, run_agent};
use cli_ops::ProcessRunner;
use controller::{ControllerConfig, run_controller};
use entry::{EntryConfig, run_entry};
use inbox::spawn_inbox;
use interrupt::install_interrupt_flag;
use origin::watch_process;
use raw_input::enter_raw_input;
use run_dir::RunDir;
use tid::normalise_tid;

/// How long a fake agent waits for a request before it gives up.
const AGENT_IDLE_LIMIT: Duration = Duration::from_secs(120);

/// Run one of the rehearsal commands. `demo sdd` is the entry the user runs,
/// `demo agent` runs the fake agent and `demo controller` the scenario.
/// `terminal` is the caller's `NORIBA_TERMINAL_ID`.
pub(crate) fn run(cli: Cli, terminal: &str) -> ExitCode {
    match cli {
        Cli::DemoSdd {
            check,
            json,
            timeout_secs,
        } => run_demo_sdd(check, json, timeout_secs, terminal),
        Cli::DemoAgent {
            kind,
            run_dir,
            controller,
            check,
        } => run_demo_agent(kind, &run_dir, controller, check),
        Cli::DemoController {
            run_dir,
            origin,
            origin_pid,
            check,
        } => run_demo_controller(&run_dir, origin, origin_pid, check, terminal),
        _ => unreachable!("main dispatches only the demo commands here"),
    }
}

/// The entry's settings.
fn entry_config(
    check: bool,
    json: bool,
    timeout_secs: u64,
    origin: String,
    exe: std::path::PathBuf,
    base: std::path::PathBuf,
) -> EntryConfig {
    EntryConfig {
        exe,
        origin,
        check,
        json,
        timeout: Duration::from_secs(timeout_secs),
        base,
    }
}

/// `demo sdd`: the entry, on the process's own streams. The origin the
/// controller is told is the caller's terminal, so it must be a terminal ID
/// (exit 2 otherwise); the rest of the checks are `run_entry`'s.
fn run_demo_sdd(check: bool, json: bool, timeout_secs: u64, terminal: &str) -> ExitCode {
    let Some(origin) = normalise_tid(terminal) else {
        eprintln!("noriba-cli: demo sdd: NORIBA_TERMINAL_ID is not a terminal ID");
        return ExitCode::from(2);
    };
    let (runner, exe) = match (ProcessRunner::current(), std::env::current_exe()) {
        (Ok(runner), Ok(exe)) => (runner, exe),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("noriba-cli: demo sdd: cannot find its own executable: {e}");
            return ExitCode::from(1);
        }
    };
    let cfg = entry_config(check, json, timeout_secs, origin, exe, std::env::temp_dir());
    run_entry(
        &cfg,
        &runner,
        install_interrupt_flag(),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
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

/// How a tab command (`demo controller`, `demo agent`) ended.
enum TabEnd {
    /// A launch the entry command never makes (a bad `--run-dir` or terminal
    /// ID): a usage error, exit 2, already printed. Only such a hand-made
    /// launch can hit it, so no tab of the rehearsal is left behind by it.
    Usage,
    /// The command ran (or could not start) and has this internal outcome
    /// code: 0 passed, 1 failed or could not start, 130 Ctrl+C.
    Done(u8),
}

/// The process exit code of a tab command that finished on its own, whatever
/// its outcome. noriba closes a `--close-on-exit` tab only when the program
/// exits 0 (#213); a non-zero exit leaves a Dead tab that stays in `msg list`,
/// so a failed run, a lost entry, an agent that gave up or Ctrl+C would leave
/// tabs behind (and the entry's wait for the controller to leave would never
/// end in demo mode). The outcome lives in `result.json`, `controller.log` and
/// on the screen; the internal code is printed by `tab_end`.
fn exit_for_tab(_code: u8) -> ExitCode {
    ExitCode::SUCCESS
}

/// The process boundary of a tab command: prints the internal code and maps it.
fn tab_end(who: &str, end: TabEnd) -> ExitCode {
    match end {
        TabEnd::Usage => ExitCode::from(2),
        TabEnd::Done(code) => {
            // Not written to `controller.log`: `result.json` is the last write of a run.
            let _ = writeln!(
                std::io::stdout(),
                "noriba-cli: {who}: finished with code {code}; exiting 0 so noriba closes this tab"
            );
            exit_for_tab(code)
        }
    }
}

/// `demo agent`: raw input and one inbox for the whole process, replies through
/// child `noriba-cli msg send` calls, output on the process's own stdout (never
/// redirected, the Windows console input depends on it).
fn run_demo_agent(kind: AgentKind, run_dir: &Path, controller: String, check: bool) -> ExitCode {
    tab_end("demo agent", agent_end(kind, run_dir, controller, check))
}

fn agent_end(kind: AgentKind, run_dir: &Path, controller: String, check: bool) -> TabEnd {
    // `run_dir` is only checked: the controller writes there and the agent has
    // nothing to read or write in it.
    if !run_dir.is_dir() {
        eprintln!(
            "noriba-cli: demo agent: --run-dir is not an existing directory: {}",
            run_dir.display()
        );
        return TabEnd::Usage;
    }
    let runner = match ProcessRunner::current() {
        Ok(runner) => runner,
        Err(e) => {
            eprintln!("noriba-cli: demo agent: cannot find its own executable: {e}");
            return TabEnd::Done(1);
        }
    };
    // Held until this function returns: its drop restores the console.
    let _raw = match enter_raw_input() {
        Ok(guard) => guard,
        Err(e) => {
            eprintln!("noriba-cli: demo agent needs a console on stdin: {e}");
            return TabEnd::Done(1);
        }
    };
    let cfg = agent_config(kind, controller, check);
    // An unlocked handle: the guard's drop writes to stdout too.
    TabEnd::Done(run_agent(
        cfg,
        spawn_inbox(),
        &runner,
        &mut std::io::stdout(),
    ))
}

/// `demo controller`: opens the run directory the entry command made (a usage
/// error, exit 2, when it is not one), then runs the scenario with raw input and one inbox
/// for the whole process, on the process's own stdout.
fn run_demo_controller(
    run_dir: &Path,
    origin: String,
    origin_pid: u32,
    check: bool,
    terminal: &str,
) -> ExitCode {
    tab_end(
        "demo controller",
        controller_end(run_dir, origin, origin_pid, check, terminal),
    )
}

fn controller_end(
    run_dir: &Path,
    origin: String,
    origin_pid: u32,
    check: bool,
    terminal: &str,
) -> TabEnd {
    let dir = match RunDir::open_existing(run_dir) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("noriba-cli: demo controller: --run-dir: {e}");
            return TabEnd::Usage;
        }
    };
    let Some(own_tid) = normalise_tid(terminal) else {
        eprintln!("noriba-cli: demo controller: NORIBA_TERMINAL_ID is not a terminal ID");
        return TabEnd::Usage;
    };
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            eprintln!("noriba-cli: demo controller: cannot find its own executable: {e}");
            return TabEnd::Done(1);
        }
    };
    // The entry command, watched for the whole run. One that cannot be
    // watched is already gone (or was never there): no tab is open yet, so
    // there is nothing to clean up.
    let watch = match watch_process(origin_pid) {
        Ok(watch) => watch,
        Err(e) => {
            let _ = dir.log(&format!("cannot watch the demo sdd command: {e}"));
            eprintln!(
                "noriba-cli: demo controller: the demo sdd command that started this run is gone ({e})"
            );
            return TabEnd::Done(1);
        }
    };
    // Held until this function returns: its drop restores the console.
    let _raw = match enter_raw_input() {
        Ok(guard) => guard,
        Err(e) => {
            eprintln!("noriba-cli: demo controller needs a console on stdin: {e}");
            return TabEnd::Done(1);
        }
    };
    let runner = ProcessRunner::with_exe(exe.clone());
    let cfg = ControllerConfig {
        exe,
        own_tid,
        origin,
        check,
    };
    // An unlocked handle: the guard's drop writes to stdout too.
    TabEnd::Done(run_controller(
        dir,
        &cfg,
        &runner,
        spawn_inbox(),
        &mut std::io::stdout(),
        &*watch,
    ))
}

#[cfg(test)]
mod tests;
