//! #354: the OS IME is off while the project modal's passcode field has the focus.

use noriba_gallery::primitives::KeyMods;

use crate::app::App;
use crate::dispatch::WidgetAction;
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

fn click_passcode_field(app: &mut App) {
    app.dispatch(WidgetAction::ModalFocusPasscodeField);
}

#[test]
fn clicking_the_passcode_field_turns_the_ime_off_and_the_name_field_back_on() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    assert!(!app.test_ime_off_applied());
    click_passcode_field(&mut app);
    assert!(app.test_ime_off_applied());
    app.dispatch(WidgetAction::ModalFocusTextField);
    assert!(!app.test_ime_off_applied());
}

#[test]
fn tab_and_shift_tab_turn_the_ime_off_and_on() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    let tab = KeyMods::default();
    let shift = KeyMods {
        shift: true,
        ..Default::default()
    };
    app.dispatch_key_maybe_modal(0x09, tab, None);
    assert!(app.test_ime_off_applied(), "passcode field");
    app.dispatch_key_maybe_modal(0x09, tab, None);
    assert!(!app.test_ime_off_applied(), "Create button");
    app.dispatch_key_maybe_modal(0x09, shift, None);
    assert!(app.test_ime_off_applied(), "back on the passcode field");
}

#[test]
fn closing_the_modal_on_the_passcode_field_turns_the_ime_back_on() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    click_passcode_field(&mut app);
    assert!(app.test_ime_off_applied());
    app.close_top_modal_cancel();
    for _ in 0..100 {
        app.drive_modal_animation();
        if app.state().modal_stack.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.state().modal_stack.is_empty());
    assert!(!app.test_ime_off_applied());
}

#[test]
fn the_rename_modal_behaves_the_same() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::rename_project(
        ProjectId::new(),
        "p",
        &ProjectPasscode::None,
    ));
    click_passcode_field(&mut app);
    assert!(app.test_ime_off_applied());
}

#[test]
fn a_modal_stacked_over_the_passcode_field_hands_the_ime_state_back_when_it_closes() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    click_passcode_field(&mut app);
    assert!(app.test_ime_off_applied());
    app.push_modal(Modal::exit_app(1));
    assert!(
        !app.test_ime_off_applied(),
        "the stacked modal allows the IME"
    );
    // Mirror the real close: pop, then restore the saved focus.
    app.remove_modal_at(1);
    assert!(app.test_ime_off_applied(), "back on the passcode field");
}

/// A native modal window made or replaced after the stack changed starts
/// with the default input context; `on_modal_surfaces_changed` must take it
/// away again while the passcode field has the focus.
#[cfg(target_os = "windows")]
#[test]
fn modal_surfaces_changing_reapplies_the_ime_state_to_the_top_window() {
    use windows::Win32::UI::Input::Ime::{ImmGetContext, ImmReleaseContext};

    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    click_passcode_field(&mut app);
    assert!(app.test_ime_off_applied());
    // What a replaced window looks like: the default context is back.
    app.window().set_ime_allowed(true);
    app.on_modal_surfaces_changed();
    let hwnd = app.window().modal_surface_hwnd(0).expect("native modal");
    let himc = unsafe { ImmGetContext(hwnd) };
    let has_context = !himc.is_invalid();
    if has_context {
        unsafe {
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }
    assert!(
        !has_context,
        "the passcode field's window has no IME context"
    );
}
