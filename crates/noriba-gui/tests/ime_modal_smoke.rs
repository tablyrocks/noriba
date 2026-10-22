#![cfg(target_os = "windows")]

use noriba_gallery::primitives::CompositionSnapshot;
use noriba_gui::state::app_state::AppState;
use noriba_gui::state::modal::Modal;

#[test]
fn ime_composition_reaches_modal_text_field() {
    let (mut state, _pid) = AppState::seeded();
    state.modal_stack.push(Modal::new_project());
    if let Some(m) = state.modal_stack.last_mut()
        && let Some(tf) = m.text_field_mut()
    {
        tf.on_composition_update(&CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        assert!(tf.ime.is_some());
        assert_eq!(tf.text, "");
    }
}

#[test]
fn ime_commit_appends_and_clears_snapshot() {
    let (mut state, _pid) = AppState::seeded();
    state.modal_stack.push(Modal::new_project());
    if let Some(m) = state.modal_stack.last_mut()
        && let Some(tf) = m.text_field_mut()
    {
        tf.on_composition_update(&CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        tf.on_composition_commit("あ");
        assert_eq!(tf.text, "あ");
        assert!(tf.ime.is_none());
    }
}

#[test]
fn ime_cancel_on_focus_move_discards_composition() {
    let (mut state, _pid) = AppState::seeded();
    state.modal_stack.push(Modal::new_project());
    if let Some(m) = state.modal_stack.last_mut()
        && let Some(tf) = m.text_field_mut()
    {
        tf.on_composition_update(&CompositionSnapshot {
            text: "あ".into(),
            attrs: vec![],
            cursor_wchar: 1,
        });
        tf.on_composition_cancel();
        assert!(tf.ime.is_none());
        assert_eq!(tf.text, "");
    }
}

/// v0.5.17: the IME messages of the main window reach the remote reply field
/// through the real `wnd_proc` -> `Runner` (IMM32 read through the
/// `ImeReader` seam): the preedit shows in the field, the commit lands in it,
/// and nothing reaches a shell or the remote terminal.
#[test]
fn wm_ime_composition_reaches_the_remote_input_field() {
    use noriba_gui::app::App;
    use noriba_gui::dispatch::{RemoteInputAction, WidgetAction};
    use noriba_gui::widget_id::WidgetId;
    use noriba_gui::window::test_synth::{FakeImeReader, install_handler_for_test};
    use noriba_gui::window::{Runner, Window, override_ime_reader_for_test};
    use windows::Win32::UI::Input::Ime::{GCS_COMPSTR, GCS_RESULTSTR};
    use windows::Win32::UI::WindowsAndMessaging::{
        WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_PAINT,
    };

    let window = Window::create_test_with_real_proc().expect("real-proc test window");
    let mut app = App::new_test_app_on(window, Default::default(), Vec::new()).expect("test app");
    let (_local, fake) = app.test_seed_fake_session_inactive();
    let pid = app.state().active_project.expect("seeded project");
    let rid = app.test_seed_remote_terminal(pid, 80, 24, b"$ ");
    app.test_record_remote_input_sends(true);
    app.dispatch(WidgetAction::RemoteInput(RemoteInputAction::Toggle(rid)));
    assert_eq!(app.focused_widget(), WidgetId::RemoteInputField);
    let mut h = install_handler_for_test(window, Runner::new(app));
    // A frame lays the field out (its rect comes from the widget tree).
    h.send(WM_PAINT, 0, 0);

    let field = |h: &noriba_gui::window::test_synth::HandlerHarness<Runner>| {
        h.handler()
            .app()
            .state()
            .remote_input
            .as_ref()
            .expect("panel open")
            .field
            .clone()
    };

    h.send(WM_IME_STARTCOMPOSITION, 0, 0);
    {
        let _ime = override_ime_reader_for_test(Box::new(FakeImeReader {
            comp: Some("ぷっしゅ".into()),
            cursor: 4,
            ..Default::default()
        }));
        h.send(WM_IME_COMPOSITION, 0, GCS_COMPSTR.0 as isize);
    }
    let f = field(&h);
    assert_eq!(f.ime.as_ref().map(|i| i.text.as_str()), Some("ぷっしゅ"));
    assert!(f.text.is_empty());
    assert!(f.rect.width > 0.0, "the field was laid out");
    // The IME anchors under the field's caret, not at the terminal cursor.
    let app = h.handler().app();
    let caret = app.focused_text_field_rect_px().expect("field caret");
    assert_eq!(
        app.ime_anchor_px(),
        (
            caret.x.round() as i32,
            (caret.y + caret.height).round() as i32
        )
    );
    assert!(app.composition().is_none(), "no terminal preedit");

    {
        let _ime = override_ime_reader_for_test(Box::new(FakeImeReader {
            result: Some("プッシュ".into()),
            ..Default::default()
        }));
        h.send(WM_IME_COMPOSITION, 0, GCS_RESULTSTR.0 as isize);
    }
    h.send(WM_IME_ENDCOMPOSITION, 0, 0);
    let f = field(&h);
    assert_eq!(f.text, "プッシュ");
    assert!(f.ime.is_none());
    assert!(h.handler().app().test_remote_input_sends().is_empty());
    assert!(fake.lock().unwrap().outgoing().is_empty());
}
