//! #357 Task 27b: the dialog's own name check folds names the way the commit and the messaging key do
//! (trim + NFC + Unicode lowercase), so Save, its reason line and the commit agree.

use super::*;
use crate::state::project::ProjectPasscode;

const VIEWPORT: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1280.0,
    height: 800.0,
};

/// "Café" in NFC, and spellings of it that only a Unicode-aware comparison sees as the same name.
const NFC: &str = "Caf\u{e9}";
const CLASHES: [&str; 3] = ["CAF\u{c9}", "cafe\u{301}", "  CAFE\u{301}\t"];

fn project(name: &str) -> Project {
    let mut p = Project::default_seed();
    p.id = ProjectId::new();
    p.name = name.to_string();
    p
}

fn error_line(modal: &mut Modal, projects: &[Project]) -> Option<String> {
    match modal.build_form_view(projects, VIEWPORT) {
        ModalFormView::NameEntry { error_text, .. } => error_text,
        _ => panic!("name entry"),
    }
}

fn set_name(modal: &mut Modal, name: &str) {
    match &mut modal.form {
        ModalForm::NewProject { text_field, .. } | ModalForm::RenameProject { text_field, .. } => {
            text_field.text = name.to_string();
        }
        _ => panic!("not a project dialog"),
    }
}

#[test]
fn a_unicode_only_collision_disables_save_and_shows_the_reason_in_the_new_project_dialog() {
    let projects = vec![project(NFC)];
    for clash in CLASHES {
        let mut modal = Modal::new_project();
        set_name(&mut modal, clash);
        assert!(!modal.primary_enabled(&projects), "{clash:?}");
        assert_eq!(
            error_line(&mut modal, &projects).as_deref(),
            Some(NAME_EXISTS),
            "{clash:?}"
        );
    }
    let mut near = Modal::new_project();
    set_name(&mut near, "Cafe");
    assert!(near.primary_enabled(&projects), "'Cafe' is another name");
    assert_eq!(error_line(&mut near, &projects), None);
}

#[test]
fn a_unicode_only_collision_disables_save_and_shows_the_reason_in_the_rename_dialog() {
    let projects = vec![project(NFC), project("Other")];
    let other = projects[1].id;
    for clash in CLASHES {
        let mut modal = Modal::rename_project(other, "Other", &ProjectPasscode::None);
        set_name(&mut modal, clash);
        assert!(!modal.primary_enabled(&projects), "{clash:?}");
        assert_eq!(
            error_line(&mut modal, &projects).as_deref(),
            Some(NAME_EXISTS),
            "{clash:?}"
        );
    }
}

#[test]
fn the_rename_dialog_of_a_colliding_project_keeps_save_off_and_says_messaging_stays_off() {
    // Two projects made by an older version: one name, two Unicode forms.
    let projects = vec![project(NFC), project("CAFE\u{301}")];
    let own = projects[1].id;
    let mut modal = Modal::rename_project(own, "CAFE\u{301}", &ProjectPasscode::None);
    assert!(
        !modal.primary_enabled(&projects),
        "the name must change first"
    );
    let line = error_line(&mut modal, &projects).expect("a reason");
    assert_eq!(line, OWN_NAME_COLLIDES);
    assert!(line.contains("messaging stays off"), "{line}");
    // A different name ends the collision: Save is on and the line is gone.
    set_name(&mut modal, "Brasserie");
    assert!(modal.primary_enabled(&projects));
    assert_eq!(error_line(&mut modal, &projects), None);
    // A typed name that merely collides with a third project gets the plain reason.
    set_name(&mut modal, NFC);
    assert_eq!(
        error_line(&mut modal, &projects).as_deref(),
        Some(NAME_EXISTS)
    );
}

#[test]
fn the_dialog_and_the_app_state_use_the_one_comparison() {
    let (mut state, _seed) = crate::state::app_state::AppState::seeded();
    state.add_project(NFC.into());
    for clash in CLASHES {
        assert!(state.project_name_conflict(clash, None), "{clash:?}");
        assert!(name_conflicts(&state.projects, clash, None), "{clash:?}");
    }
}
