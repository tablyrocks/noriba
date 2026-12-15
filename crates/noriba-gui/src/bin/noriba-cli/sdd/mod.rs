//! `noriba-cli sdd`: helpers for the SDD skill (#382).
//!
//! Every command drives noriba through child `noriba-cli` processes, reusing
//! the `demo` module's `CliRunner` seam; nothing is sent over IPC from here.
//! Child modules: `hosts` (`sdd hosts`: the hosts this terminal can see).

mod hosts;

use std::process::ExitCode;

use crate::args::Cli;
use crate::demo::cli_ops::ProcessRunner;

/// Run one `sdd` command. `terminal` is the caller's `NORIBA_TERMINAL_ID`.
pub(crate) fn run(cli: Cli, terminal: &str) -> ExitCode {
    let runner = match ProcessRunner::current() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("noriba-cli: sdd: cannot find its own executable: {e}");
            return ExitCode::from(1);
        }
    };
    match cli {
        Cli::SddHosts => hosts::run(&runner, terminal),
        _ => unreachable!("main dispatches only the sdd commands here"),
    }
}
