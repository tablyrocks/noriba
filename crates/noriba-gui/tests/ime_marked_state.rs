//! `App::ime_marked_utf16_len` / `ime_caret_rect_px` and the
//! `begin_composition` modal guard (spec §4.3).
//! macOS answers `hasMarkedText` / `markedRange` /
//! `firstRectForCharacterRange:` from these accessors, so they must track
//! whichever widget the IME is composing into — the terminal's
//! `App.composition` or a modal `TextField`'s `tf.ime` — and must never
//! report a composition that no widget is showing.

use std::thread;
use std::time::Duration;

use noriba_gui::app::App;
use noriba_gui::state::modal::Modal;
use noriba_gui::widget_id::WidgetId;

fn app_with_session() -> App {
    let mut app = App::new_test_app().expect("test app");
    let _ = app.test_seed_fake_session();
    app
}

#[test]
fn idle_app_has_no_marked_text() {
    let app = app_with_session();
    assert_eq!(app.ime_marked_utf16_len(), None);
    assert!(app.composition().is_none());
}

#[test]
fn terminal_preedit_length_is_utf16() {
    let mut app = app_with_session();
    app.begin_composition();
    // An empty preedit (IME started, nothing typed yet) is not marked text.
    assert_eq!(app.ime_marked_utf16_len(), None);

    app.on_widget_ime_composition("にほん".into(), vec![0; 3], 3);
    assert_eq!(app.ime_marked_utf16_len(), Some(3));
    // Astral scalars count as surrogate pairs, like NSRange.
    app.on_widget_ime_composition("𩸽定食".into(), vec![0; 4], 4);
    assert_eq!(app.ime_marked_utf16_len(), Some(4));

    app.on_widget_ime_result("𩸽定食".into());
    assert_eq!(app.ime_marked_utf16_len(), None);
}

#[test]
fn terminal_caret_rect_is_the_cursor_cell() {
    let app = app_with_session();
    let (x, y) = app.cursor_pixel_pos();
    let (cw, ch) = app.cell_size_dip();
    let z = app.present_scale();
    assert_eq!(
        app.ime_caret_rect_px(),
        (x, y, (cw * z) as i32, (ch * z) as i32)
    );
}

#[test]
fn modal_text_field_preedit_is_read_from_the_text_field() {
    let mut app = app_with_session();
    app.push_modal(Modal::new_project());
    assert_eq!(app.focused_widget(), WidgetId::ModalTextField);

    // Modal guard: no terminal composition while a modal is up.
    app.begin_composition();
    assert!(app.composition().is_none());

    app.on_widget_ime_composition("あい".into(), vec![0; 2], 2);
    assert_eq!(app.ime_marked_utf16_len(), Some(2));
    assert!(app.composition().is_none());
    let (_, _, w, h) = app.ime_caret_rect_px();
    assert!(w >= 1 && h > 0, "text field caret rect must be non-empty");

    app.on_widget_ime_result("愛".into());
    assert_eq!(app.ime_marked_utf16_len(), None);
    let typed = app.modal_stack()[0].text_field().map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some("愛"));
}

#[test]
fn no_phantom_composition_after_a_modal_closes() {
    let mut app = app_with_session();
    app.push_modal(Modal::new_project());
    app.begin_composition();
    app.on_widget_ime_composition("あ".into(), vec![0], 1);
    assert_eq!(app.ime_marked_utf16_len(), Some(1));

    app.close_top_modal_cancel();
    // The Closing fade is wall-clock driven (100 ms).
    thread::sleep(Duration::from_millis(150));
    app.drive_modal_animation();
    assert!(app.modal_stack().is_empty());
    assert_eq!(app.focused_widget(), WidgetId::MainTerminal);

    assert_eq!(app.ime_marked_utf16_len(), None);
    assert!(app.composition().is_none());
}

#[test]
fn terminal_composition_keeps_only_well_formed_clauses() {
    let mut app = app_with_session();
    app.begin_composition();
    app.on_widget_ime_composition_with_clauses(
        "変換候補".into(),
        vec![1, 1, 2, 2],
        vec![0, 2, 4],
        2,
    );
    let state = app.composition().expect("terminal composition");
    assert_eq!(state.clauses, vec![0, 2, 4]);
    assert_eq!(state.attrs, vec![1, 1, 2, 2]);

    // A malformed table degrades to "no clauses", never a partial one.
    app.on_widget_ime_composition_with_clauses(
        "変換候補".into(),
        vec![1, 1, 2, 2],
        vec![0, 3, 2, 4],
        2,
    );
    assert!(
        app.composition()
            .expect("still composing")
            .clauses
            .is_empty()
    );

    // The clause-less entry point stays clause-less.
    app.on_widget_ime_composition("変換".into(), vec![1, 1], 2);
    assert!(
        app.composition()
            .expect("still composing")
            .clauses
            .is_empty()
    );
}
