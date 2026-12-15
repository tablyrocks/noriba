//! `sdd close`: close the tabs `sdd open` registered (#382).
//!
//! The lock of the folder is never held while a `terminal close` child runs
//! (a close can take seconds and other sdd commands wait on the lock): the
//! registry is read, the tabs are closed, and each closed one is then
//! removed from the registry under the lock.

use super::open_send::Out;
use super::state::SddDir;
use crate::args::SddCloseTarget;
use crate::demo::cli_ops::{CliRunner, CloseOutcome, close_terminal};

/// `sdd close`. A TID that is not in the registry is still closed (the
/// controller may have lost the line) and the exit status follows that close.
pub(super) fn close(r: &dyn CliRunner, dir: &SddDir, target: &SddCloseTarget) -> Out {
    let entries = match dir.registered() {
        Ok(e) => e,
        Err(e) => {
            return Out {
                code: 1,
                stdout: String::new(),
                stderr: format!("noriba-cli: sdd close: cannot read the registry: {e}\n"),
            };
        }
    };
    let todo: Vec<(String, String)> = match target {
        SddCloseTarget::All => entries,
        SddCloseTarget::Tid(tid) => {
            let role = entries
                .into_iter()
                .find(|(t, _)| t == tid)
                .map_or_else(|| "unregistered".to_string(), |(_, role)| role);
            vec![(tid.clone(), role)]
        }
    };
    let mut out = Out {
        code: 0,
        stdout: String::new(),
        stderr: String::new(),
    };
    for (tid, role) in todo {
        match close_terminal(r, &tid) {
            CloseOutcome::Closed | CloseOutcome::AlreadyGone => {
                out.stdout.push_str(&format!("closed: {tid} ({role})\n"));
                if let Err(e) = dir.unregister(&tid) {
                    out.code = 1;
                    out.stderr.push_str(&format!(
                        "noriba-cli: sdd close: closed {tid} but cannot update the registry: {e}\n"
                    ));
                }
            }
            CloseOutcome::Failed(e) => {
                out.code = 1;
                out.stderr
                    .push_str(&format!("close failed: {tid} ({role}): {e}\n"));
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "close_tests.rs"]
mod tests;
