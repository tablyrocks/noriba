//! An open ShellPicker follows profile detection: it shows "Detecting..."
//! while a scan runs and promotes to the detected profiles (with a native
//! window of the new size) the moment the scan completes (spec §3 #7, §6.2).

use std::sync::mpsc;

use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::app::App;
use noriba_gui::state::modal::ModalForm;
use noriba_gui::widget_id::WidgetId;

/// A shell this OS can run (`or_platform_default` keeps it, the picker
/// offers it): PowerShell 7 on Windows, the login shell on macOS.
fn local_shell() -> PersistedShellChoice {
    if cfg!(target_os = "windows") {
        PersistedShellChoice::PowerShell7
    } else {
        PersistedShellChoice::LoginShell
    }
}

/// Three profiles on a shell this OS can run (so the picker offers them).
fn detected() -> Vec<Profile> {
    vec![
        Profile::new_agent("Claude Code", local_shell(), "claude"),
        Profile::new_agent("Codex CLI", local_shell(), "codex"),
        Profile::new_plain_shell("Plain shell", local_shell()),
    ]
}

/// (profiles shown, detecting flag) of the top modal, which must be a picker.
fn picker_view(app: &App) -> (Vec<Profile>, bool) {
    match &app.modal_stack().last().expect("a modal is open").form {
        ModalForm::ShellPicker {
            profiles,
            detecting,
            ..
        } => (profiles.clone(), *detecting),
        _ => panic!("top modal is not the shell picker"),
    }
}

#[test]
fn picker_opened_during_detection_promotes_when_the_scan_completes() {
    let mut app = App::new_test_app().expect("test app");
    let (tx, rx) = mpsc::channel();
    app.profile_detect_rx = Some(rx);
    app.state_mut().detecting_profiles = true;
    app.settings.profiles = Vec::new();

    app.push_shell_picker_modal();
    let (shown, detecting) = picker_view(&app);
    assert!(shown.is_empty());
    assert!(detecting, "the picker opens in its scanning state");
    let ids_before = app.test_modal_surface_ids();
    let height_before = app.modal_stack().last().unwrap().desired_size().1;

    tx.send(detected()).expect("send detected profiles");
    app.drain_profile_detection();

    let (shown, detecting) = picker_view(&app);
    assert_eq!(
        shown.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        vec!["Claude Code", "Codex CLI", "Plain shell"]
    );
    assert!(!detecting, "scanning state cleared");
    assert_eq!(app.modal_stack().len(), 1, "the same picker stays open");
    let height_after = app.modal_stack().last().unwrap().desired_size().1;
    assert!(
        height_after > height_before,
        "the picker grows to fit the list: {height_before} -> {height_after}"
    );
    assert_ne!(
        app.test_modal_surface_ids().last(),
        ids_before.last(),
        "a fresh native surface is declared so the window takes the new size"
    );
    assert_eq!(
        app.state().focused_widget,
        WidgetId::ShellPickerButton(0),
        "focus lands on the first profile"
    );
}

#[test]
fn redetect_marks_the_open_picker_as_detecting_until_the_scan_completes() {
    let mut app = App::new_test_app().expect("test app");
    app.state_mut().detecting_profiles = false;
    app.profile_detect_rx = None;
    let existing = Profile::new_agent("My Agent", local_shell(), "mine");
    app.settings.profiles = vec![existing.clone()];
    app.push_shell_picker_modal();
    assert!(!picker_view(&app).1);

    // `R` in the picker.
    app.trigger_profile_detection(true);
    assert!(app.state().detecting_profiles);
    assert!(
        picker_view(&app).1,
        "the open picker shows the scanning state"
    );
    let ids_before = app.test_modal_surface_ids();

    // Finish the scan deterministically through an injected channel (the
    // worker thread the trigger started reports into a receiver we dropped).
    let (tx, rx) = mpsc::channel();
    app.profile_detect_rx = Some(rx);
    tx.send(detected()).expect("send detected profiles");
    app.drain_profile_detection();

    let (shown, detecting) = picker_view(&app);
    assert!(!detecting);
    assert_eq!(shown.len(), 4, "custom profile kept, 3 detected appended");
    assert_eq!(shown[0], existing);
    assert_ne!(app.test_modal_surface_ids().last(), ids_before.last());
}

#[test]
fn a_lost_worker_clears_the_scanning_state_of_the_open_picker() {
    let mut app = App::new_test_app().expect("test app");
    let (tx, rx) = mpsc::channel::<Vec<Profile>>();
    app.profile_detect_rx = Some(rx);
    app.state_mut().detecting_profiles = true;
    app.settings.profiles = Vec::new();
    app.push_shell_picker_modal();
    assert!(picker_view(&app).1);

    drop(tx);
    app.drain_profile_detection();

    assert!(!app.state().detecting_profiles);
    assert!(!picker_view(&app).1, "no scan is running any more");
    assert_eq!(app.modal_stack().len(), 1);
}
