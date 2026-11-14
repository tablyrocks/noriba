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
    // #169: an https link whose text is its target opens in noriba's browser
    // (the default), never through the OS opener.
    app.on_viewer_message(
        r#"{"kind":"link","href":"https://example.com/x","text":"https://example.com/x","source":"markdown"}"#,
    );
    app.on_viewer_message(r#"{"kind":"link","href":"javascript:alert(1)"}"#);
    app.on_viewer_message(r#"{"kind":"link","href":"file:///etc/passwd"}"#);
    app.on_viewer_message(r##"{"kind":"link","href":"#section"}"##);
    assert_eq!(
        app.state()
            .browser
            .get(tid)
            .map(|b| b.url.as_str().to_owned()),
        Some("https://example.com/x".to_string())
    );
    assert!(app.window().test_opened_urls().is_empty());
    assert!(app.modal_stack().is_empty());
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
fn a_url_refused_at_the_sink_records_nothing() {
    #[cfg(target_os = "macos")]
    crate::platform::macos::side_effects::record_for_test(true);
    let (mut app, _) = app_with_viewer("/w/x.md");
    app.on_viewer_message(r#"{"kind":"link","href":"https://a b/x"}"#);
    app.on_viewer_message(r#"{"kind":"link","href":"https://"}"#);
    app.on_viewer_message(r#"{"kind":"link","href":"https://a\"b"}"#);
    assert!(app.window().test_opened_urls().is_empty());
    #[cfg(target_os = "macos")]
    crate::platform::macos::side_effects::record_for_test(false);
}

#[test]
fn percent_encoded_relative_links_open_and_dotdot_stays_refused() {
    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("a.md");
    std::fs::write(&doc, "x").unwrap();
    std::fs::write(dir.path().join("my doc.md"), "y").unwrap();
    std::fs::write(dir.path().join("設計.md"), "z").unwrap();
    let outside = dir.path().parent().unwrap().join("outside.md");
    std::fs::write(&outside, "o").unwrap();
    let (mut app, tid) = app_with_viewer(doc.to_str().unwrap());
    let path = |app: &App| app.state().viewer.get(tid).unwrap().path.clone();
    app.on_viewer_message(r#"{"kind":"link","href":"my%20doc.md#top"}"#);
    assert_eq!(path(&app), dir.path().join("my doc.md"));
    app.on_viewer_message(r#"{"kind":"link","href":"%E8%A8%AD%E8%A8%88.md"}"#);
    assert_eq!(path(&app), dir.path().join("設計.md"));
    app.on_viewer_message(r#"{"kind":"link","href":"%2E%2E/outside.md"}"#);
    assert_eq!(path(&app), dir.path().join("設計.md"));
    app.on_viewer_message(r#"{"kind":"link","href":"%FF.md"}"#);
    assert_eq!(path(&app), dir.path().join("設計.md"));
    std::fs::remove_file(outside).ok();
}

#[test]
fn scroll_is_remembered_and_focus_terminal_moves_focus() {
    let (mut app, tid) = app_with_viewer("/w/x.md");
    app.set_viewer_focused(true);
    let v = app.state().viewer.get(tid).unwrap().version;
    app.on_viewer_message(&format!(
        r#"{{"kind":"scroll","ratio":0.42,"version":{v}}}"#
    ));
    assert!((app.state().viewer.get(tid).unwrap().scroll - 0.42).abs() < 1e-6);
    app.on_viewer_message(r#"{"kind":"focus-terminal"}"#);
    assert!(!app.test_viewer_focused());
}

/// A scroll carries the version of the document the page showed; one for
/// another document (another terminal's, an older version, or the empty
/// loading page) never lands on the active viewer.
#[test]
fn a_scroll_for_another_document_version_is_ignored() {
    let (mut app, tid) = app_with_viewer("/w/x.md");
    let v = app.state().viewer.get(tid).unwrap().version;
    let scroll = |app: &App| app.state().viewer.get(tid).unwrap().scroll;
    app.on_viewer_message(&format!(
        r#"{{"kind":"scroll","ratio":0.7,"version":{}}}"#,
        v + 100
    ));
    assert_eq!(scroll(&app), 0.0, "another version");
    app.on_viewer_message(r#"{"kind":"scroll","ratio":0.7}"#);
    app.on_viewer_message(r#"{"kind":"scroll","ratio":0.7,"version":null}"#);
    assert_eq!(scroll(&app), 0.0, "no version");
    app.on_viewer_message(&format!(r#"{{"kind":"scroll","ratio":0.7,"version":{v}}}"#));
    assert!((scroll(&app) - 0.7).abs() < 1e-6, "its own version");
}

/// v0.5.14: the lines on screen follow the same version gate as the ratio.
#[test]
fn scroll_lines_for_another_version_are_ignored() {
    let (mut app, tid) = app_with_viewer("/w/x.md");
    let v = app.state().viewer.get(tid).unwrap().version;
    let lines = |app: &App| app.state().viewer.get(tid).unwrap().lines_on_screen;
    app.on_viewer_message(&format!(
        r#"{{"kind":"scroll","ratio":0.7,"version":{},"first_line":3,"last_line":9}}"#,
        v + 100
    ));
    assert_eq!(lines(&app), None, "another version");
    app.on_viewer_message(r#"{"kind":"scroll","ratio":0.7,"first_line":3,"last_line":9}"#);
    assert_eq!(lines(&app), None, "no version");
    app.on_viewer_message(&format!(
        r#"{{"kind":"scroll","ratio":0.7,"version":{v},"first_line":3,"last_line":9}}"#
    ));
    assert_eq!(lines(&app), Some((3, 9)), "its own version");
}

#[test]
fn malformed_messages_are_ignored() {
    let (mut app, _) = app_with_viewer("/w/x.md");
    app.on_viewer_message("{not json");
    app.on_viewer_message(r#"{"kind":"evil"}"#);
}
