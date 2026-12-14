//! #357 Task 27a: the passcode policy and the Generate button of the project
//! dialog, at `Modal` level (no `App`).

use super::*;
use crate::state::project::ProjectPasscode;
use noriba_config::passcode_policy::{self, PolicyVerdict};

const VIEWPORT: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1280.0,
    height: 800.0,
};

fn fields(modal: &mut Modal) -> (&mut TextField, &mut TextField) {
    match &mut modal.form {
        ModalForm::NewProject {
            text_field,
            passcode_field,
        }
        | ModalForm::RenameProject {
            text_field,
            passcode_field,
            ..
        } => (text_field, passcode_field),
        _ => panic!("not a project dialog"),
    }
}

fn new_with(name: &str, passcode: &str) -> Modal {
    let mut modal = Modal::new_project();
    let (n, p) = fields(&mut modal);
    n.text = name.to_string();
    p.text = passcode.to_string();
    modal
}

fn error_line(modal: &mut Modal) -> Option<String> {
    match modal.build_form_view(&[], VIEWPORT) {
        ModalFormView::NameEntry { error_text, .. } => error_text,
        _ => panic!("a project dialog is a name-entry view"),
    }
}

const GOOD: &str = "tulip-garden-2026";

#[test]
fn an_empty_or_blank_field_is_no_passcode_and_no_error() {
    for blank in ["", "   ", "\t \u{3000}"] {
        let mut modal = new_with("Lan", blank);
        assert_eq!(modal.passcode_policy_error(), None, "{blank:?}");
        assert!(modal.primary_enabled(&[]), "{blank:?}");
        assert_eq!(error_line(&mut modal), None, "{blank:?}");
    }
}

#[test]
fn a_compliant_passcode_saves_without_an_error_line() {
    let mut modal = new_with("Lan", GOOD);
    assert_eq!(modal.passcode_policy_error(), None);
    assert!(modal.primary_enabled(&[]));
    assert_eq!(error_line(&mut modal), None);
}

#[test]
fn a_short_passcode_blocks_save_with_its_reason() {
    let mut modal = new_with("Lan", "short");
    assert_eq!(modal.passcode_policy_error(), Some(PolicyError::TooShort));
    assert!(!modal.primary_enabled(&[]));
    assert_eq!(
        error_line(&mut modal).as_deref(),
        Some("Use at least 10 characters.")
    );
}

#[test]
fn a_common_passcode_blocks_save_with_its_reason() {
    let mut modal = new_with("Lan", "1234567890");
    assert_eq!(modal.passcode_policy_error(), Some(PolicyError::Common));
    assert!(!modal.primary_enabled(&[]));
    assert_eq!(
        error_line(&mut modal).as_deref(),
        Some("That passcode is too common. Choose another one.")
    );
}

#[test]
fn a_passcode_with_the_project_name_blocks_save_with_its_reason() {
    let mut modal = new_with("Tablyrocks", "my-tablyrocks-pass");
    assert_eq!(
        modal.passcode_policy_error(),
        Some(PolicyError::ContainsProjectName)
    );
    assert!(!modal.primary_enabled(&[]));
    assert_eq!(
        error_line(&mut modal).as_deref(),
        Some("The passcode must not contain the project name.")
    );
}

#[test]
fn every_policy_error_has_its_own_non_empty_reason() {
    let all = [
        PolicyError::TooShort,
        PolicyError::Common,
        PolicyError::ContainsProjectName,
    ];
    let mut seen = std::collections::HashSet::new();
    for e in all {
        let text = passcode_field::reason(e);
        assert!(!text.is_empty(), "{e:?}");
        assert!(seen.insert(text), "{e:?} shares a reason");
    }
}

#[test]
fn the_project_name_is_read_from_the_name_field_as_typed() {
    // Surrounding spaces and case of the name do not hide it (comparison form).
    let modal = new_with("  Tablyrocks ", "MY-TABLYROCKS-PASS");
    assert_eq!(
        modal.passcode_policy_error(),
        Some(PolicyError::ContainsProjectName)
    );
}

#[test]
fn a_name_conflict_line_wins_the_single_line_but_save_stays_blocked() {
    let mut lan = Project::default_seed();
    lan.name = "Lan".to_string();
    let existing = vec![lan];
    let mut modal = new_with("lan", "short");
    let view = modal.build_form_view(&existing, VIEWPORT);
    let ModalFormView::NameEntry { error_text, .. } = view else {
        panic!("name entry");
    };
    assert_eq!(
        error_text.as_deref(),
        Some("A project with that name already exists.")
    );
    assert!(!modal.primary_enabled(&existing));
}

#[test]
fn rename_with_a_weak_stored_passcode_blocks_save_until_it_is_changed() {
    let weak = ProjectPasscode::set_in_store("1234567890");
    let mut modal = Modal::rename_project(crate::state::ids::ProjectId::new(), "Lan", &weak);
    assert_eq!(modal.passcode_policy_error(), Some(PolicyError::Common));
    assert!(!modal.primary_enabled(&[]));
    fields(&mut modal).1.text = String::new();
    assert_eq!(modal.passcode_policy_error(), None);
    assert!(modal.primary_enabled(&[]));
}

#[test]
fn other_modals_have_no_passcode_error_and_no_generate() {
    let mut modal = Modal::delete_project(crate::state::ids::ProjectId::new(), "p".into(), 0);
    assert_eq!(modal.passcode_policy_error(), None);
    assert!(!modal.generate_passcode_into_field());
}

#[test]
fn generate_fills_a_compliant_passcode_and_selects_it() {
    let mut modal = new_with("Lan", "");
    assert!(modal.generate_passcode_into_field());
    let (_, p) = fields(&mut modal);
    let text = p.text.clone();
    assert_eq!(text.chars().count(), 23, "{text}");
    assert_eq!(
        passcode_policy::check(&text, "Lan"),
        Ok(PolicyVerdict::Ok),
        "{text}"
    );
    assert_eq!(p.selection, Some(0..text.len()), "selected for copying");
    assert_eq!(p.cursor_pos, text.len());
    assert!(!p.masked, "shown so it can be copied");
    assert!(p.ime.is_none());
    assert!(modal.primary_enabled(&[]));
    assert_eq!(error_line(&mut modal), None);
}

#[test]
fn generate_replaces_what_was_typed_and_differs_each_time() {
    let mut modal = new_with("Lan", "typed-before");
    assert!(modal.generate_passcode_into_field());
    let first = fields(&mut modal).1.text.clone();
    assert_ne!(first, "typed-before");
    assert!(modal.generate_passcode_into_field());
    let second = fields(&mut modal).1.text.clone();
    assert_ne!(first, second);
}

#[test]
fn generate_works_over_a_refused_passcode() {
    let mut modal = new_with("Lan", "short");
    assert_eq!(modal.passcode_policy_error(), Some(PolicyError::TooShort));
    assert!(modal.generate_passcode_into_field());
    assert_eq!(modal.passcode_policy_error(), None);
}

#[test]
fn generate_avoids_the_project_name_inside_the_passcode() {
    // A 4-letter name made of the generator's own alphabet occurs in a random
    // 20-symbol string now and then; the dialog must re-roll those.
    let mut modal = new_with("abcd", "");
    for _ in 0..300 {
        assert!(modal.generate_passcode_into_field());
        let text = fields(&mut modal).1.text.clone();
        assert_eq!(passcode_policy::check(&text, "abcd"), Ok(PolicyVerdict::Ok));
    }
}

#[test]
fn the_generate_button_is_a_fifth_stop_after_cancel() {
    let mut modal = Modal::new_project();
    assert_eq!(modal.focusable_count(), 5);
    modal.focused_ordinal = 4;
    assert_eq!(modal.focused_widget_id(), WidgetId::ModalGeneratePasscode);
    let ModalFormView::NameEntry {
        generate_button,
        passcode_field_view,
        buttons,
        ..
    } = modal.build_form_view(&[], VIEWPORT)
    else {
        panic!("name entry");
    };
    assert_eq!(generate_button.label, "Generate");
    assert!(generate_button.enabled);
    assert!(generate_button.focused);
    assert_eq!(generate_button.widget_id, WidgetId::ModalGeneratePasscode);
    assert!(!buttons.iter().any(|b| b.focused));
    // Beside the field, not over it, and on the same row.
    assert!(generate_button.rect.x >= passcode_field_view.rect.right());
    assert_eq!(generate_button.rect.y, passcode_field_view.rect.y);
    // The other stops keep their numbers.
    for (ordinal, id) in [
        (0, WidgetId::ModalTextField),
        (1, WidgetId::ModalPasscodeField),
        (2, WidgetId::ModalPrimaryButton),
        (3, WidgetId::ModalSecondaryButton),
    ] {
        modal.focused_ordinal = ordinal;
        assert_eq!(modal.focused_widget_id(), id);
    }
}

#[test]
fn tab_walks_all_five_stops_and_wraps() {
    let mut modal = Modal::new_project();
    let mut ids = vec![modal.focused_widget_id()];
    for _ in 0..5 {
        modal.focus_next();
        ids.push(modal.focused_widget_id());
    }
    assert_eq!(ids.first(), ids.last(), "wraps after five stops");
    assert!(ids.contains(&WidgetId::ModalGeneratePasscode));
}

fn view_masked(modal: &mut Modal) -> bool {
    match modal.build_form_view(&[], VIEWPORT) {
        ModalFormView::NameEntry {
            passcode_field_view,
            ..
        } => passcode_field_view.masked,
        _ => panic!("name entry"),
    }
}

fn generated_modal() -> (Modal, String) {
    let mut modal = new_with("Lan", "");
    assert!(modal.generate_passcode_into_field());
    modal.focused_ordinal = 1;
    let text = fields(&mut modal).1.text.clone();
    (modal, text)
}

#[test]
fn the_generated_value_can_be_read_and_copied_until_it_is_edited() {
    let (mut modal, text) = generated_modal();
    assert!(!view_masked(&mut modal), "drawn in clear");
    let field = modal.text_field_mut().expect("passcode field");
    assert!(!field.masked);
    assert_eq!(field.copy().as_deref(), Some(text.as_str()));
    assert!(!view_masked(&mut modal), "reading it does not re-mask");
}

#[test]
fn typing_re_masks_the_field_and_refuses_copy_and_cut() {
    let (mut modal, _) = generated_modal();
    modal.text_field_mut().unwrap().insert_char('x');
    assert!(view_masked(&mut modal), "the view is masked again");
    let field = modal.text_field_mut().expect("passcode field");
    assert!(field.masked);
    field.select_all();
    assert_eq!(field.copy(), None);
    assert_eq!(field.cut(), None);
}

#[test]
fn deleting_re_masks_the_field() {
    let (mut modal, _) = generated_modal();
    modal.text_field_mut().unwrap().delete_backward();
    // The very next access (here a plain view build) already masks it.
    assert!(view_masked(&mut modal));
    assert!(modal.text_field_mut().unwrap().masked);
}

#[test]
fn a_cut_of_the_generated_value_masks_what_follows() {
    let (mut modal, text) = generated_modal();
    let field = modal.text_field_mut().unwrap();
    assert_eq!(field.cut().as_deref(), Some(text.as_str()));
    // Whatever is typed or pasted next is masked and not copyable.
    modal.text_field_mut().unwrap().insert_char('y');
    let field = modal.text_field_mut().unwrap();
    assert!(field.masked);
    field.select_all();
    assert_eq!(field.copy(), None);
}

#[test]
fn generating_again_shows_the_new_value_and_the_edit_mask_stays_off_the_name_field() {
    let (mut modal, first) = generated_modal();
    modal.text_field_mut().unwrap().insert_char('x');
    assert!(modal.generate_passcode_into_field());
    let second = fields(&mut modal).1.text.clone();
    assert_ne!(first, second);
    assert!(!view_masked(&mut modal), "the new value is shown");
    assert!(
        !fields(&mut modal).0.masked,
        "the name field is never masked"
    );
}

#[test]
fn only_a_project_dialog_has_the_generate_focus() {
    let mut modal = Modal::delete_project(crate::state::ids::ProjectId::new(), "p".into(), 0);
    modal.focused_ordinal = 4;
    assert!(!modal.generate_has_focus());
    let mut modal = Modal::new_project();
    modal.focused_ordinal = 4;
    assert!(modal.generate_has_focus());
}

#[test]
fn pasting_re_masks_the_field() {
    let (mut modal, _) = generated_modal();
    modal.text_field_mut().unwrap().paste("pasted");
    assert!(view_masked(&mut modal));
    let field = modal.text_field_mut().unwrap();
    field.select_all();
    assert_eq!(field.copy(), None);
}

#[test]
fn the_edit_dialog_has_six_focus_stops_the_list_added_and_generate_still_last() {
    let modal = Modal::rename_project(
        crate::state::ids::ProjectId::new(),
        "Lan",
        &ProjectPasscode::None,
    );
    // The "Other PCs" list (#375) is the sixth stop; Generate keeps its ordinal and is the last stop Tab reaches.
    assert_eq!(modal.focusable_count(), 6);
    let mut modal = modal;
    modal.focused_ordinal = 4;
    assert_eq!(modal.focused_widget_id(), WidgetId::ModalGeneratePasscode);
}
