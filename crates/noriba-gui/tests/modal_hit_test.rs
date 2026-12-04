//! `Modal::build_form_view` output shape and `scrim_close_ok` policy
//! (spec §9.2). `build_form_view` is the shared entry point the draw
//! walker and the hit-test walker (`widget_tree::draw::walk_and_draw`'s
//! `modal_active` branch) both consume — asserting on its returned
//! rects/widget_ids here pins that contract without needing a live
//! `ID2D1DeviceContext` to drive `walk_and_draw` itself.

use noriba_gallery::primitives::Rect;
use noriba_gui::state::ids::{ProjectId, TerminalId};
use noriba_gui::state::modal::Modal;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::node::ModalFormView;

const VIEWPORT: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1000.0,
    height: 800.0,
};

#[test]
fn build_form_view_name_entry_has_text_field_and_two_buttons() {
    let mut m = Modal::new_project();
    let view = m.build_form_view(&[], VIEWPORT);
    let ModalFormView::NameEntry {
        text_field_view,
        passcode_field_view,
        buttons,
        ..
    } = view
    else {
        panic!("NewProject must build a NameEntry view");
    };

    assert_eq!(text_field_view.widget_id, WidgetId::ModalTextField);
    assert!(text_field_view.rect.width > 0.0);
    assert!(text_field_view.rect.height > 0.0);

    assert_eq!(passcode_field_view.widget_id, WidgetId::ModalPasscodeField);
    assert!(passcode_field_view.rect.width > 0.0);
    assert!(passcode_field_view.rect.height > 0.0);
    assert!(passcode_field_view.rect.y > text_field_view.rect.y);

    assert_eq!(buttons[0].widget_id, WidgetId::ModalPrimaryButton);
    assert_eq!(buttons[1].widget_id, WidgetId::ModalSecondaryButton);
    for button in &buttons {
        assert!(button.rect.width > 0.0);
        assert!(button.rect.height > 0.0);
    }
    // Primary (rightmost) sits to the right of Secondary (Cancel).
    assert!(buttons[0].rect.x > buttons[1].rect.x);
}

#[test]
fn build_form_view_syncs_underlying_text_field_rect() {
    // Regression: `TextField::cursor_pixel_rect` (which positions the
    // IMM32 candidate window) reads `TextField.rect` directly, not the
    // `text_field_view.rect` this method hands the draw walker — the two
    // must stay in sync or the candidate window renders at the TextField's
    // stale default of (0, 0, 360, 32) instead of its real on-screen spot.
    let mut m = Modal::new_project();
    let view = m.build_form_view(&[], VIEWPORT);
    let ModalFormView::NameEntry {
        text_field_view, ..
    } = view
    else {
        panic!("NewProject must build a NameEntry view");
    };
    let tf_rect = m.text_field().expect("NewProject has a text field").rect;
    assert_eq!(tf_rect, text_field_view.rect);
    assert!(tf_rect.x > 0.0);
}

fn project_named(name: &str) -> noriba_gui::state::project::Project {
    noriba_gui::state::project::Project {
        id: ProjectId::new(),
        name: name.into(),
        is_default: false,
        passcode: noriba_gui::state::project::ProjectPasscode::None,
        previews_hidden: None,
        terminals: vec![],
    }
}

#[test]
fn build_form_view_flags_conflicting_new_project_name() {
    let existing = project_named("Existing");
    let mut m = Modal::new_project();
    m.text_field_mut().unwrap().text = "existing".into(); // case-insensitive match
    let view = m.build_form_view(&[existing], VIEWPORT);
    let ModalFormView::NameEntry { error_text, .. } = view else {
        panic!("NewProject must build a NameEntry view");
    };
    assert!(error_text.is_some());
}

/// Gate 2 re-review H: the conflict message used to be drawn 6 DIP under
/// the name field, which is where the passcode field starts, so the two
/// overprinted. The layout now hands the draw walker an `error_rect` that
/// sits below the passcode field and above the footer.
#[test]
fn name_conflict_error_sits_below_the_passcode_field_and_above_the_footer() {
    let existing = project_named("Existing");
    let mut m = Modal::new_project();
    m.text_field_mut().unwrap().text = "Existing".into();
    let frame = m.frame_rect(VIEWPORT);
    let view = m.build_form_view(&[existing], VIEWPORT);
    let ModalFormView::NameEntry {
        text_field_view,
        passcode_field_view,
        buttons,
        error_text,
        error_rect,
        ..
    } = view
    else {
        panic!("NewProject must build a NameEntry view");
    };
    assert!(error_text.is_some());
    assert!(error_rect.height > 0.0 && error_rect.width > 0.0);
    assert!(
        error_rect.y >= passcode_field_view.rect.bottom(),
        "error {error_rect:?} overlaps the passcode field {:?}",
        passcode_field_view.rect
    );
    assert!(error_rect.y >= text_field_view.rect.bottom());
    let footer_top = buttons.iter().map(|b| b.rect.y).fold(f32::MAX, f32::min);
    assert!(
        error_rect.bottom() <= footer_top,
        "error {error_rect:?} runs into the footer at y = {footer_top}"
    );
    assert!(error_rect.bottom() <= frame.bottom());
}

#[test]
fn build_form_view_has_no_error_for_unique_name() {
    let existing = project_named("Existing");
    let mut m = Modal::new_project();
    m.text_field_mut().unwrap().text = "brand new".into();
    let view = m.build_form_view(&[existing], VIEWPORT);
    let ModalFormView::NameEntry { error_text, .. } = view else {
        panic!("NewProject must build a NameEntry view");
    };
    assert!(error_text.is_none());
}

#[test]
fn scrim_close_ok_true_for_name_entry() {
    let m = Modal::new_project();
    assert!(m.scrim_close_ok);
}

#[test]
fn scrim_close_ok_false_for_delete_project() {
    let m = Modal::delete_project(ProjectId::new(), "x".into(), 1);
    assert!(!m.scrim_close_ok);
}

#[test]
fn scrim_close_ok_false_for_close_terminal() {
    let m = Modal::close_terminal(TerminalId::new(), "sh".into());
    assert!(!m.scrim_close_ok);
}

#[test]
fn scrim_close_ok_false_for_exit_app() {
    let m = Modal::exit_app(3);
    assert!(!m.scrim_close_ok);
}

#[test]
fn build_form_view_masks_the_passcode_field_only_and_refuses_to_copy_it() {
    let mut m = Modal::rename_project(
        ProjectId::new(),
        "proj",
        &noriba_gui::state::project::ProjectPasscode::set_in_store("s3cret"),
    );
    let view = m.build_form_view(&[], VIEWPORT);
    let ModalFormView::NameEntry {
        text_field_view,
        passcode_field_view,
        ..
    } = view
    else {
        panic!("RenameProject must build a NameEntry view");
    };
    assert!(!text_field_view.masked);
    assert!(passcode_field_view.masked);
    assert_eq!(
        passcode_field_view.text, "s3cret",
        "the view carries the raw text; the draw walker masks it"
    );

    // Focus the passcode field (ordinal 1) and try to copy it.
    m.focus_next();
    let field = m.text_field_mut().expect("passcode field focused");
    assert!(field.masked);
    field.select_all();
    assert_eq!(field.copy(), None);
    assert_eq!(field.cut(), None);

    let mut fresh = Modal::new_project();
    let ModalFormView::NameEntry {
        text_field_view,
        passcode_field_view,
        ..
    } = fresh.build_form_view(&[], VIEWPORT)
    else {
        panic!("NewProject must build a NameEntry view");
    };
    assert!(!text_field_view.masked);
    assert!(passcode_field_view.masked);
}
