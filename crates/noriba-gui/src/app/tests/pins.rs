//! #446 prototype: pins from the CLI and clicks in the pins pane.

use noriba_viewer::protocol::IpcRequest;

use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::state::ids::TerminalId;
use crate::state::modal::ModalForm;
use crate::state::shell_choice::available_picker_shells;

fn two_terminals() -> (App, TerminalId, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    app.enable_fake_spawn_for_test();
    let shell = available_picker_shells()[0].shell;
    let first = app.spawn_terminal(shell).expect("fake terminal");
    let second = app.spawn_terminal(shell).expect("fake terminal");
    (app, first, second)
}

fn pin(app: &mut App, tid: TerminalId, text: &str) {
    let resp = app.handle_ipc_request(IpcRequest::PinAdd {
        terminal: tid.to_string(),
        text: text.into(),
    });
    assert!(resp.ok, "{resp:?}");
}

fn open_row(app: &mut App, shift: bool) {
    let rev = app.state().pins.rev();
    app.dispatch(WidgetAction::ListOpenRow {
        rev,
        index: 0,
        shift,
    });
}

#[test]
fn a_pin_leads_back_to_its_terminal_and_outlives_it() {
    let (mut app, first, second) = two_terminals();
    pin(&mut app, first, "decide A or B");
    app.set_active_terminal(second);
    open_row(&mut app, false);
    assert_eq!(app.state().active_terminal, Some(first));

    app.close_terminal(first);
    assert_eq!(app.state().pins.open().count(), 1);
    open_row(&mut app, false);
    app.flush_pending_notices();
    let top = app.modal_stack().last().map(|m| &m.form);
    assert!(
        matches!(top, Some(ModalForm::Notice { lines, .. }) if lines[0] == "decide A or B"),
        "the copy is shown"
    );
}

#[test]
fn the_check_button_takes_the_pin_off_the_list_and_types_nothing() {
    let (mut app, first, _) = two_terminals();
    pin(&mut app, first, "decide A or B");
    let rev = app.state().pins.rev();
    app.dispatch(WidgetAction::ListInsertRow { rev, index: 0 });
    assert_eq!(app.state().pins.open().count(), 0);
    for spawn in app.test_fake_spawns() {
        assert!(spawn.pty.lock().unwrap().outgoing().is_empty());
    }
}

#[test]
fn an_unknown_terminal_and_an_empty_text_are_refused() {
    let (mut app, first, _) = two_terminals();
    for (terminal, text) in [
        (TerminalId::new().to_string(), "x"),
        (first.to_string(), "  "),
    ] {
        let resp = app.handle_ipc_request(IpcRequest::PinAdd {
            terminal,
            text: text.into(),
        });
        assert!(!resp.ok);
    }
    assert_eq!(app.state().pins.open().count(), 0);
}

#[test]
fn a_long_copy_opens_whole_in_the_viewer() {
    let (mut app, first, second) = two_terminals();
    let dir = tempfile::tempdir().unwrap();
    app.state.pins = crate::state::pins::PinHub::load(dir.path().join("pins.json"));
    let text = (1..=40).map(|i| format!("line {i}\n")).collect::<String>();
    pin(&mut app, first, &text);
    app.close_terminal(first);
    app.set_active_terminal(second);
    open_row(&mut app, false);
    app.flush_pending_notices();
    assert!(app.modal_stack().is_empty());
    let shown = dir.path().join("pin-view.txt");
    assert_eq!(std::fs::read_to_string(&shown).unwrap(), text.trim());
    assert_eq!(app.state().viewer.get(second).unwrap().path, shown);
}

#[test]
fn a_cut_text_and_an_unreadable_file_are_told_to_the_caller() {
    let (mut app, first, _) = two_terminals();
    let add = |app: &mut App, text: String| {
        app.handle_ipc_request(IpcRequest::PinAdd {
            terminal: first.to_string(),
            text,
        })
    };
    let resp = add(&mut app, "a".repeat(5_000));
    assert!(resp.ok && resp.data.unwrap().contains("only the start"));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pins.json");
    std::fs::write(&path, "broken").unwrap();
    app.state.pins = crate::state::pins::PinHub::load(path);
    let resp = add(&mut app, "x".into());
    assert!(!resp.ok && resp.error.unwrap().contains("could not be read"));
}

#[test]
fn the_rail_button_folds_unfolds_and_opens_a_collapsed_sidebar() {
    let (mut app, first, _) = two_terminals();
    pin(&mut app, first, "x");
    app.dispatch(WidgetAction::TogglePins);
    assert!(app.state().pins.collapsed);
    app.toggle_sidebar();
    app.dispatch(WidgetAction::TogglePins);
    assert!(!app.state().sidebar_collapsed);
    assert!(!app.state().pins.collapsed);
}
