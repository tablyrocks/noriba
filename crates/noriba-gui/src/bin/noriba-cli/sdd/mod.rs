//! `noriba-cli sdd`: helpers for the SDD skill (#382).
//!
//! Every command drives noriba through child `noriba-cli` processes, reusing
//! the `demo` module's `CliRunner` seam; nothing is sent over IPC from here.
//! Child modules: `hosts` (`sdd hosts`: the hosts this terminal can see),
//! `progress` (`sdd plan` / `sdd progress`: the sidebar progress list),
//! `handoff` (`handoffs.tsv`: where a handoff file stood at a send),
//! `open_send` (`sdd open` / `sdd send`), `close` (`sdd close`), `wait`
//! (`sdd wait`, the watchdog) and `state` (the `--dir` scratch folder those
//! commands keep their files in).

mod close;
mod handoff;
mod hosts;
mod open_send;
mod progress;
mod state;
mod wait;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::args::{Cli, SddMessage};
use crate::demo::cli_ops::ProcessRunner;
use crate::paths::resolve_path;
use crate::stdin_message::{StdinError, read_all_strict};
use state::SddDir;

/// A path argument as the caller meant it (a WSL shim passes a Linux path).
fn resolve(path: &Path) -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    let distro = std::env::var("WSL_DISTRO_NAME").ok();
    resolve_path(&OsString::from(path), &cwd, distro.as_deref())
}

/// `--dir` as the caller meant it, opened.
fn open_dir(sub: &str, dir: &Path) -> Result<SddDir, ExitCode> {
    let path = resolve(dir);
    SddDir::open(&path).map_err(|e| {
        eprintln!(
            "noriba-cli: sdd {sub}: cannot use --dir {}: {e}",
            path.display()
        );
        ExitCode::from(2)
    })
}

/// What a command reads from stdin (`what`: "task label", "message"): stdin to
/// its end, waiting a bounded time for the first byte so a terminal left at
/// the prompt is not a silent hang.
fn read_stdin(sub: &str, what: &str) -> Result<String, String> {
    match read_all_strict(std::io::stdin(), Some(crate::STDIN_FIRST_WAIT)) {
        Ok(raw) => String::from_utf8(raw)
            .map_err(|_| format!("noriba-cli: sdd {sub}: stdin is not valid UTF-8\n")),
        Err(StdinError::NoInput) => Err(format!(
            "noriba-cli: sdd {sub}: no {what} arrived on stdin within {} s\n",
            crate::STDIN_FIRST_WAIT.as_secs()
        )),
        Err(StdinError::Failed(reason)) => Err(format!(
            "noriba-cli: sdd {sub}: cannot read stdin: {reason}\n"
        )),
    }
}

/// The message of `sdd open` / `sdd send`, from its file or stdin; refused
/// (exit 2) when it cannot be read or is blank.
fn read_message(sub: &str, source: &SddMessage) -> Result<String, ExitCode> {
    let text = match source {
        SddMessage::Stdin => read_stdin(sub, "message"),
        SddMessage::File(f) => {
            let path = resolve(f);
            std::fs::read_to_string(&path).map_err(|e| {
                format!(
                    "noriba-cli: sdd {sub}: cannot read --message-file {}: {e}\n",
                    path.display()
                )
            })
        }
    }
    .and_then(|t| {
        if t.trim().is_empty() {
            Err(format!("noriba-cli: sdd {sub}: the message is empty\n"))
        } else {
            Ok(t)
        }
    });
    text.map_err(|why| {
        eprint!("{why}");
        ExitCode::from(2)
    })
}

fn print_out(o: open_send::Out) -> ExitCode {
    print!("{}", o.stdout);
    eprint!("{}", o.stderr);
    ExitCode::from(o.code)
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
            match read_stdin("plan", "task label") {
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
        Cli::SddOpen {
            dir,
            role,
            desc,
            item,
            stage,
            handoff,
            fresh,
            message,
            launch,
        } => {
            let dir = match open_dir("open", &dir) {
                Ok(d) => d,
                Err(code) => return code,
            };
            let message = match read_message("open", &message) {
                Ok(m) => m,
                Err(code) => return code,
            };
            let handoff = handoff.map(|h| resolve(&h));
            let req = open_send::OpenReq {
                role: &role,
                desc: desc.as_deref(),
                item,
                stage: stage.as_deref(),
                handoff: handoff.as_deref(),
                fresh,
                launch: &launch,
            };
            print_out(open_send::open(&runner, &dir, &req, &message))
        }
        Cli::SddSend {
            dir,
            tid,
            handoff,
            message,
        } => {
            let dir = match open_dir("send", &dir) {
                Ok(d) => d,
                Err(code) => return code,
            };
            let message = match read_message("send", &message) {
                Ok(m) => m,
                Err(code) => return code,
            };
            let handoff = handoff.map(|h| resolve(&h));
            print_out(open_send::send(
                &runner,
                &dir,
                &tid,
                handoff.as_deref(),
                &message,
            ))
        }
        Cli::SddClose { dir, target } => match open_dir("close", &dir) {
            Ok(d) => print_out(close::close(&runner, &d, &target)),
            Err(code) => code,
        },
        Cli::SddWait {
            dir,
            file,
            status,
            tid,
            idle,
            max_minutes,
        } => match open_dir("wait", &dir) {
            Ok(d) => {
                let file = resolve(&file);
                print_out(wait::wait_real(
                    &runner,
                    &wait::Req {
                        dir: &d,
                        file: &file,
                        status: &status,
                        tid: &tid,
                        idle,
                        max_minutes,
                    },
                ))
            }
            Err(code) => code,
        },
        _ => unreachable!("main dispatches only the sdd commands here"),
    }
}
