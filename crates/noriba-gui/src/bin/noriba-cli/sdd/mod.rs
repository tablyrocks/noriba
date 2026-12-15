//! `noriba-cli sdd`: helpers for the SDD skill (#382).
//!
//! Every command drives noriba through child `noriba-cli` processes, reusing
//! the `demo` module's `CliRunner` seam; nothing is sent over IPC from here.
//! Child modules: `hosts` (`sdd hosts`: the hosts this terminal can see),
//! `progress` (`sdd plan` / `sdd progress`: the sidebar progress list) and
//! `state` (the `--dir` scratch folder those commands keep their files in).

mod hosts;
mod progress;
mod state;

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use crate::args::Cli;
use crate::demo::cli_ops::ProcessRunner;
use crate::paths::resolve_path;
use crate::stdin_message::{StdinError, read_all_strict};
use state::SddDir;

/// `--dir` as the caller meant it (a WSL shim passes a Linux path), opened.
fn open_dir(sub: &str, dir: &Path) -> Result<SddDir, ExitCode> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let distro = std::env::var("WSL_DISTRO_NAME").ok();
    let path = resolve_path(&OsString::from(dir), &cwd, distro.as_deref());
    SddDir::open(&path).map_err(|e| {
        eprintln!(
            "noriba-cli: sdd {sub}: cannot use --dir {}: {e}",
            path.display()
        );
        ExitCode::from(2)
    })
}

/// The task labels `sdd plan` reads: stdin to its end, waiting a bounded time
/// for the first byte so a terminal left at the prompt is not a silent hang.
fn read_labels() -> Result<String, String> {
    match read_all_strict(std::io::stdin(), Some(crate::STDIN_FIRST_WAIT)) {
        Ok(raw) => String::from_utf8(raw)
            .map_err(|_| "noriba-cli: sdd plan: stdin is not valid UTF-8\n".to_string()),
        Err(StdinError::NoInput) => Err(format!(
            "noriba-cli: sdd plan: no task label arrived on stdin within {} s\n",
            crate::STDIN_FIRST_WAIT.as_secs()
        )),
        Err(StdinError::Failed(reason)) => Err(format!(
            "noriba-cli: sdd plan: cannot read stdin: {reason}\n"
        )),
    }
}

fn finish((code, stderr): progress::Report) -> ExitCode {
    eprint!("{stderr}");
    ExitCode::from(code)
}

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
        Cli::SddPlan { dir } => {
            let dir = match open_dir("plan", &dir) {
                Ok(d) => d,
                Err(code) => return code,
            };
            match read_labels() {
                Ok(text) => finish(progress::plan(&runner, &dir, &text)),
                Err(text) => {
                    eprint!("{text}");
                    ExitCode::from(2)
                }
            }
        }
        Cli::SddProgress {
            dir,
            n,
            state,
            url,
            reason,
        } => match open_dir("progress", &dir) {
            Ok(d) => finish(progress::progress(
                &runner,
                &d,
                n,
                &state,
                url.as_deref(),
                reason.as_deref(),
            )),
            Err(code) => code,
        },
        _ => unreachable!("main dispatches only the sdd commands here"),
    }
}
