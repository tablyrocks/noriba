use noriba_gallery::primitives::{CursorDir, KeyMods};
use noriba_gui::shortcut::ShortcutScheme;
use noriba_gui::state::modal::{Modal, ModalKeyAction, handle_modal_key, handle_modal_key_with};
use noriba_gui::widget_id::WidgetId;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_HOME: u32 = 0x24;
const VK_END: u32 = 0x23;
const VK_BACK: u32 = 0x08;
const VK_DELETE: u32 = 0x2E;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;

#[test]
fn escape_maps_to_cancel() {
    let mut m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&mut m, VK_ESCAPE, KeyMods::default(), None),
        ModalKeyAction::Cancel
    ));
}

#[test]
fn enter_maps_to_confirm() {
    let mut m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&mut m, VK_RETURN, KeyMods::default(), None),
        ModalKeyAction::Confirm
    ));
}

#[test]
fn tab_maps_to_focus_next() {
    let mut m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&mut m, VK_TAB, KeyMods::default(), None),
        ModalKeyAction::FocusNext
    ));
}

#[test]
fn shift_tab_maps_to_focus_prev() {
    let mut m = Modal::new_project();
    let mods = KeyMods {
        shift: true,
        ctrl: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key(&mut m, VK_TAB, mods, None),
        ModalKeyAction::FocusPrev
    ));
}

#[test]
fn text_field_focused_char_maps_to_insert() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    assert!(matches!(
        handle_modal_key(&mut m, 0, KeyMods::default(), Some('a')),
        ModalKeyAction::TextInsertChar('a')
    ));
}

#[test]
fn button_focused_char_is_ignored() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 2; // PrimaryButton (ordinal 1 is PasscodeField)
    assert!(matches!(
        handle_modal_key(&mut m, 0, KeyMods::default(), Some('a')),
        ModalKeyAction::Ignore
    ));
}

#[test]
fn confirm_modal_initial_focus_prevents_destructive_default() {
    let m = Modal::delete_project(noriba_gui::state::ids::ProjectId::new(), "x".into(), 1);
    // Focus is on Cancel (ordinal 0), so Enter fires Cancel semantically.
    // handle_modal_key returns Confirm; App routing then differentiates
    // by focused_ordinal — Cancel-focused Confirm == cancel.
    assert_eq!(m.focused_ordinal, 0);
    assert_eq!(m.initial_focus(), WidgetId::ModalSecondaryButton);
}

#[test]
fn shift_left_on_text_field_maps_to_text_cursor_with_shift() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        shift: true,
        ctrl: false,
        alt: false,
        cmd: false,
    };
    match handle_modal_key(&mut m, VK_LEFT, mods, None) {
        ModalKeyAction::TextCursor(CursorDir::Left, got_mods) => assert!(got_mods.shift),
        other => panic!("expected TextCursor(Left, shift), got {other:?}"),
    }
}

#[test]
fn shift_right_on_text_field_maps_to_text_cursor_with_shift() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        shift: true,
        ctrl: false,
        alt: false,
        cmd: false,
    };
    match handle_modal_key(&mut m, VK_RIGHT, mods, None) {
        ModalKeyAction::TextCursor(CursorDir::Right, got_mods) => assert!(got_mods.shift),
        other => panic!("expected TextCursor(Right, shift), got {other:?}"),
    }
}

#[test]
fn shift_ctrl_right_on_text_field_still_maps_to_text_cursor_with_shift() {
    // Word-boundary jump is not implemented (out of scope) — Ctrl is
    // simply ignored, but Shift must still be forwarded so the
    // selection grows by one char rather than not growing at all.
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        shift: true,
        ctrl: true,
        alt: false,
        cmd: false,
    };
    match handle_modal_key(&mut m, VK_RIGHT, mods, None) {
        ModalKeyAction::TextCursor(CursorDir::Right, got_mods) => assert!(got_mods.shift),
        other => panic!("expected TextCursor(Right, shift), got {other:?}"),
    }
}

#[test]
fn text_field_ctrl_a_selects_all() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        ctrl: true,
        shift: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_A, mods, None, ShortcutScheme::Windows),
        ModalKeyAction::TextSelectAll
    ));
}

#[test]
fn text_field_ctrl_c_copies() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        ctrl: true,
        shift: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_C, mods, None, ShortcutScheme::Windows),
        ModalKeyAction::TextCopy
    ));
}

#[test]
fn text_field_ctrl_v_pastes() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        ctrl: true,
        shift: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_V, mods, None, ShortcutScheme::Windows),
        ModalKeyAction::TextPaste
    ));
}

#[test]
fn text_field_ctrl_x_cuts() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    let mods = KeyMods {
        ctrl: true,
        shift: false,
        alt: false,
        cmd: false,
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_X, mods, None, ShortcutScheme::Windows),
        ModalKeyAction::TextCut
    ));
}

#[test]
fn text_field_left_arrow_moves_cursor() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    if let ModalKeyAction::TextCursor(dir, _) =
        handle_modal_key(&mut m, VK_LEFT, KeyMods::default(), None)
    {
        assert_eq!(dir, CursorDir::Left);
    } else {
        panic!("Expected TextCursor(Left, _)");
    }
}

#[test]
fn text_field_right_arrow_moves_cursor() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    if let ModalKeyAction::TextCursor(dir, _) =
        handle_modal_key(&mut m, VK_RIGHT, KeyMods::default(), None)
    {
        assert_eq!(dir, CursorDir::Right);
    } else {
        panic!("Expected TextCursor(Right, _)");
    }
}

#[test]
fn text_field_home_key_moves_cursor() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    if let ModalKeyAction::TextCursor(dir, _) =
        handle_modal_key(&mut m, VK_HOME, KeyMods::default(), None)
    {
        assert_eq!(dir, CursorDir::Home);
    } else {
        panic!("Expected TextCursor(Home, _)");
    }
}

#[test]
fn text_field_end_key_moves_cursor() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    if let ModalKeyAction::TextCursor(dir, _) =
        handle_modal_key(&mut m, VK_END, KeyMods::default(), None)
    {
        assert_eq!(dir, CursorDir::End);
    } else {
        panic!("Expected TextCursor(End, _)");
    }
}

#[test]
fn text_field_backspace_deletes_back() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    assert!(matches!(
        handle_modal_key(&mut m, VK_BACK, KeyMods::default(), None),
        ModalKeyAction::TextDeleteBack
    ));
}

#[test]
fn text_field_delete_deletes_forward() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    assert!(matches!(
        handle_modal_key(&mut m, VK_DELETE, KeyMods::default(), None),
        ModalKeyAction::TextDeleteFwd
    ));
}

fn cmd_mods() -> KeyMods {
    KeyMods {
        cmd: true,
        ..KeyMods::default()
    }
}

#[test]
fn text_field_cmd_chords_edit_on_the_mac_scheme() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0;
    let s = ShortcutScheme::Mac;
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_A, cmd_mods(), None, s),
        ModalKeyAction::TextSelectAll
    ));
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_C, cmd_mods(), None, s),
        ModalKeyAction::TextCopy
    ));
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_V, cmd_mods(), None, s),
        ModalKeyAction::TextPaste
    ));
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_X, cmd_mods(), None, s),
        ModalKeyAction::TextCut
    ));
}

#[test]
fn text_field_ctrl_a_is_not_select_all_on_the_mac_scheme() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0;
    let ctrl = KeyMods {
        ctrl: true,
        ..KeyMods::default()
    };
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_A, ctrl, None, ShortcutScheme::Mac),
        ModalKeyAction::Ignore
    ));
    // And Cmd does nothing on the Windows scheme.
    assert!(matches!(
        handle_modal_key_with(&mut m, VK_A, cmd_mods(), None, ShortcutScheme::Windows),
        ModalKeyAction::Ignore
    ));
}

#[test]
fn open_external_enter_confirms_on_focus_and_escape_cancels() {
    use noriba_viewer::link::ExternalKind;
    let mut m = Modal::open_external(ExternalKind::Url, "https://a.example/x".into());
    let none = KeyMods::default();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalSecondaryButton);
    assert!(matches!(
        handle_modal_key(&mut m, VK_RETURN, none, None),
        ModalKeyAction::Confirm
    ));
    assert!(matches!(
        handle_modal_key(&mut m, VK_ESCAPE, none, None),
        ModalKeyAction::Cancel
    ));
    assert!(matches!(
        handle_modal_key(&mut m, VK_TAB, none, None),
        ModalKeyAction::FocusNext
    ));
    m.focus_next();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalDestructiveButton);
}
