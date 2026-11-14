//! #169: what the web view tells the App (spec §5.2, §5.4, §5.10).

use std::time::{Duration, Instant};

use noriba_viewer::web::WebUrl;

use crate::app::App;
use crate::browser::event::{BlockedKind, BrowserCommand, BrowserEvent};
use crate::browser::state::{NOTICE_BLOCKED_SECS, NOTICE_SAVED_SECS, Security, URL_HIGHLIGHT_MS};
use crate::dispatch::WidgetAction;
use crate::state::ids::TerminalId;

fn app_with_page() -> (App, TerminalId, u64) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .open_web(tid, WebUrl::parse("https://a.example/").unwrap());
    app.resize(1600, 900);
    app.render().expect("render");
    let g = app.state().browser.get(tid).unwrap().generation;
    (app, tid, g)
}

fn status(app: &App, tid: TerminalId) -> Option<String> {
    app.test_browser_header_view(tid)?.notice.map(|n| n.text)
}

#[test]
fn events_update_the_header_and_stale_generations_are_dropped() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, g) = app_with_page();
    app.on_browser_event(
        tid,
        g,
        BrowserEvent::Navigated {
            url: "https://b.example/x".into(),
            can_go_back: true,
            can_go_forward: false,
            security: Security::Https,
        },
    );
    app.on_browser_event(tid, g, BrowserEvent::LoadingChanged(false));
    app.on_browser_event(tid, g, BrowserEvent::TitleChanged("B\u{202E}".into()));
    app.render().expect("render");
    let s = app.state().browser.get(tid).unwrap();
    assert_eq!(s.url.host(), "b.example");
    assert!(s.can_go_back && !s.can_go_forward && !s.loading);
    assert_eq!(s.title, "B");
    let view = app.test_browser_header_view(tid).unwrap();
    assert_eq!(view.url.registrable, "b.example");
    assert!(view.can_back && !view.loading);

    // An older page's events change nothing.
    app.on_browser_event(
        tid,
        g + 1,
        BrowserEvent::Navigated {
            url: "https://evil.example/".into(),
            can_go_back: false,
            can_go_forward: false,
            security: Security::Https,
        },
    );
    assert_eq!(
        app.state().browser.get(tid).unwrap().url.host(),
        "b.example"
    );
}

#[test]
fn blocked_and_download_events_become_strip_notices_that_expire_on_their_own() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, g) = app_with_page();
    let t0 = Instant::now();
    app.test_on_browser_event_at(
        tid,
        g,
        BrowserEvent::Blocked {
            what: BlockedKind::ExternalApp,
        },
        t0,
    );
    app.render().expect("render");
    assert_eq!(
        status(&app, tid).as_deref(),
        Some("Blocked a request to open another app")
    );
    // Blocked goes after ~5 s, long before Saved would.
    let blocked_end = t0 + Duration::from_secs(NOTICE_BLOCKED_SECS);
    app.test_sync_browser_events_at(blocked_end - Duration::from_millis(1));
    assert!(app.state().browser.get(tid).unwrap().notice.is_some());
    app.test_sync_browser_events_at(blocked_end);
    assert!(app.state().browser.get(tid).unwrap().notice.is_none());

    let path = std::path::PathBuf::from("C:/Users/u/Downloads/report.pdf");
    app.test_on_browser_event_at(
        tid,
        g,
        BrowserEvent::DownloadSaved {
            file_name: "re\u{202E}port.pdf".into(),
            path: path.clone(),
        },
        t0,
    );
    let n = app
        .state()
        .browser
        .get(tid)
        .unwrap()
        .notice
        .clone()
        .unwrap();
    assert_eq!(n.text, "Saved report.pdf");
    assert_eq!(n.expires_at, t0 + Duration::from_secs(NOTICE_SAVED_SECS));
    app.render().expect("render");
    let view = app.test_browser_header_view(tid).unwrap().notice.unwrap();
    assert_eq!(view.action.as_deref(), Some("Show in folder"));

    // The action reveals the file in its folder, selected; the file is
    // never opened. The macOS headless window records it only while the
    // side-effect recorder is on.
    #[cfg(target_os = "macos")]
    crate::platform::macos::side_effects::record_for_test(true);
    app.dispatch(WidgetAction::BrowserNoticeAction(tid));
    #[cfg(target_os = "windows")]
    {
        assert_eq!(app.window().test_shown_in_folder(), vec![path.clone()]);
        assert!(
            app.window().test_opened_paths().is_empty(),
            "the file or its folder was opened"
        );
    }
    #[cfg(target_os = "macos")]
    {
        use crate::platform::macos::side_effects::{self, SideEffect};
        let effects = side_effects::take_for_test();
        side_effects::record_for_test(false);
        assert_eq!(
            effects,
            vec![SideEffect::RevealPath(path.clone())],
            "the file is selected in its folder; nothing is opened"
        );
    }
    app.test_sync_browser_events_at(t0 + Duration::from_secs(NOTICE_SAVED_SECS));
    assert!(app.state().browser.get(tid).unwrap().notice.is_none());
}

#[test]
fn a_frame_deadline_is_armed_for_the_notice_end() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, g) = app_with_page();
    let t0 = Instant::now();
    app.test_on_browser_event_at(
        tid,
        g,
        BrowserEvent::Blocked {
            what: BlockedKind::Scheme,
        },
        t0,
    );
    let at = app
        .frame_deadlines
        .deadline_of(crate::app::DeadlineKind::BrowserNotice)
        .expect("a deadline");
    assert_eq!(at, t0 + Duration::from_secs(NOTICE_BLOCKED_SECS));
}

#[test]
fn copying_the_url_flashes_the_field_for_a_moment_only() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, _) = app_with_page();
    app.dispatch(WidgetAction::BrowserCopyUrl(tid));
    // Re-stamped in the far future so a slow machine cannot expire it early.
    let t0 = Instant::now() + Duration::from_secs(3600);
    app.test_state_mut().browser.highlight_url(tid, t0);
    app.render().expect("render");
    assert!(app.test_browser_header_view(tid).unwrap().url_highlight);
    app.test_sync_browser_events_at(t0 + Duration::from_millis(URL_HIGHLIGHT_MS + 50));
    app.render().expect("render");
    assert!(!app.test_browser_header_view(tid).unwrap().url_highlight);
    assert!(status(&app, tid).is_none(), "never a text notice");
}

#[test]
fn a_crash_sends_one_reload_and_a_second_quick_crash_shows_page_crashed() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, g) = app_with_page();
    let t0 = Instant::now();
    app.test_on_browser_event_at(tid, g, BrowserEvent::Crashed, t0);
    assert_eq!(
        app.window().test_browser_commands(),
        vec![(tid, BrowserCommand::ReloadAfterCrash)]
    );
    app.render().expect("render");
    assert!(
        app.test_browser_header_view(tid)
            .unwrap()
            .body_text
            .is_none()
    );

    app.test_on_browser_event_at(tid, g, BrowserEvent::Crashed, t0 + Duration::from_secs(2));
    // No second reload; the body shows Page crashed with a Reload button and
    // the header strip stays empty (it is a body-only state).
    assert_eq!(app.window().test_browser_commands().len(), 1);
    app.render().expect("render");
    let view = app.test_browser_header_view(tid).unwrap();
    assert_eq!(view.body_text.as_deref(), Some("Page crashed"));
    assert_eq!(view.body_action.as_deref(), Some("Reload"));
    assert!(view.notice.is_none());
    assert_eq!(
        app.window()
            .test_browser_surface()
            .unwrap()
            .status_text
            .as_deref(),
        Some("Page crashed")
    );
    assert!(
        app.test_widget_rect(&crate::widget_id::WidgetId::BrowserBodyAction(tid))
            .is_some()
    );

    // The body's Reload button tries again and clears the state.
    app.dispatch(WidgetAction::BrowserReload(tid));
    assert_eq!(
        app.window().test_browser_commands().last(),
        Some(&(tid, BrowserCommand::Reload))
    );
    app.render().expect("render");
    assert!(
        app.test_browser_header_view(tid)
            .unwrap()
            .body_text
            .is_none()
    );
}

#[test]
fn a_clear_that_could_not_be_done_becomes_an_os_notification() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    // Nothing yet: a working clear says nothing.
    app.test_sync_browser_events_at(Instant::now());
    assert!(app.window().test_os_notify_commands().is_empty());
    app.window()
        .test_browser_report_clear_failure("the host could not clear");
    app.test_sync_browser_events_at(Instant::now());
    let cmds = app.window().test_os_notify_commands();
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            crate::os_notify::OsNotifyCommand::Post { title, body, .. }
                if title == super::super::browser::CLEAR_FAILED_TITLE
                    && body == "the host could not clear"
        )),
        "{cmds:?}"
    );
    // Told once.
    app.test_sync_browser_events_at(Instant::now());
    assert!(app.window().test_os_notify_commands().is_empty());
}

#[test]
fn the_browser_process_exiting_shows_the_crashed_body_and_stops_loading() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid, g) = app_with_page();
    assert!(app.state().browser.get(tid).unwrap().loading);
    app.on_browser_event(tid, g, BrowserEvent::BrowserProcessExited);
    app.render().expect("render");
    let s = app.state().browser.get(tid).unwrap();
    assert!(!s.loading && s.crashed);
    let view = app.test_browser_header_view(tid).unwrap();
    assert_eq!(view.body_text.as_deref(), Some("Page crashed"));
    assert_eq!(view.body_action.as_deref(), Some("Reload"));
    assert!(!view.loading, "the Stop button must not stay");
}
