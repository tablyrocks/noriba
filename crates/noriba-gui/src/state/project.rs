use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::cwd_sync::{display_dir_name, is_pathlike_title};
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::shell_choice::{ShellChoice, shell_display_name};

pub const DEFAULT_PROJECT_NAME: &str = "General";

// Constructed by later P3 tasks (AppState seeding, project CRUD).
#[allow(dead_code)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub is_default: bool,
    /// v0.5.4: optional passcode for cross-machine terminal messaging.
    pub passcode: Option<String>,
    /// #139: `Some` while the user has hidden the preview carousel; it holds
    /// the row set at hide time, so a different set (a row added, closed or
    /// swapped) shows the carousel again.
    pub previews_hidden: Option<HiddenRows>,
    pub terminals: Vec<TerminalSpec>,
}

/// #139: the set of terminal rows that were on screen when the previews were
/// hidden. Order does not matter, only which terminals the project has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiddenRows(BTreeSet<TerminalId>);

impl HiddenRows {
    pub fn of(rows: &[TerminalId]) -> Self {
        Self(rows.iter().copied().collect())
    }
}

/// Lifecycle of a terminal's shell. `Dead` keeps the scrollback and offers
/// Reconnect (v0.4.2). Not `Copy` since v0.5.0-mac.5a (`signal` is a
/// `String`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum TerminalStatus {
    #[default]
    Alive,
    Dead {
        exit_code: Option<u32>,
        /// Signal name when the shell was killed by a signal (unix
        /// `strsignal` text, e.g. `"Segmentation fault: 11"`); always
        /// `None` on Windows.
        signal: Option<String>,
    },
}

#[allow(dead_code)]
pub struct TerminalSpec {
    pub id: TerminalId,
    pub shell: ShellChoice,
    pub name: String,
    pub cwd: Option<PathBuf>,
    /// Home directory announced by the shell (OSC 133 P, issue #93); not persisted.
    pub home: Option<PathBuf>,
    pub status: TerminalStatus,
    /// Issue #65: persisted messaging join state across restarts.
    pub messaging: Option<noriba_config::workspace::PersistedMessagingJoin>,
}

impl TerminalSpec {
    /// Construct a fresh `TerminalSpec` at spawn time, planting
    /// `PtySpec.cwd` into `spec.cwd` and pre-computing `spec.name` via
    /// `display_dir_name(cwd)` or `shell_display_name(&shell)` so the
    /// UI never renders an empty name between spawn and the first
    /// `OSC 7` arrival (spec §5.3, §5.5).
    pub fn plant(shell: ShellChoice, pty_cwd: Option<PathBuf>) -> Self {
        Self::plant_with_id(TerminalId::new(), shell, pty_cwd)
    }

    /// `plant` for a caller that needed the id before the launch spec (the
    /// shell's environment carries it, v0.5.0).
    pub fn plant_with_id(id: TerminalId, shell: ShellChoice, pty_cwd: Option<PathBuf>) -> Self {
        let name = match pty_cwd.as_deref() {
            Some(p) => display_dir_name(p),
            None => shell_display_name(&shell),
        };
        Self {
            id,
            shell,
            name,
            cwd: pty_cwd,
            home: None,
            status: TerminalStatus::Alive,
            messaging: None,
        }
    }

    /// Robust display name for this terminal, guaranteed non-empty:
    ///
    /// 1. `self.name` if non-empty and NOT a path-like string (e.g. `pwsh.exe`).
    /// 2. Otherwise `display_dir_name(&cwd)` when `self.cwd` is `Some`.
    /// 3. Otherwise `shell_display_name(&self.shell)`.
    ///
    /// This centralizes the resolution rule so `TerminalSpec.name` being
    /// empty or holding a legacy path-like executable name (e.g. after
    /// restoring a legacy v0.4.2 workspace.toml entry) does not leak into
    /// the UI. All name-display consumers should route through this helper
    /// rather than reading `spec.name` directly when they require a
    /// non-empty string.
    pub fn display_name(&self) -> String {
        let trimmed = self.name.trim();
        if !trimmed.is_empty() && !is_pathlike_title(trimmed) {
            return self.name.clone();
        }
        if let Some(ref cwd) = self.cwd {
            let derived = display_dir_name(cwd);
            if !derived.is_empty() {
                return derived;
            }
        }
        shell_display_name(&self.shell)
    }
}

impl Project {
    #[allow(dead_code)]
    pub fn default_seed() -> Self {
        Self {
            id: ProjectId::new(),
            name: DEFAULT_PROJECT_NAME.into(),
            is_default: true,
            passcode: None,
            previews_hidden: None,
            terminals: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_seed_uses_general_and_marks_default() {
        let project = Project::default_seed();
        assert_eq!(project.name, DEFAULT_PROJECT_NAME);
        assert!(project.is_default);
    }

    #[test]
    fn default_seed_starts_with_no_terminals() {
        let project = Project::default_seed();
        assert!(project.terminals.is_empty());
    }

    #[test]
    fn terminal_spec_is_not_copy_but_is_clone() {
        // Compile-time check: TerminalSpec holds a String + Option<PathBuf>,
        // so it cannot be Copy. This test exists to document that
        // constraint — if TerminalSpec ever becomes Copy this comment
        // (and the reasoning behind it) is stale and should be revisited.
        let spec = TerminalSpec {
            home: None,
            id: TerminalId::new(),
            shell: ShellChoice::PowerShell5,
            name: "shell".into(),
            cwd: None,
            status: TerminalStatus::Alive,
            messaging: None,
        };
        let moved = spec;
        assert_eq!(moved.name, "shell");
    }

    #[test]
    fn terminal_spec_defaults_to_alive_status() {
        let spec = TerminalSpec {
            home: None,
            id: TerminalId::new(),
            shell: ShellChoice::PowerShell7,
            name: "test".into(),
            cwd: None,
            status: TerminalStatus::default(),
            messaging: None,
        };
        assert_eq!(spec.status, TerminalStatus::Alive);
    }
}
