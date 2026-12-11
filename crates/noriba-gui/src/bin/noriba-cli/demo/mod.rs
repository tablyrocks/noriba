//! `noriba-cli demo`: the SDD terminal-flow rehearsal (#370).
//!
//! Child modules: `message` (the `demo:` request line, the status lines and
//! the helpers that read a delivered message), `paste_reader` (the state
//! machine that turns the bytes a terminal program reads into delivered
//! messages), `raw_input` (raw console mode with bracketed paste on), `inbox`
//! (the reader thread) and `probe` (a temporary receive-only loop, removed in
//! Task 8). `run` dispatches the parsed demo commands (stubs until Tasks 8,
//! 11 and 13).
//!
//! Until Task 8 wires the real command, only debug builds (and tests) use the
//! reader, so release builds leave these modules out instead of carrying
//! dead code.

// Nothing outside the tests uses `cli_ops` until Task 8 wires the real
// command, so it is compiled for tests only (no `#[allow]`).
#[cfg(test)]
pub(crate) mod agent;
#[cfg(test)]
pub(crate) mod cli_ops;
#[cfg(any(test, debug_assertions))]
pub(crate) mod inbox;
// Nothing outside the tests uses `message` until Task 8, not even the debug
// probe, so it is compiled for tests only (no `#[allow]`).
#[cfg(test)]
pub(crate) mod message;
#[cfg(any(test, debug_assertions))]
pub(crate) mod paste_reader;
#[cfg(debug_assertions)]
pub(crate) mod probe;
#[cfg(debug_assertions)]
pub(crate) mod raw_input;
#[cfg(test)]
pub(crate) mod show;
#[cfg(test)]
pub(crate) mod test_support;
pub(crate) mod tid;

use std::process::ExitCode;

use crate::args::Cli;

/// Run one of the rehearsal commands. Until Tasks 8, 11 and 13 fill them in,
/// each prints that it is not implemented and fails; none touches messaging
/// or opens anything.
pub(crate) fn run(cli: Cli, _terminal: &str) -> ExitCode {
    let sub = match cli {
        Cli::DemoSdd { .. } => "sdd",
        Cli::DemoController { .. } => "controller",
        Cli::DemoAgent { .. } => "agent",
        _ => unreachable!("main dispatches only the demo commands here"),
    };
    eprintln!("noriba-cli demo {sub}: not implemented yet");
    ExitCode::from(1)
}
