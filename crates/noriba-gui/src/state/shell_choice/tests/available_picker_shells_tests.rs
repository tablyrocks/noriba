use super::super::*;

#[test]
#[cfg(target_os = "windows")]
fn test_available_picker_shells_windows() {
    let shells = available_picker_shells();
    assert_eq!(shells.len(), 3);
    assert_eq!(shells[0].shell, NewTerminalShell::Ps5);
    assert_eq!(shells[0].label, "PS 5");
    assert_eq!(shells[0].mnemonic_digit, 0x31); // VK_1
    assert_eq!(shells[1].shell, NewTerminalShell::Ps7);
    assert_eq!(shells[1].label, "PS 7");
    assert_eq!(shells[1].mnemonic_digit, 0x32); // VK_2
    assert_eq!(shells[2].shell, NewTerminalShell::Wsl);
    assert_eq!(shells[2].label, "WSL");
    assert_eq!(shells[2].mnemonic_digit, 0x33); // VK_3
}

#[test]
#[cfg(target_os = "macos")]
fn test_available_picker_shells_macos() {
    let shells = available_picker_shells();
    assert_eq!(shells.len(), 1);
    assert_eq!(shells[0].shell, NewTerminalShell::LoginShell);
    assert_eq!(shells[0].label, "Shell");
    assert_eq!(shells[0].mnemonic_digit, 0x31);
}

#[test]
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn test_available_picker_shells_other() {
    assert!(available_picker_shells().is_empty());
}

#[test]
fn every_picker_entry_is_available() {
    for e in available_picker_shells() {
        assert!(ShellChoice::from_new_shell(e.shell).is_available(), "{e:?}");
    }
}
