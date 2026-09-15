//! Pure logic behind `App::sync_terminal_cwds` (the `noriba` bin crate's
//! per-frame mirror of `Session::observed_cwd` into `TerminalSpec.cwd`).
//!
//! Split out into the lib crate — rather than living as a private method on
//! `App` — so it can be exercised from `crates/noriba-gui/tests/*.rs`: `App`
//! itself needs a live HWND and Direct2D device and cannot be constructed in
//! an integration test, but this function only touches `Session` and
//! `Project`, both of which are plain, OS-independent lib types.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::session::Session;
use crate::state::ids::TerminalId;
use crate::state::project::Project;

/// Mirror each session's `observed_cwd()` into the matching `TerminalSpec`.
/// Returns `true` if any `TerminalSpec.cwd` changed, so the caller can
/// decide whether to mark the workspace dirty.
pub fn sync_terminal_cwds(
    sessions: &HashMap<TerminalId, Session>,
    projects: &mut [Project],
) -> bool {
    let updates: Vec<(TerminalId, PathBuf)> = sessions
        .iter()
        .filter_map(|(tid, session)| {
            session
                .observed_cwd()
                .filter(|s| !s.is_empty())
                .map(|s| (*tid, PathBuf::from(s)))
        })
        .collect();
    let mut changed = false;
    for (tid, cwd) in updates {
        for project in projects.iter_mut() {
            if let Some(spec) = project.terminals.iter_mut().find(|s| s.id == tid) {
                let new_cwd = Some(cwd);
                if spec.cwd != new_cwd {
                    spec.cwd = new_cwd;
                    changed = true;
                }
                break;
            }
        }
    }
    changed
}
