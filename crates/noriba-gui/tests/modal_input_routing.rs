use noriba_gallery::primitives::KeyMods;
use noriba_gui::state::modal::{Modal, ModalKeyAction, handle_modal_key};
use noriba_gui::widget_id::WidgetId;

const VK_ESCAPE: u32 = 0x1B;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;

#[test]
fn escape_maps_to_cancel() {
    let m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&m, VK_ESCAPE, KeyMods::default(), None),
        ModalKeyAction::Cancel
    ));
}

#[test]
fn enter_maps_to_confirm() {
    let m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&m, VK_RETURN, KeyMods::default(), None),
        ModalKeyAction::Confirm
    ));
}

#[test]
fn tab_maps_to_focus_next() {
    let m = Modal::new_project();
    assert!(matches!(
        handle_modal_key(&m, VK_TAB, KeyMods::default(), None),
        ModalKeyAction::FocusNext
    ));
}

#[test]
fn shift_tab_maps_to_focus_prev() {
    let m = Modal::new_project();
    let mods = KeyMods {
        shift: true,
        ctrl: false,
    };
    assert!(matches!(
        handle_modal_key(&m, VK_TAB, mods, None),
        ModalKeyAction::FocusPrev
    ));
}

#[test]
fn text_field_focused_char_maps_to_insert() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 0; // TextField
    assert!(matches!(
        handle_modal_key(&m, 0, KeyMods::default(), Some('a')),
        ModalKeyAction::TextInsertChar('a')
    ));
}

#[test]
fn button_focused_char_is_ignored() {
    let mut m = Modal::new_project();
    m.focused_ordinal = 1; // PrimaryButton
    assert!(matches!(
        handle_modal_key(&m, 0, KeyMods::default(), Some('a')),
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
