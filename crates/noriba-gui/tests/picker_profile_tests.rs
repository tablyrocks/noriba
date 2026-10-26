use noriba_config::{PersistedShellChoice, Profile};
use noriba_gallery::primitives::{KeyMods, Rect};
use noriba_gui::state::modal::{Modal, ModalFormView, ModalKeyAction, handle_shell_picker_key};
use noriba_gui::state::shell_choice::picker::profile_picker_entries;

#[test]
fn test_profile_picker_assigns_mnemonics_1_to_9() {
    let mut profiles = Vec::new();
    for i in 1..=10 {
        profiles.push(Profile::new_plain_shell(
            format!("Profile {}", i),
            PersistedShellChoice::PowerShell7,
        ));
    }

    let entries = profile_picker_entries(&profiles);
    assert_eq!(entries.len(), 10);
    // Indices 0..=8 get '1'..='9' (0x31..=0x39)
    assert_eq!(entries[0].mnemonic_digit, Some(0x31));
    assert_eq!(entries[1].mnemonic_digit, Some(0x32));
    assert_eq!(entries[2].mnemonic_digit, Some(0x33));
    assert_eq!(entries[3].mnemonic_digit, Some(0x34));
    assert_eq!(entries[4].mnemonic_digit, Some(0x35));
    assert_eq!(entries[5].mnemonic_digit, Some(0x36));
    assert_eq!(entries[6].mnemonic_digit, Some(0x37));
    assert_eq!(entries[7].mnemonic_digit, Some(0x38));
    assert_eq!(entries[8].mnemonic_digit, Some(0x39));
    // Index 9 (10th entry) gets None
    assert_eq!(entries[9].mnemonic_digit, None);
}

#[test]
fn test_handle_shell_picker_key_hotkeys_and_redetect() {
    let profiles = vec![
        Profile::new_agent(
            "Claude Code (PowerShell 7)",
            PersistedShellChoice::PowerShell7,
            "claude",
        ),
        Profile::new_agent(
            "Antigravity CLI (WSL: Ubuntu)",
            PersistedShellChoice::Wsl {
                distro: Some("Ubuntu".to_string()),
            },
            "agy",
        ),
    ];

    let modal = Modal::shell_picker_with_profiles(None, profiles.clone(), false);

    // Press '1' (0x31) -> confirms profile 0
    let action1 = handle_shell_picker_key(&modal, 0x31, KeyMods::default(), &profiles, false);
    assert_eq!(
        action1,
        ModalKeyAction::ProfilePickerConfirm(profiles[0].clone())
    );

    // Press '2' (0x32) -> confirms profile 1
    let action2 = handle_shell_picker_key(&modal, 0x32, KeyMods::default(), &profiles, false);
    assert_eq!(
        action2,
        ModalKeyAction::ProfilePickerConfirm(profiles[1].clone())
    );

    // Press 'R' (0x52) -> RedetectProfiles
    let action_r = handle_shell_picker_key(&modal, 0x52, KeyMods::default(), &profiles, false);
    assert_eq!(action_r, ModalKeyAction::RedetectProfiles);

    // Press Esc (0x1B) -> Cancel
    let action_esc = handle_shell_picker_key(&modal, 0x1B, KeyMods::default(), &profiles, false);
    assert_eq!(action_esc, ModalKeyAction::Cancel);
}

#[test]
fn test_handle_shell_picker_navigation_and_enter() {
    let profiles = vec![
        Profile::new_plain_shell("Shell A", PersistedShellChoice::PowerShell7),
        Profile::new_plain_shell("Shell B", PersistedShellChoice::PowerShell7),
    ];

    let mut modal = Modal::shell_picker_with_profiles(None, profiles.clone(), false);
    assert_eq!(modal.focused_ordinal, 0);

    // Enter on ordinal 0 confirms Shell A
    let enter_0 = handle_shell_picker_key(&modal, 0x0D, KeyMods::default(), &profiles, false);
    assert_eq!(
        enter_0,
        ModalKeyAction::ProfilePickerConfirm(profiles[0].clone())
    );

    // Focus next (down arrow or Tab)
    modal.focus_next();
    assert_eq!(modal.focused_ordinal, 1);
    let enter_1 = handle_shell_picker_key(&modal, 0x0D, KeyMods::default(), &profiles, false);
    assert_eq!(
        enter_1,
        ModalKeyAction::ProfilePickerConfirm(profiles[1].clone())
    );

    // Focus next again -> Cancel button
    modal.focus_next();
    assert_eq!(modal.focused_ordinal, 2);
    let enter_cancel = handle_shell_picker_key(&modal, 0x0D, KeyMods::default(), &profiles, false);
    assert_eq!(enter_cancel, ModalKeyAction::Cancel);
}

#[test]
fn test_modal_view_scanning_state_and_footer() {
    let profiles = vec![Profile::new_plain_shell(
        "PowerShell 7",
        PersistedShellChoice::PowerShell7,
    )];
    let mut modal = Modal::shell_picker_with_profiles(None, profiles, true);
    let viewport = Rect::new(0.0, 0.0, 1280.0, 800.0);
    let view = modal.build_form_view(&[], viewport);

    match view {
        ModalFormView::ShellPicker {
            prompt,
            footer_text,
            ..
        } => {
            assert_eq!(prompt, "Detecting available shells & agents...");
            assert_eq!(
                footer_text.as_deref(),
                Some("[R] Re-detect    [Esc] Cancel")
            );
        }
        _ => panic!("expected ShellPicker view"),
    }
}

#[test]
fn test_empty_profiles_backward_compatibility() {
    let empty: Vec<Profile> = Vec::new();
    let modal = Modal::shell_picker_with_profiles(None, empty.clone(), false);

    // In fallback mode, 'R' still triggers redetect
    let action_r = handle_shell_picker_key(&modal, 0x52, KeyMods::default(), &empty, false);
    assert_eq!(action_r, ModalKeyAction::RedetectProfiles);

    // Esc cancels
    let action_esc = handle_shell_picker_key(&modal, 0x1B, KeyMods::default(), &empty, false);
    assert_eq!(action_esc, ModalKeyAction::Cancel);
}
