use super::*;
use noriba_gallery::primitives::CompositionSnapshot;

#[test]
fn on_composition_update_mutates_focused_text_field_ime() {
    let mut modal = Modal::new_project();
    let snapshot = CompositionSnapshot {
        text: "かんじ".into(),
        attrs: vec![0, 0, 0],
        cursor_wchar: 3,
    };

    let tf = modal.text_field_mut().expect("NewProject has a text field");
    assert!(tf.ime.is_none());
    tf.on_composition_update(&snapshot);

    let ime = modal
        .text_field_mut()
        .expect("NewProject has a text field")
        .ime
        .as_ref()
        .expect("composition update should populate ime");
    assert_eq!(ime.text, "かんじ");
    assert_eq!(ime.cursor_wchar, 3);
}

fn about_info() -> AboutInfo {
    AboutInfo {
        version: "0.4.24".into(),
        commit: "e952eb0".into(),
        rustc: "rustc 1.98.1 (abcdef012 2026-09-24)".into(),
        os: "Windows 11 (Build 26300)".into(),
        arch: "x86_64".into(),
    }
}

#[test]
fn about_modal_is_one_ok_button_with_four_body_lines() {
    let mut modal = Modal::about(about_info());
    assert_eq!(modal.form.kind_name(), "About");
    assert_eq!(modal.focusable_count(), 1);
    assert_eq!(modal.initial_focus(), WidgetId::ModalPrimaryButton);
    assert_eq!(modal.focused_widget_id(), WidgetId::ModalPrimaryButton);
    let view = modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 800.0));
    let ModalFormView::Confirm {
        title,
        body_lines,
        buttons,
    } = view
    else {
        panic!("About is drawn as a Confirm view");
    };
    assert_eq!(title, "About noriba");
    assert_eq!(body_lines, about_info().body_lines());
    assert_eq!(buttons.len(), 1);
    assert_eq!(buttons[0].label, "OK");
    assert_eq!(buttons[0].widget_id, WidgetId::ModalPrimaryButton);
    assert!(buttons[0].focused);
}

#[test]
fn about_dialog_height_fits_four_body_lines() {
    let modal = Modal::about(about_info());
    let (_, h) = modal.desired_size();
    let line_h = noriba_gallery::tokens::TextStyle::BodyMd.line_height_px();
    let needed = ModalFrame::TITLE_HEIGHT_DIP
        + ModalFrame::BODY_PADDING_DIP
        + 4.0 * (line_h + 4.0)
        + ModalFrame::FOOTER_HEIGHT_DIP;
    assert!(h >= needed, "height {h} < needed {needed}");
}

#[test]
fn about_keys_enter_and_escape() {
    let mut modal = Modal::about(about_info());
    let none = KeyMods::default();
    assert!(matches!(
        handle_modal_key(&mut modal, 0x0D, none, None),
        ModalKeyAction::Confirm
    ));
    assert!(matches!(
        handle_modal_key(&mut modal, 0x1B, none, None),
        ModalKeyAction::Cancel
    ));
    // Tab keeps focus on the only button.
    let _ = handle_modal_key(&mut modal, 0x09, none, None);
    modal.focus_next();
    assert_eq!(modal.focused_widget_id(), WidgetId::ModalPrimaryButton);
}
