//! Verify that `TerminalSpec` construction at spawn time plants the
//! `PtySpec.cwd` into `spec.cwd` and pre-populates `spec.name` via
//! `display_dir_name` / `shell_display_name`, so the UI never shows an
//! empty name during the flash between spawn and the first OSC 7 arrival.
//!
//! App itself cannot be built in `cargo test` (MEMORY
//! feedback_apptest_appstate_pattern), so this test exercises the spawn-
//! plant helper directly. Task 6 introduces
//! `noriba_gui::state::project::TerminalSpec::plant(shell, pty_cwd)` as
//! the shared construction path; Task 6 also switches both
//! `App::spawn_terminal` and `first_run_state` to call it.

use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;
use std::path::PathBuf;

#[test]
fn plant_with_pty_cwd_sets_name_to_basename() {
    #[cfg(target_os = "windows")]
    let p = PathBuf::from(r"C:\Users\yoichiro\projects\noriba");
    #[cfg(not(target_os = "windows"))]
    let p = PathBuf::from("/Users/yoichiro/projects/noriba");

    let spec = TerminalSpec::plant(ShellChoice::PowerShell7, Some(p.clone()));
    assert_eq!(spec.cwd.as_deref(), Some(p.as_path()));
    assert_eq!(spec.name, "noriba");
    assert!(matches!(spec.status, TerminalStatus::Alive));
}

#[test]
fn plant_without_pty_cwd_falls_back_to_shell_display_name() {
    let spec = TerminalSpec::plant(ShellChoice::PowerShell7, None);
    assert!(spec.cwd.is_none());
    assert_eq!(spec.name, "PowerShell 7");
}

#[test]
fn plant_wsl_with_distribution_uses_wsl_parenthesized_name() {
    let spec = TerminalSpec::plant(
        ShellChoice::Wsl {
            distribution: Some("Ubuntu".into()),
        },
        None,
    );
    assert_eq!(spec.name, "WSL (Ubuntu)");
}

#[test]
fn plant_wsl_without_distribution_uses_bare_wsl() {
    let spec = TerminalSpec::plant(ShellChoice::Wsl { distribution: None }, None);
    assert_eq!(spec.name, "WSL");
}

#[test]
#[cfg(target_os = "windows")]
fn plant_with_windows_drive_root_uses_drive_verbatim() {
    let spec = TerminalSpec::plant(ShellChoice::PowerShell5, Some(PathBuf::from(r"C:\")));
    assert_eq!(spec.name, r"C:\");
}
