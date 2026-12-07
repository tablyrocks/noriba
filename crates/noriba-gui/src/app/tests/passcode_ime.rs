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

fn focused_field_text_and_ime(app: &App) -> (String, bool) {
    let tf = app
        .state()
        .modal_stack
        .last()
        .unwrap()
        .text_field()
        .unwrap();
    (tf.text.clone(), tf.ime.is_some())
}

// The click path is already covered by the "no focused field" arms; the Tab tests below pin the guards.
#[test]
fn an_ime_composition_on_a_clicked_passcode_field_is_dropped() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    click_passcode_field(&mut app);
    app.on_widget_ime_composition("あ".into(), vec![], 1);
    assert_eq!(focused_field_text_and_ime(&app), (String::new(), false));
}

#[test]
fn an_ime_composition_on_a_tabbed_passcode_field_is_dropped() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    app.dispatch_key_maybe_modal(0x09, KeyMods::default(), None);
    app.on_widget_ime_composition("あ".into(), vec![], 1);
    assert_eq!(focused_field_text_and_ime(&app), (String::new(), false));
}

// The click path is already covered by the "no focused field" arms; the Tab tests below pin the guards.
#[test]
fn an_ime_commit_on_the_passcode_field_is_dropped_and_reaches_no_terminal() {
    let mut app = App::new_test_app().unwrap();
    let (_tid, fake) = app.test_seed_fake_session();
    let before = fake.lock().unwrap().outgoing().to_vec();
    app.push_modal(Modal::new_project());
    click_passcode_field(&mut app);
    app.on_widget_ime_result("あ".into());
    assert_eq!(focused_field_text_and_ime(&app), (String::new(), false));
    assert_eq!(fake.lock().unwrap().outgoing().to_vec(), before);
}

#[test]
fn direct_typing_still_fills_the_passcode_field() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    click_passcode_field(&mut app);
    app.dispatch_key_maybe_modal(0, KeyMods::default(), Some('a'));
    app.dispatch_key_maybe_modal(0, KeyMods::default(), Some('b'));
    assert_eq!(focused_field_text_and_ime(&app).0, "ab");
}

#[test]
fn the_name_field_still_takes_ime_input() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    app.on_widget_ime_result("あ".into());
    assert_eq!(focused_field_text_and_ime(&app).0, "あ");
}

fn tab_to_the_passcode_field(app: &mut App) {
    app.push_modal(Modal::new_project());
    app.dispatch_key_maybe_modal(0x09, KeyMods::default(), None);
    assert!(app.test_ime_off_applied());
}

#[test]
fn an_ime_commit_on_a_tabbed_passcode_field_is_dropped() {
    let mut app = App::new_test_app().unwrap();
    tab_to_the_passcode_field(&mut app);
    app.on_widget_ime_result("あ".into());
    assert_eq!(focused_field_text_and_ime(&app), (String::new(), false));
}

#[test]
fn a_terminal_preedit_is_not_started_behind_the_passcode_field() {
    let mut app = App::new_test_app().unwrap();
    let (_tid, _fake) = app.test_seed_fake_session();
    tab_to_the_passcode_field(&mut app);
    app.update_composition("い".into(), vec![], 1);
    assert!(app.composition().is_none());
}

#[test]
fn a_commit_behind_the_passcode_field_reaches_no_terminal() {
    let mut app = App::new_test_app().unwrap();
    let (_tid, fake) = app.test_seed_fake_session();
    let before = fake.lock().unwrap().outgoing().to_vec();
    tab_to_the_passcode_field(&mut app);
    app.commit_composition("う".into());
    assert_eq!(fake.lock().unwrap().outgoing().to_vec(), before);
}

#[test]
fn ending_a_composition_on_the_passcode_field_drops_its_preedit() {
    use noriba_gallery::primitives::CompositionSnapshot;

    let mut app = App::new_test_app().unwrap();
    tab_to_the_passcode_field(&mut app);
    app.state_mut()
        .modal_stack
        .last_mut()
        .unwrap()
        .text_field_mut()
        .unwrap()
        .on_composition_update(&CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
    assert!(focused_field_text_and_ime(&app).1, "preedit seeded");
    // A stale terminal preedit, set directly (the guarded entry points refuse it).
    app.composition = Some(crate::app::CompositionState::new(
        "い".into(),
        Vec::new(),
        1,
    ));
    app.on_widget_ime_end();
    assert_eq!(focused_field_text_and_ime(&app), (String::new(), false));
    assert!(app.composition().is_none());
}

/// Click the passcode field, then Shift+Tab: the ordinal is 0 again but `focused_widget` is still `ModalPasscodeField`.
fn click_passcode_then_shift_tab(app: &mut App) {
    app.push_modal(Modal::new_project());
    click_passcode_field(app);
    let shift = KeyMods {
        shift: true,
        ..Default::default()
    };
    app.dispatch_key_maybe_modal(0x09, shift, None);
    assert!(!app.test_ime_off_applied(), "name field again");
}

#[test]
fn a_click_on_the_passcode_field_then_shift_tab_lets_the_name_field_take_an_ime_commit() {
    let mut app = App::new_test_app().unwrap();
    click_passcode_then_shift_tab(&mut app);
    app.on_widget_ime_result("きょう".into());
    assert_eq!(focused_field_text_and_ime(&app).0, "きょう");
}

#[test]
fn a_click_on_the_passcode_field_then_shift_tab_shows_a_preedit_in_the_name_field() {
    let mut app = App::new_test_app().unwrap();
    click_passcode_then_shift_tab(&mut app);
    app.on_widget_ime_composition("き".into(), vec![], 1);
    assert_eq!(focused_field_text_and_ime(&app), (String::new(), true));
}

#[test]
fn a_click_on_the_passcode_field_then_shift_tab_anchors_the_candidate_window_at_the_name_field() {
    let mut app = App::new_test_app().unwrap();
    click_passcode_then_shift_tab(&mut app);
    assert!(app.focused_text_field_rect_px().is_some());
}

#[test]
fn the_passcode_field_still_drops_ime_input_after_a_click_then_tab_shift_tab() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    click_passcode_field(&mut app);
    app.dispatch_key_maybe_modal(0x09, KeyMods::default(), None);
    app.dispatch_key_maybe_modal(
        0x09,
        KeyMods {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert!(app.test_ime_off_applied(), "on the passcode field");
    app.on_widget_ime_result("あ".into());
    assert_eq!(focused_field_text_and_ime(&app), (String::new(), false));
}

fn name_field_preedit(app: &App) -> bool {
    focused_field_text_and_ime(app).1
}

#[test]
fn clicking_the_passcode_field_again_drops_a_live_name_field_preedit() {
    let mut app = App::new_test_app().unwrap();
    click_passcode_then_shift_tab(&mut app);
    app.on_widget_ime_composition("き".into(), vec![], 1);
    assert!(name_field_preedit(&app), "preedit seeded");
    click_passcode_field(&mut app);
    assert!(app.test_ime_off_applied());
    // Back on the name field (ordinal 0) to read its state.
    app.dispatch_key_maybe_modal(
        0x09,
        KeyMods {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert!(!name_field_preedit(&app), "stale name-field preedit");
}

#[test]
fn no_stale_marked_text_is_reported_after_the_passcode_field_was_visited() {
    let mut app = App::new_test_app().unwrap();
    click_passcode_then_shift_tab(&mut app);
    app.on_widget_ime_composition("き".into(), vec![], 1);
    click_passcode_field(&mut app);
    app.dispatch_key_maybe_modal(
        0x09,
        KeyMods {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(app.ime_marked_utf16_len(), None);
    assert_eq!(focused_field_text_and_ime(&app).0, "");
}

#[test]
fn tabbing_from_a_composing_name_field_to_the_passcode_field_drops_the_preedit() {
    let mut app = App::new_test_app().unwrap();
    app.push_modal(Modal::new_project());
    app.on_widget_ime_composition("き".into(), vec![], 1);
    assert!(name_field_preedit(&app), "preedit seeded");
    app.dispatch_key_maybe_modal(0x09, KeyMods::default(), None);
    assert!(app.test_ime_off_applied());
    app.dispatch_key_maybe_modal(
        0x09,
        KeyMods {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert!(!name_field_preedit(&app), "stale name-field preedit");
}

/// Pins `set_focused_widget` leaving `ModalPasscodeField`.
#[test]
fn leaving_the_clicked_passcode_widget_drops_a_name_field_preedit() {
    let mut app = App::new_test_app().unwrap();
    click_passcode_then_shift_tab(&mut app);
    app.on_widget_ime_composition("き".into(), vec![], 1);
    assert!(name_field_preedit(&app), "preedit seeded");
    app.dispatch(WidgetAction::ModalFocusTextField);
    assert!(!name_field_preedit(&app), "preedit dropped on the move");
}
