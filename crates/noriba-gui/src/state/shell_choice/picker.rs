//! Shell picker candidates and the "new terminal" plan.

use crate::widget_id::NewTerminalShell;

/// Single option presented in the shell picker modal (`Ctrl+Shift+T` or "+").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickerShellEntry {
    pub shell: NewTerminalShell,
    pub label: &'static str,
    pub mnemonic_digit: u32,
}

/// Available shells for the shell picker modal on Windows.
#[cfg(target_os = "windows")]
pub fn available_picker_shells() -> &'static [PickerShellEntry] {
    const WINDOWS_SHELLS: [PickerShellEntry; 3] = [
        PickerShellEntry {
            shell: NewTerminalShell::Ps5,
            label: "PS 5",
            mnemonic_digit: 0x31,
        },
        PickerShellEntry {
            shell: NewTerminalShell::Ps7,
            label: "PS 7",
            mnemonic_digit: 0x32,
        },
        PickerShellEntry {
            shell: NewTerminalShell::Wsl,
            label: "WSL",
            mnemonic_digit: 0x33,
        },
    ];
    &WINDOWS_SHELLS
}

/// Available shells for the shell picker modal on macOS: the login shell
/// only (noriba never asks for bash vs zsh). Whether a single-entry
/// picker should be skipped entirely is a mac.4 UX decision.
#[cfg(target_os = "macos")]
pub fn available_picker_shells() -> &'static [PickerShellEntry] {
    const MACOS_SHELLS: [PickerShellEntry; 1] = [PickerShellEntry {
        shell: NewTerminalShell::LoginShell,
        label: "Shell",
        // VK_1 == ASCII '1'; macOS key handling is ported in mac.4.
        mnemonic_digit: 0x31,
    }];
    &MACOS_SHELLS
}

/// No picker on other targets (Linux is a Backlog §5.4 non-goal).
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn available_picker_shells() -> &'static [PickerShellEntry] {
    &[]
}

/// What a "new terminal" request (Cmd+T / Ctrl+Shift+T / the
/// ProjectHeaderBar "+" button / the Shell ▸ New Terminal menu item)
/// should do. Decided by how many shells the picker would offer, not by
/// the OS (v0.5.0-mac.4 spec §4-3, Q6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewTerminalPlan {
    /// Exactly one candidate: spawn it without asking (macOS login shell).
    SpawnNow(NewTerminalShell),
    /// Several candidates (Windows PS 5 / PS 7 / WSL) — or none on an
    /// unsupported target: open the ShellPicker modal as before.
    OpenPicker,
}

/// Pure decision behind `App::request_new_terminal`. Takes the candidate
/// slice (normally `available_picker_shells()`) so both the one- and the
/// three-candidate cases are testable on either OS.
pub fn new_terminal_plan(shells: &[PickerShellEntry]) -> NewTerminalPlan {
    match shells {
        [only] => NewTerminalPlan::SpawnNow(only.shell),
        _ => NewTerminalPlan::OpenPicker,
    }
}
