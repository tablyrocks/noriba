use super::super::*;

const ALL: [NewTerminalShell; 4] = [
    NewTerminalShell::Ps5,
    NewTerminalShell::Ps7,
    NewTerminalShell::Wsl,
    NewTerminalShell::LoginShell,
];

#[test]
fn default_has_every_shell_available() {
    let a = ShellAvailability::default();
    for s in ALL {
        assert!(a.is_available(s), "{s:?}");
        assert!(!a.is_known_missing(s), "{s:?}");
    }
    assert!(a.picker_notes().is_empty());
}

#[test]
fn ps7_missing_affects_only_ps7() {
    let a = ShellAvailability {
        ps7: Some(false),
        ..Default::default()
    };
    for s in ALL {
        let missing = s == NewTerminalShell::Ps7;
        assert_eq!(a.is_available(s), !missing, "{s:?}");
        assert_eq!(a.is_known_missing(s), missing, "{s:?}");
    }
}

#[test]
fn unprobed_is_available_and_not_known_missing() {
    let a = ShellAvailability {
        ps7: None,
        ..Default::default()
    };
    assert!(a.is_available(NewTerminalShell::Ps7));
    assert!(!a.is_known_missing(NewTerminalShell::Ps7));
}

#[test]
fn picker_notes_follow_picker_order() {
    let a = ShellAvailability {
        ps5: Some(true),
        ps7: Some(false),
        wsl: Some(false),
    };
    assert_eq!(a.picker_notes(), vec![PS7_MISSING_NOTE, WSL_MISSING_NOTE]);
}

#[test]
fn all_present_has_no_notes() {
    let a = ShellAvailability {
        ps5: Some(true),
        ps7: Some(true),
        wsl: Some(true),
    };
    assert!(a.picker_notes().is_empty());
}

#[test]
fn login_shell_is_always_available() {
    let a = ShellAvailability {
        ps5: Some(false),
        ps7: Some(false),
        wsl: Some(false),
    };
    assert!(a.is_available(NewTerminalShell::LoginShell));
    assert!(!a.is_known_missing(NewTerminalShell::LoginShell));
}
