use noriba_config::settings::ClipboardSettings;
use noriba_viewer::quote::CopyFormat;

use crate::app::App;
use crate::state::ids::TerminalId;

fn app_with_viewer(path: &str) -> (App, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut().viewer.open(tid, path.into(), true);
    (app, tid)
}

fn clipboard(app: &App) -> Option<String> {
    app.window().read_clipboard_text()
}

#[test]
fn copy_uses_the_quote_format_relative_to_the_terminal_cwd() {
    let (mut app, tid) = app_with_viewer(if cfg!(windows) {
        r"C:\w\docs\d.md"
    } else {
        "/w/docs/d.md"
    });
    app.test_set_terminal_cwd(tid, if cfg!(windows) { r"C:\w" } else { "/w" });
    app.on_viewer_message(
        r#"{"kind":"copy","text":"a\nb","start_line":3,"end_line":4,"mode":"preview"}"#,
    );
    let expected = if cfg!(windows) {
        r#"docs\d.md:3-4 "a b""#
    } else {
        r#"docs/d.md:3-4 "a b""#
    };
    assert_eq!(clipboard(&app).as_deref(), Some(expected));
}

#[test]
fn plain_format_copies_the_text_as_is() {
    let (mut app, _) = app_with_viewer("/w/x.md");
    app.viewer_set_copy_format(CopyFormat::Plain);
    app.on_viewer_message(
        r#"{"kind":"copy","text":"a\nb","start_line":1,"end_line":2,"mode":"raw"}"#,
    );
    assert_eq!(clipboard(&app).as_deref(), Some("a\nb"));
}

#[test]
fn select_done_asks_the_page_to_copy_only_when_copy_on_select_is_on() {
    let (mut app, _) = app_with_viewer("/w/x.md");
    app.set_clipboard_settings(ClipboardSettings {
        copy_on_select: false,
        right_click_paste: false,
    });
    app.on_viewer_message(r#"{"kind":"select-done"}"#);
    assert_eq!(app.test_viewer_copy_request(), 0);
    app.set_clipboard_settings(ClipboardSettings {
        copy_on_select: true,
        right_click_paste: false,
    });
    app.on_viewer_message(r#"{"kind":"select-done"}"#);
    assert_eq!(app.test_viewer_copy_request(), 1);
}

#[test]
fn links_open_https_in_the_browser_and_md_in_the_viewer_and_nothing_else() {
    #[cfg(target_os = "macos")]
    crate::platform::macos::side_effects::record_for_test(true);
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("a.md");
    std::fs::write(&doc, "x").unwrap();
    std::fs::write(dir.path().join("b.md"), "y").unwrap();
    let (mut app, tid) = app_with_viewer(doc.to_str().unwrap());
    app.on_viewer_message(r#"{"kind":"link","href":"https://example.com/x"}"#);
    app.on_viewer_message(r#"{"kind":"link","href":"javascript:alert(1)"}"#);
    app.on_viewer_message(r#"{"kind":"link","href":"file:///etc/passwd"}"#);
    app.on_viewer_message(r##"{"kind":"link","href":"#section"}"##);
    assert_eq!(
        app.window().test_opened_urls(),
        vec!["https://example.com/x".to_string()]
    );
    #[cfg(target_os = "macos")]
    crate::platform::macos::side_effects::record_for_test(false);
    app.on_viewer_message(r#"{"kind":"link","href":"b.md"}"#);
    assert_eq!(
        app.state().viewer.get(tid).unwrap().path,
        dir.path().join("b.md")
    );
    app.on_viewer_message(r#"{"kind":"link","href":"../outside.md"}"#);
    assert_eq!(
        app.state().viewer.get(tid).unwrap().path,
        dir.path().join("b.md")
    );
}

#[test]
fn scroll_is_remembered_and_focus_terminal_moves_focus() {
    let (mut app, tid) = app_with_viewer("/w/x.md");
    app.set_viewer_focused(true);
    app.on_viewer_message(r#"{"kind":"scroll","ratio":0.42}"#);
    assert!((app.state().viewer.get(tid).unwrap().scroll - 0.42).abs() < 1e-6);
    app.on_viewer_message(r#"{"kind":"focus-terminal"}"#);
    assert!(!app.viewer_focused());
}

#[test]
fn malformed_messages_are_ignored() {
    let (mut app, _) = app_with_viewer("/w/x.md");
    app.on_viewer_message("{not json");
    app.on_viewer_message(r#"{"kind":"evil"}"#);
}
