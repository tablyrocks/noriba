use noriba_gui::state::modal::Modal;
use noriba_gui::widget_id::WidgetId;

#[test]
fn tab_from_last_focusable_wraps_to_first_new_project() {
    let mut m = Modal::new_project();
    // 5 focusables: TextField, PasscodeField, Primary, Secondary, Generate
    for _ in 0..4 {
        m.focus_next();
    }
    assert_eq!(m.focused_widget_id(), WidgetId::ModalGeneratePasscode);
    m.focus_next();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalTextField); // wrapped
}

#[test]
fn shift_tab_from_first_wraps_to_last_new_project() {
    let mut m = Modal::new_project();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalTextField);
    m.focus_prev();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalGeneratePasscode);
}

#[test]
fn tab_cycles_confirm_modal_two_focusables() {
    let mut m = Modal::delete_project(noriba_gui::state::ids::ProjectId::new(), "x".into(), 1);
    // Initial: Secondary (Cancel)
    assert_eq!(m.focused_widget_id(), WidgetId::ModalSecondaryButton);
    m.focus_next();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalDestructiveButton);
    m.focus_next();
    assert_eq!(m.focused_widget_id(), WidgetId::ModalSecondaryButton); // wrapped
}
