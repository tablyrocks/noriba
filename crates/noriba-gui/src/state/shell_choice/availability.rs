//! Per-machine shell presence for the new-terminal picker (#359).

use crate::widget_id::NewTerminalShell;

pub const PS5_MISSING_NOTE: &str = "PS 5 (powershell.exe) was not found.";
pub const PS7_MISSING_NOTE: &str = "PS 7 (pwsh.exe) was not found on PATH.";
pub const WSL_MISSING_NOTE: &str = "WSL has no Linux distribution installed.";

/// Which shells this PC can start, from the last probe (#359). `None` = not
/// probed yet, treated as available. Not the same as
/// `ShellChoice::is_available`, which is per OS (settings carried between
/// OSes); this one is per machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShellAvailability {
    pub ps5: Option<bool>,
    pub ps7: Option<bool>,
    /// At least one WSL distribution is registered.
    pub wsl: Option<bool>,
}

impl ShellAvailability {
    fn probed(&self, shell: NewTerminalShell) -> Option<bool> {
        match shell {
            NewTerminalShell::Ps5 => self.ps5,
            NewTerminalShell::Ps7 => self.ps7,
            NewTerminalShell::Wsl => self.wsl,
            NewTerminalShell::LoginShell => None,
        }
    }

    /// `None` (not probed) and `Some(true)` are available; the login shell
    /// is always available.
    pub fn is_available(&self, shell: NewTerminalShell) -> bool {
        self.probed(shell).unwrap_or(true)
    }

    /// Only a probe that answered `Some(false)` counts as missing.
    pub fn is_known_missing(&self, shell: NewTerminalShell) -> bool {
        self.probed(shell) == Some(false)
    }

    /// One picker note per missing shell, in picker order PS 5, PS 7, WSL.
    pub fn picker_notes(&self) -> Vec<&'static str> {
        [
            (NewTerminalShell::Ps5, PS5_MISSING_NOTE),
            (NewTerminalShell::Ps7, PS7_MISSING_NOTE),
            (NewTerminalShell::Wsl, WSL_MISSING_NOTE),
        ]
        .into_iter()
        .filter(|(shell, _)| self.is_known_missing(*shell))
        .map(|(_, note)| note)
        .collect()
    }
}
