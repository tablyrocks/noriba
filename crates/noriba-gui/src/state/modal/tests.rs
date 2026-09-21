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
