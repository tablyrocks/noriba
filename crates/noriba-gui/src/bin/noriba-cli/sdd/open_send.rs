//! `sdd open` and `sdd send`: start a worker's tab, hand it a message and
//! note where its handoff file stood (#382).
//!
//! Nothing here resends: a `msg send` that failed or is uncertain is reported
//! once and left to the controller, who may already have a message in the
//! tab. Message bodies are never put in an error text or a label.

use std::ffi::OsString;
use std::io;
use std::path::Path;

use crate::args::SddState;
use crate::demo::cli_ops::{
    CliRunner, CloseOutcome, OpenSpec, close_terminal, open_terminal, send_coded,
};
use crate::sdd::handoff::record_baseline;
use crate::sdd::progress;
use crate::sdd::state::SddDir;

/// The exit code of `msg send` for a delivery that may or may not have arrived.
const UNCERTAIN: i32 = 3;

/// What a command prints and exits with.
pub(super) struct Out {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

impl Out {
    fn failed(code: u8, why: impl std::fmt::Display) -> Out {
        Out {
            code,
            stdout: String::new(),
            stderr: format!("{why}\n"),
        }
    }
}

/// The options of one `sdd open`, paths already resolved.
pub(super) struct OpenReq<'a> {
    pub role: &'a str,
    pub desc: Option<&'a str>,
    pub item: Option<usize>,
    pub stage: Option<&'a str>,
    pub handoff: Option<&'a Path>,
    pub fresh: bool,
    pub launch: &'a [String],
}

/// Move an existing `file` to the first free `<file>.<n>` (n = 1, 2, ...), so
/// a new reviewer cannot write into the findings of an earlier round.
fn set_aside(file: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(file).is_err() {
        return Ok(());
    }
    let numbered = |n: u32| {
        let mut name = OsString::from(file.as_os_str());
        name.push(format!(".{n}"));
        std::path::PathBuf::from(name)
    };
    let free = (1..)
        .map(numbered)
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .expect("an unused number exists");
    std::fs::rename(file, free)
}

/// `sdd open`: steps 2 to 7 of the command; the usage checks were made by the
/// caller, before anything ran.
pub(super) fn open(r: &dyn CliRunner, dir: &SddDir, req: &OpenReq, message: &str) -> Out {
    if let Some(handoff) = req.handoff {
        if req.fresh
            && let Err(e) = set_aside(handoff)
        {
            return Out::failed(
                1,
                format!(
                    "noriba-cli: sdd open: cannot move {} aside: {e}",
                    handoff.display()
                ),
            );
        }
        if let Err(e) = record_baseline(dir, handoff) {
            return Out::failed(
                1,
                format!("noriba-cli: sdd open: cannot record the handoff baseline: {e}"),
            );
        }
    }
    let spec = OpenSpec {
        role: req.role.to_string(),
        background: true,
        command: req.launch.to_vec(),
        close_on_exit: false,
        shell: None,
        desc: req.desc.map(str::to_string),
    };
    let tid = match open_terminal(r, &spec) {
        Ok(tid) => tid,
        Err(e) => {
            return Out::failed(1, format!("noriba-cli: sdd open: cannot open the tab: {e}"));
        }
    };
    let tid_line = format!("{tid}\n");
    if let Err(e) = dir.register(&tid, req.role) {
        // No message has gone out yet, so the tab is closed again: exit 1 then
        // means "no tab, nothing registered", as for a failed open.
        return match close_terminal(r, &tid) {
            CloseOutcome::Closed | CloseOutcome::AlreadyGone => Out::failed(
                1,
                format!(
                    "noriba-cli: sdd open: cannot register the new tab: {e}; the tab was closed again"
                ),
            ),
            CloseOutcome::Failed(why) => Out {
                code: 1,
                stdout: tid_line,
                stderr: format!(
                    "noriba-cli: sdd open: opened {tid} but cannot register it: {e}; closing it failed ({why}); close it with `noriba-cli terminal close {tid}`\n"
                ),
            },
        };
    }
    if let Err(f) = send_coded(r, &tid, message) {
        let state = if f.code == UNCERTAIN {
            "delivery is uncertain: the message may or may not have arrived"
        } else {
            "the message was not sent"
        };
        return Out {
            code: 5,
            stdout: tid_line,
            stderr: format!(
                "noriba-cli: sdd open: opened {tid}, registered; {state} ({}); nothing is resent\n",
                f.text
            ),
        };
    }
    let mut stderr = String::new();
    if let (Some(n), Some(stage)) = (req.item, req.stage) {
        let (code, text) =
            progress::progress(r, dir, n, &SddState::Work(stage.to_string()), None, None);
        // The tab is open and the message is out; a row that did not change
        // is told, not made the result of the command.
        stderr = text;
        if code != 0 && stderr.is_empty() {
            stderr = format!("noriba-cli: sdd open: progress row {n} was not updated\n");
        }
    }
    Out {
        code: 0,
        stdout: tid_line,
        stderr,
    }
}

/// `sdd send`: re-record the handoff baseline, then send once. Exit 0, 1 for
/// a failure, 3 for an uncertain delivery.
pub(super) fn send(
    r: &dyn CliRunner,
    dir: &SddDir,
    tid: &str,
    handoff: Option<&Path>,
    message: &str,
) -> Out {
    if let Some(handoff) = handoff
        && let Err(e) = record_baseline(dir, handoff)
    {
        return Out::failed(
            1,
            format!(
                "noriba-cli: sdd send: cannot record the handoff baseline: {e}; nothing was sent"
            ),
        );
    }
    match send_coded(r, tid, message) {
        Ok(()) => Out {
            code: 0,
            stdout: String::new(),
            stderr: String::new(),
        },
        Err(f) if f.code == UNCERTAIN => Out::failed(
            3,
            format!(
                "noriba-cli: sdd send: delivery is uncertain: the message may or may not have arrived ({}); nothing is resent",
                f.text
            ),
        ),
        Err(f) => Out::failed(
            1,
            format!(
                "noriba-cli: sdd send: the message was not sent ({})",
                f.text
            ),
        ),
    }
}

#[cfg(test)]
#[path = "open_send_tests.rs"]
mod tests;
