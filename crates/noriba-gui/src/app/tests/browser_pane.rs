//! #169: the browser card in the widget tree, its header actions and the
//! `[file | web]` switch.

use noriba_viewer::link::ExternalKind;
use noriba_viewer::web::WebUrl;

use crate::app::App;
use crate::browser::event::{BrowserCommand, BrowserEvent};
use crate::browser::pane::PaneFront;
use crate::dispatch::WidgetAction;
use crate::state::ids::TerminalId;
use crate::state::modal::ModalForm;
use crate::widget_id::WidgetId;

const URL: &str = "https://docs.example.org/a/b?q=1";

fn app_with_page() -> (App, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .open_web(tid, WebUrl::parse(URL).unwrap());
    app.resize(1600, 900);
    app.render().expect("render");
    (app, tid)
}

fn has_node(app: &App, tid: TerminalId, want_browser: bool) -> bool {
    if want_browser {
        app.test_browser_header_view(tid).is_some()
    } else {
        app.test_viewer_header_view(tid).is_some()
    }
}

#[test]
fn a_web_only_pane_has_a_browser_header_with_its_buttons() {
    let _guard = super::viewer_test_guard();
    let (app, tid) = app_with_page();
    assert!(has_node(&app, tid, true));
    assert!(!has_node(&app, tid, false));
    let view = app.test_browser_header_view(tid).expect("a header");
    assert_eq!(view.pane_switch, None);
    assert_eq!(view.url.registrable, "example.org");
    for id in [
        WidgetId::BrowserBack(tid),
        WidgetId::BrowserForward(tid),
        WidgetId::BrowserReloadStop(tid),
        WidgetId::BrowserUrl(tid),
        WidgetId::BrowserOpenExternal(tid),
        WidgetId::BrowserClose(tid),
        WidgetId::BrowserBody(tid),
    ] {
        assert!(app.test_widget_rect(&id).is_some(), "{id:?}");
    }
    // No switch without a file.
    assert!(
        app.test_widget_rect(&WidgetId::PaneSwitch(tid, PaneFront::File))
            .is_none()
    );
}

#[test]
fn the_header_shows_the_switch_only_with_both_panes_and_the_switch_changes_the_front() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    app.open_viewer(tid, "/w/a.md".into());
    // Opening a file brings it forward (no set_front by hand).
    app.render().expect("render");
    assert_eq!(app.state().effective_front(tid), Some(PaneFront::File));
    assert!(has_node(&app, tid, false));
    let v = app.test_viewer_header_view(tid).unwrap();
    assert_eq!(v.pane_switch, Some(PaneFront::File));
    assert!(
        app.test_widget_rect(&WidgetId::PaneSwitch(tid, PaneFront::Web))
            .is_some()
    );

    app.dispatch(WidgetAction::PaneSwitch(tid, PaneFront::Web));
    app.render().expect("render");
    assert!(has_node(&app, tid, true));
    let b = app.test_browser_header_view(tid).unwrap();
    assert_eq!(b.pane_switch, Some(PaneFront::Web));
    assert!(app.window().test_browser_surface().unwrap().visible);
    assert!(app.viewer_surface().is_none());

    app.dispatch(WidgetAction::PaneSwitch(tid, PaneFront::File));
    app.render().expect("render");
    assert!(
        !app.window()
            .test_browser_surface()
            .is_some_and(|s| s.visible)
    );
    assert!(app.viewer_surface().is_some());
    assert_eq!(
        app.test_viewer_header_view(tid).unwrap().pane_switch,
        Some(PaneFront::File)
    );
}

#[test]
fn header_actions_send_commands_and_copy_the_url() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    let g = app.state().browser.get(tid).unwrap().generation;

    // Disabled buttons do nothing.
    app.dispatch(WidgetAction::BrowserBack(tid));
    app.dispatch(WidgetAction::BrowserForward(tid));
    assert!(app.window().test_browser_commands().is_empty());
    app.on_browser_event(
        tid,
        g,
        BrowserEvent::Navigated {
            url: URL.into(),
            can_go_back: true,
            can_go_forward: true,
            security: crate::browser::state::Security::Https,
        },
    );
    app.dispatch(WidgetAction::BrowserBack(tid));
    app.dispatch(WidgetAction::BrowserForward(tid));
    // Loading: the button stops; idle: it reloads.
    app.dispatch(WidgetAction::BrowserReloadStop(tid));
    app.on_browser_event(tid, g, BrowserEvent::LoadingChanged(false));
    app.dispatch(WidgetAction::BrowserReloadStop(tid));
    assert_eq!(
        app.window().test_browser_commands(),
        vec![
            (tid, BrowserCommand::Back),
            (tid, BrowserCommand::Forward),
            (tid, BrowserCommand::Stop),
            (tid, BrowserCommand::Reload),
        ]
    );

    app.dispatch(WidgetAction::BrowserCopyUrl(tid));
    assert_eq!(
        app.window().read_clipboard_text().as_deref(),
        Some("https://docs.example.org/a/b?q=1")
    );
    let s = app.state().browser.get(tid).unwrap();
    assert!(s.url_highlighted(std::time::Instant::now()));
    assert!(s.notice.is_none(), "Copied is a highlight, not a notice");

    app.dispatch(WidgetAction::BrowserOpenExternal(tid));
    let form = &app.modal_stack().last().expect("a confirmation").form;
    assert!(
        matches!(form, ModalForm::OpenExternal { kind: ExternalKind::Url, target }
            if target == "https://docs.example.org/a/b?q=1")
    );
}

#[test]
fn open_in_system_browser_encodes_what_the_launcher_gate_refuses() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    let g = app.state().browser.get(tid).unwrap().generation;
    app.on_browser_event(
        tid,
        g,
        BrowserEvent::Navigated {
            url: "https://s.example/s?q=a|b".into(),
            can_go_back: false,
            can_go_forward: false,
            security: crate::browser::state::Security::Https,
        },
    );
    app.dispatch(WidgetAction::BrowserOpenExternal(tid));
    let form = &app.modal_stack().last().expect("a confirmation").form;
    assert!(
        matches!(form, ModalForm::OpenExternal { kind: ExternalKind::Url, target }
            if target == "https://s.example/s?q=a%7Cb")
    );
}

#[test]
fn the_close_button_closes_only_the_web_slot() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    app.open_viewer(tid, "/w/a.md".into());
    app.dispatch(WidgetAction::PaneSwitch(tid, PaneFront::Web));
    app.dispatch(WidgetAction::BrowserClose(tid));
    assert!(app.state().browser.get(tid).is_none());
    assert!(app.state().viewer.get(tid).is_some());
    assert_eq!(app.state().effective_front(tid), Some(PaneFront::File));
    assert!(
        app.window()
            .test_browser_commands()
            .contains(&(tid, BrowserCommand::Close))
    );
}

#[test]
fn a_notice_strip_pushes_the_body_down_and_its_close_clears_it() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    let g = app.state().browser.get(tid).unwrap().generation;
    let before = app.test_widget_rect(&WidgetId::BrowserBody(tid)).unwrap();
    app.on_browser_event(
        tid,
        g,
        BrowserEvent::Blocked {
            what: crate::browser::event::BlockedKind::Scheme,
        },
    );
    app.render().expect("render");
    let after = app.test_widget_rect(&WidgetId::BrowserBody(tid)).unwrap();
    assert!(after.y > before.y, "the strip pushes the page down");
    // The web view follows the same body rect.
    let spec = app.window().test_browser_surface().unwrap();
    assert_eq!(spec.body_rect_dip, after);
    assert!(
        app.test_widget_rect(&WidgetId::BrowserNoticeClose(tid))
            .is_some()
    );

    app.dispatch(WidgetAction::BrowserNoticeClose(tid));
    assert!(app.state().browser.get(tid).unwrap().notice.is_none());
    app.render().expect("render");
    assert_eq!(
        app.test_widget_rect(&WidgetId::BrowserBody(tid)).unwrap(),
        before
    );
}

#[test]
fn an_unrepresentable_navigation_leaves_the_header_without_a_lock() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    let g = app.state().browser.get(tid).unwrap().generation;
    let nav = |url: &str| BrowserEvent::Navigated {
        url: url.into(),
        can_go_back: true,
        can_go_forward: false,
        security: crate::browser::state::Security::Https,
    };
    app.on_browser_event(tid, g, nav("https://docs.example.org/"));
    app.render().expect("render");
    assert_eq!(
        app.test_browser_header_view(tid).unwrap().security,
        noriba_gallery::widgets::HeaderSecurity::Secure
    );
    app.on_browser_event(tid, g, nav("about:blank"));
    app.render().expect("render");
    assert_eq!(
        app.test_browser_header_view(tid).unwrap().security,
        noriba_gallery::widgets::HeaderSecurity::Other
    );
}
