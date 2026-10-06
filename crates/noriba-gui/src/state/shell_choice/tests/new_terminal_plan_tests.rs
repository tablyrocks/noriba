use super::super::*;

const LOGIN_ONLY: [PickerShellEntry; 1] = [PickerShellEntry {
    shell: NewTerminalShell::LoginShell,
    label: "Shell",
    mnemonic_digit: 0x31,
}];

const WINDOWS_THREE: [PickerShellEntry; 3] = [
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

#[test]
fn single_candidate_spawns_it_immediately() {
    assert_eq!(
        new_terminal_plan(&LOGIN_ONLY),
        NewTerminalPlan::SpawnNow(NewTerminalShell::LoginShell)
    );
}

#[test]
fn three_candidates_open_the_picker() {
    assert_eq!(
        new_terminal_plan(&WINDOWS_THREE),
        NewTerminalPlan::OpenPicker
    );
}

#[test]
fn no_candidates_open_the_picker() {
    // Unsupported targets expose no shells; keep the pre-mac.4 picker
    // behavior rather than inventing a third plan.
    assert_eq!(new_terminal_plan(&[]), NewTerminalPlan::OpenPicker);
}

#[test]
fn current_platform_plan_follows_its_candidate_count() {
    let plan = new_terminal_plan(available_picker_shells());
    #[cfg(target_os = "windows")]
    assert_eq!(plan, NewTerminalPlan::OpenPicker);
    #[cfg(target_os = "macos")]
    assert_eq!(
        plan,
        NewTerminalPlan::SpawnNow(NewTerminalShell::LoginShell)
    );
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    assert_eq!(plan, NewTerminalPlan::OpenPicker);
}

/// v0.5.0-mac.5a spec §1-1: the Windows launches keep an empty
/// `PtySpec.env`, so their behaviour is byte-for-byte unchanged.
#[test]
fn powershell_and_wsl_specs_carry_no_env() {
    for shell in [
        ShellChoice::PowerShell5,
        ShellChoice::PowerShell7,
        ShellChoice::Wsl { distribution: None },
    ] {
        for integration in [true, false] {
            let (spec, _) = shell.to_pty_spec(80, 24, None, integration, None, None);
            assert!(spec.env.is_empty(), "{shell:?} integration={integration}");
        }
    }
}
