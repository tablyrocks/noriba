//! #354: the OS IME is off while the project modal's passcode field has the focus.

use crate::state::ids::ProjectId;
use crate::state::modal::Modal;
use crate::state::project::ProjectPasscode;

#[test]
fn new_project_wants_the_ime_off_only_on_the_passcode_field() {
    let mut m = Modal::new_project();
    assert!(!m.wants_ime_off(), "name field");
    m.focus_next();
    assert!(m.wants_ime_off(), "passcode field");
    m.focus_next();
    assert!(!m.wants_ime_off(), "Create button");
    m.focus_prev();
    assert!(m.wants_ime_off(), "back on the passcode field");
}

#[test]
fn rename_project_wants_the_ime_off_on_the_passcode_field() {
    let mut m = Modal::rename_project(ProjectId::new(), "p", &ProjectPasscode::None);
    assert!(!m.wants_ime_off(), "name field");
    m.focus_next();
    assert!(m.wants_ime_off(), "passcode field");
    m.focus_next();
    assert!(!m.wants_ime_off(), "Save button");
    m.focus_prev();
    assert!(m.wants_ime_off(), "back on the passcode field");
}

#[test]
fn other_modals_never_want_the_ime_off() {
    let mut d = Modal::delete_project(ProjectId::new(), "p".to_string(), 0);
    d.focused_ordinal = 1;
    assert!(!d.wants_ime_off());
    let mut e = Modal::exit_app(1);
    e.focused_ordinal = 1;
    assert!(!e.wants_ime_off());
}
