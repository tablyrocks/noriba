use super::super::*;

#[test]
fn maps_ps5_and_ps7_directly() {
    assert!(matches!(
        ShellChoice::from_new_shell(NewTerminalShell::Ps5),
        ShellChoice::PowerShell5
    ));
    assert!(matches!(
        ShellChoice::from_new_shell(NewTerminalShell::Ps7),
        ShellChoice::PowerShell7
    ));
}

#[test]
fn maps_wsl_to_the_default_distribution() {
    assert!(matches!(
        ShellChoice::from_new_shell(NewTerminalShell::Wsl),
        ShellChoice::Wsl { distribution: None }
    ));
}
