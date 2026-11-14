//! #169 Task 11: where a clicked link goes (terminal text, OSC 8, Markdown,
//! PDF) and whether it asks first (spec §4 [link confirmation]).

use noriba_config::browser::OpenLinksIn;
use noriba_terminal::{LinkHit, LinkTarget};
use noriba_viewer::link::ExternalKind;

use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::state::ids::TerminalId;
use crate::state::modal::ModalForm;

fn app_with_viewer() -> (App, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, "/w/x.md".into(), true);
    (app, tid)
}

fn hit(url: &str, shown: Option<&str>) -> LinkHit {
    LinkHit {
        target: LinkTarget::Url(url.into()),
        spans: Vec::new(),
        shown: shown.map(str::to_owned),
    }
}

/// Lets the closing animation of the top modal finish, which runs the answer.
fn settle(app: &mut App) {
    for _ in 0..200 {
        app.drive_modal_animation();
        if app.state().modal_stack.is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the modal never closed");
}

fn opened(app: &App, tid: TerminalId) -> Option<String> {
    app.state()
        .browser
        .get(tid)
        .map(|b| b.url.as_str().to_owned())
}

fn top_form(app: &App) -> Option<&ModalForm> {
    app.modal_stack().last().map(|m| &m.form)
}

#[test]
fn a_scanned_terminal_url_opens_in_noriba_without_confirmation() {
    let (mut app, tid) = app_with_viewer();
    app.activate_link(tid, LinkTarget::Url("https://example.com/x".into()));
    assert_eq!(opened(&app, tid).as_deref(), Some("https://example.com/x"));
    assert!(app.modal_stack().is_empty());
    assert!(app.window().test_opened_urls().is_empty());
}

#[test]
fn an_osc8_link_whose_text_differs_asks_with_the_host_even_for_loopback() {
    let (mut app, tid) = app_with_viewer();
    app.activate_link_hit(tid, hit("http://127.0.0.1:8080/admin", Some("docs")), false);
    match top_form(&app).expect("a confirmation") {
        ModalForm::OpenInBrowser { url, .. } => assert_eq!(url, "http://127.0.0.1:8080/admin"),
        _ => panic!("expected OpenInBrowser"),
    }
    assert_eq!(opened(&app, tid), None, "nothing opens before the answer");
    // A second click on the same link adds nothing.
    app.activate_link_hit(tid, hit("http://127.0.0.1:8080/admin", Some("docs")), false);
    assert_eq!(app.modal_stack().len(), 1);
    app.dispatch(WidgetAction::ModalDestructive);
    settle(&mut app);
    assert_eq!(
        opened(&app, tid).as_deref(),
        Some("http://127.0.0.1:8080/admin")
    );
}

#[test]
fn an_osc8_link_whose_text_is_the_target_opens_without_asking() {
    let (mut app, tid) = app_with_viewer();
    app.activate_link_hit(
        tid,
        hit("https://example.com/x", Some("HTTPS://EXAMPLE.com/x")),
        false,
    );
    assert!(app.modal_stack().is_empty());
    assert_eq!(opened(&app, tid).as_deref(), Some("https://example.com/x"));
}

#[test]
fn an_idn_target_always_asks_even_for_plain_terminal_text() {
    let (mut app, tid) = app_with_viewer();
    app.activate_link(tid, LinkTarget::Url("https://xn--pple-43d.com/".into()));
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenInBrowser { .. })
    ));
    assert_eq!(opened(&app, tid), None);
}

#[test]
fn shift_click_and_system_setting_go_through_the_os_confirmation() {
    let (mut app, tid) = app_with_viewer();
    // Shift flips the default (noriba) to the OS browser.
    app.activate_link_hit(tid, hit("https://example.com/x", None), true);
    match top_form(&app).expect("a confirmation") {
        ModalForm::OpenExternal { kind, target } => {
            assert_eq!(*kind, ExternalKind::Url);
            assert_eq!(target, "https://example.com/x");
        }
        _ => panic!("expected OpenExternal"),
    }
    assert_eq!(opened(&app, tid), None);
    assert!(app.window().test_opened_urls().is_empty());
    app.close_top_modal_cancel();

    // The System setting sends a plain click to the OS and Shift back to noriba.
    app.settings.browser.open_links_in = OpenLinksIn::System;
    let depth = app.modal_stack().len();
    app.activate_link_hit(tid, hit("https://example.com/y", None), false);
    assert!(
        app.modal_stack()[depth..]
            .iter()
            .any(|m| matches!(m.form, ModalForm::OpenExternal { .. }))
    );
    assert_eq!(opened(&app, tid), None);
    app.activate_link_hit(tid, hit("https://example.com/z", None), true);
    assert_eq!(opened(&app, tid).as_deref(), Some("https://example.com/z"));
}

#[test]
fn a_url_the_link_check_refuses_does_nothing() {
    let (mut app, tid) = app_with_viewer();
    for url in [
        "javascript:alert(1)",
        "https://user@a.example/",
        "https://a.example/\u{202E}gpj",
        "https://a.example/\u{061C}x",
        "https://a.example/\u{2028}x",
    ] {
        app.activate_link(tid, LinkTarget::Url(url.into()));
        assert!(app.modal_stack().is_empty(), "{url:?}");
        assert_eq!(opened(&app, tid), None, "{url:?}");
    }
}

fn link(app: &mut App, json: &str) {
    app.on_viewer_message(json);
}

#[test]
fn markdown_links_use_text_and_source_and_old_pages_are_treated_as_different() {
    let (mut app, tid) = app_with_viewer();
    // href == text: opened, no modal.
    link(
        &mut app,
        r#"{"kind":"link","href":"https://example.com/a","text":"https://example.com/a","source":"markdown"}"#,
    );
    assert!(app.modal_stack().is_empty());
    assert_eq!(opened(&app, tid).as_deref(), Some("https://example.com/a"));

    // href != text: asks.
    link(
        &mut app,
        r#"{"kind":"link","href":"https://example.com/b","text":"click me","source":"markdown"}"#,
    );
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenInBrowser { url, .. }) if url == "https://example.com/b"
    ));
    app.close_top_modal_cancel();

    // No text and no source (an old page): asks.
    link(
        &mut app,
        r#"{"kind":"link","href":"https://example.com/c"}"#,
    );
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenInBrowser { url, .. }) if url == "https://example.com/c"
    ));
    app.close_top_modal_cancel();

    // A PDF link asks whatever its text says.
    link(
        &mut app,
        r#"{"kind":"link","href":"https://example.com/d","text":"https://example.com/d","source":"pdf"}"#,
    );
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenInBrowser { url, .. }) if url == "https://example.com/d"
    ));
    app.close_top_modal_cancel();

    assert_eq!(opened(&app, tid).as_deref(), Some("https://example.com/a"));
}

#[test]
fn a_link_with_userinfo_opens_nothing_and_asks_nothing() {
    let (mut app, tid) = app_with_viewer();
    link(
        &mut app,
        r#"{"kind":"link","href":"https://user@a.example/","source":"markdown"}"#,
    );
    assert!(app.modal_stack().is_empty());
    assert_eq!(opened(&app, tid), None);
}

#[test]
fn a_markdown_link_with_an_over_long_text_counts_as_different() {
    let (mut app, tid) = app_with_viewer();
    // The text equals the target but is far past the cap: not trusted.
    let long = format!("https://example.com/{}", "a".repeat(5000));
    let json = format!(r#"{{"kind":"link","href":"{long}","text":"{long}","source":"markdown"}}"#);
    // The href itself is over the 2,048 cap: refused, never opened.
    link(&mut app, &json);
    assert_eq!(opened(&app, tid), None);
    // A short href with an over-long text: asks.
    let text = "x".repeat(5000);
    let json = format!(
        r#"{{"kind":"link","href":"https://example.com/q","text":"{text}","source":"markdown"}}"#
    );
    link(&mut app, &json);
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenInBrowser { .. })
    ));
    assert_eq!(opened(&app, tid), None);
}

#[test]
fn a_link_message_with_an_unknown_source_still_asks_as_an_old_page() {
    let (mut app, tid) = app_with_viewer();
    link(
        &mut app,
        r#"{"kind":"link","href":"https://example.com/a","source":"gopher"}"#,
    );
    match top_form(&app).expect("a confirmation") {
        ModalForm::OpenInBrowser { url, .. } => assert_eq!(url, "https://example.com/a"),
        _ => panic!("expected OpenInBrowser"),
    }
    assert_eq!(opened(&app, tid), None, "nothing opens before the answer");
    assert!(app.window().test_opened_urls().is_empty());
}

#[test]
fn a_link_message_with_a_lone_surrogate_text_still_asks_as_an_old_page() {
    let (mut app, tid) = app_with_viewer();
    // A text cut inside a surrogate pair: serde rejects the lone `\ud83d`.
    link(
        &mut app,
        r#"{"kind":"link","href":"https://example.com/a","text":"ab\ud83d","source":"markdown"}"#,
    );
    match top_form(&app).expect("a confirmation") {
        ModalForm::OpenInBrowser { url, .. } => assert_eq!(url, "https://example.com/a"),
        _ => panic!("expected OpenInBrowser"),
    }
    assert_eq!(opened(&app, tid), None);
}

#[test]
fn an_undecodable_link_message_without_a_valid_href_opens_nothing() {
    let (mut app, tid) = app_with_viewer();
    for json in [
        r#"{"kind":"link","source":"gopher"}"#,
        r#"{"kind":"link","href":"javascript:alert(1)","source":"gopher"}"#,
        r#"{"kind":"link","href":"https://u:p@example.com/a","source":"gopher"}"#,
        r#"{"kind":"link","href":7,"source":"gopher"}"#,
    ] {
        link(&mut app, json);
        assert_eq!(opened(&app, tid), None, "{json}");
        assert!(app.modal_stack().is_empty(), "{json}");
        assert!(app.window().test_opened_urls().is_empty(), "{json}");
    }
}

#[test]
fn a_markdown_link_goes_to_the_os_browser_when_the_setting_says_so() {
    let (mut app, tid) = app_with_viewer();
    app.settings.browser.open_links_in = OpenLinksIn::System;
    link(
        &mut app,
        r#"{"kind":"link","href":"https://example.com/a","text":"https://example.com/a","source":"markdown"}"#,
    );
    assert!(matches!(
        top_form(&app),
        Some(ModalForm::OpenExternal { .. })
    ));
    assert_eq!(opened(&app, tid), None);
    assert!(app.window().test_opened_urls().is_empty());
}

#[test]
fn the_confirmation_renders_for_a_short_and_a_wrapped_host() {
    let (mut app, tid) = app_with_viewer();
    app.resize(1600, 900);
    let long = format!("http://{}.example.org/p?q=1", "a".repeat(100));
    for url in ["http://127.0.0.1:8080/admin", long.as_str()] {
        app.activate_link_hit(tid, hit(url, Some("docs")), false);
        app.render().expect("render with the confirmation");
        app.close_top_modal_cancel();
        settle(&mut app);
    }
}

#[test]
fn a_link_whose_serialization_passes_the_typed_text_cap_still_opens_and_confirms() {
    let (mut app, tid) = app_with_viewer();
    // 2,000 kanji are 18,000 characters once percent-encoded: the typed text
    // is under the 2,048 cap, its serialization far over it.
    let url = format!("https://example.com/{}", "あ".repeat(2000));
    app.activate_link(tid, LinkTarget::Url(url.clone()));
    let page = app.state().browser.get(tid).expect("it opened");
    assert!(page.navigation_url().as_str().chars().count() > 2048);
    assert!(app.modal_stack().is_empty());
    // Through the confirmation (shown text differs) the answer opens it too.
    let (mut app, tid) = app_with_viewer();
    app.activate_link_hit(tid, hit(&url, Some("docs")), false);
    assert_eq!(app.modal_stack().len(), 1);
    app.dispatch(WidgetAction::ModalDestructive);
    settle(&mut app);
    assert!(
        app.state().browser.get(tid).is_some(),
        "confirmed and opened"
    );
}
