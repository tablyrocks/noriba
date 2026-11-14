//! #169: `noriba-cli view open <URL>` / `view close` / `view status` and the
//! view requests that refuse a web page (spec §5.3).

use noriba_viewer::protocol::{IpcRequest, Slot};

use crate::app::App;
use crate::app::browser::NO_PAGE;
use crate::app::browser::WEB_NO_PLACE;
use crate::browser::event::{BrowserCommand, BrowserEvent};
use crate::browser::pane::PaneFront;
use crate::state::ids::TerminalId;
use crate::state::shell_choice::available_picker_shells;

const URL: &str = "http://127.0.0.1:9/x";

fn id(t: TerminalId) -> String {
    t.into_uuid().to_string()
}

/// An app with two terminals, `a` active.
fn app_with_two() -> (App, TerminalId, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    app.enable_fake_spawn_for_test();
    let a = app.test_seed_active_terminal();
    let b = app
        .spawn_terminal(available_picker_shells()[0].shell)
        .expect("second terminal");
    app.dispatch(crate::dispatch::WidgetAction::SelectTerminal(a));
    (app, a, b)
}

fn open_url(app: &mut App, t: TerminalId, url: &str) -> noriba_viewer::protocol::IpcResponse {
    app.handle_ipc_request(IpcRequest::OpenUrl {
        terminal: id(t),
        url: url.into(),
    })
}

fn open_file(app: &mut App, t: TerminalId, dir: &tempfile::TempDir) {
    let p = dir.path().join("a.md");
    std::fs::write(&p, "# x\n").unwrap();
    let r = app.handle_ipc_request(IpcRequest::Open {
        terminal: id(t),
        path: p,
        at: None,
    });
    assert!(r.ok, "{r:?}");
}

#[test]
fn open_url_shows_the_web_pane_without_moving_focus() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, b) = app_with_two();
    app.resize(1600, 900);
    app.render().expect("render");
    let resp = open_url(&mut app, a, URL);
    assert!(resp.ok, "{resp:?}");
    // Rendered, the page is on screen and could take focus, yet holds none.
    app.render().expect("render");
    app.render().expect("render");
    assert!(app.browser_focusable());
    assert!(!app.window().test_browser_surface().unwrap().focus);
    assert_eq!(app.state().browser.get(a).unwrap().url.as_str(), URL);
    assert_eq!(app.state().effective_front(a), Some(PaneFront::Web));
    // Nothing moved: not the active terminal, not the keyboard focus.
    assert_eq!(app.state().active_terminal, Some(a));
    assert!(!app.state().browser.focused);
    assert!(!app.state().viewer.focused);
    // A page for a background terminal does not touch the active one either.
    assert!(open_url(&mut app, b, "https://example.com/").ok);
    assert_eq!(app.state().active_terminal, Some(a));
    assert!(!app.state().browser.focused);
}

#[test]
fn open_url_refuses_unknown_terminals_and_bad_urls() {
    let (mut app, a, _) = app_with_two();
    let unknown = app.handle_ipc_request(IpcRequest::OpenUrl {
        terminal: uuid::Uuid::new_v4().to_string(),
        url: URL.into(),
    });
    assert_eq!(unknown.error.as_deref(), Some("unknown terminal"));
    for bad in [
        "javascript:alert(1)",
        "file:///c:/x",
        "",
        "http://u:p@a.example/",
    ] {
        let resp = open_url(&mut app, a, bad);
        assert!(!resp.ok, "{bad}");
        assert!(
            resp.error.unwrap().starts_with("cannot open the URL: "),
            "{bad}"
        );
    }
    assert!(app.state().browser.get(a).is_none());
}

#[test]
fn open_url_for_a_background_terminal_creates_nothing_until_shown() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, b) = app_with_two();
    app.resize(1600, 900);
    assert!(open_url(&mut app, b, URL).ok);
    app.render().expect("render");
    assert_eq!(app.state().active_terminal, Some(a));
    assert!(app.window().test_browser_surface().is_none());

    app.dispatch(crate::dispatch::WidgetAction::SelectTerminal(b));
    app.render().expect("render");
    let spec = app.window().test_browser_surface().expect("a surface");
    assert_eq!(spec.terminal, b);
    assert_eq!(spec.url.as_str(), URL);
    assert_eq!(
        spec.generation,
        app.state().browser.get(b).unwrap().generation
    );
    assert!(spec.visible);
    assert!(!spec.focus);
}

#[test]
fn close_and_status_follow_the_front_pane_and_the_slot() {
    let (mut app, a, _) = app_with_two();
    let dir = tempfile::tempdir().unwrap();
    open_file(&mut app, a, &dir);
    assert!(open_url(&mut app, a, URL).ok);
    let g = app.state().browser.get(a).unwrap().generation;
    app.on_browser_event(a, g, BrowserEvent::TitleChanged("T".into()));
    assert_eq!(app.state().effective_front(a), Some(PaneFront::Web));

    let status = |app: &mut App, slot| {
        app.handle_ipc_request(IpcRequest::ViewStatus {
            terminal: id(a),
            slot,
        })
    };
    // The front pane by default, either slot on request.
    assert_eq!(
        status(&mut app, None).data.as_deref(),
        Some("http://127.0.0.1:9/x (Web, \"T\")")
    );
    let file = status(&mut app, Some(Slot::File));
    assert!(file.ok, "{file:?}");
    assert!(file.data.unwrap().contains("a.md"));

    // Closing the file slot leaves the page, still in front.
    let r = app.handle_ipc_request(IpcRequest::Close {
        terminal: id(a),
        slot: Some(Slot::File),
    });
    assert!(r.ok, "{r:?}");
    assert!(app.state().viewer.get(a).is_none());
    assert!(app.state().browser.get(a).is_some());
    assert_eq!(app.state().effective_front(a), Some(PaneFront::Web));
    // A slot that is empty is an error, and touches nothing.
    assert!(!status(&mut app, Some(Slot::File)).ok);
    assert!(app.state().browser.get(a).is_some());

    // No slot: the front pane (the page) closes, and the pane with it.
    let r = app.handle_ipc_request(IpcRequest::Close {
        terminal: id(a),
        slot: None,
    });
    assert!(r.ok);
    assert!(app.state().browser.get(a).is_none());
    assert!(!app.state().pane_open(a));
    assert!(
        app.window()
            .test_browser_commands()
            .contains(&(a, BrowserCommand::Close))
    );
}

#[test]
fn closing_the_web_slot_never_touches_the_file_slot() {
    let (mut app, a, _) = app_with_two();
    let dir = tempfile::tempdir().unwrap();
    open_file(&mut app, a, &dir);
    assert!(open_url(&mut app, a, URL).ok);
    let r = app.handle_ipc_request(IpcRequest::Close {
        terminal: id(a),
        slot: Some(Slot::Web),
    });
    assert!(r.ok);
    assert!(app.state().viewer.get(a).is_some());
    assert_eq!(app.state().effective_front(a), Some(PaneFront::File));
}

#[test]
fn goto_find_outline_refuse_while_the_web_pane_is_in_front() {
    use noriba_viewer::location::Location;
    let (mut app, a, _) = app_with_two();
    let dir = tempfile::tempdir().unwrap();
    open_file(&mut app, a, &dir);
    assert!(open_url(&mut app, a, URL).ok);
    let reqs = [
        IpcRequest::Goto {
            terminal: id(a),
            at: Location::Lines { first: 1, last: 1 },
        },
        IpcRequest::Find {
            terminal: id(a),
            query: "x".into(),
            list: false,
            nth: None,
        },
        IpcRequest::FindStep {
            terminal: id(a),
            forward: true,
        },
        IpcRequest::Outline { terminal: id(a) },
    ];
    for req in reqs {
        let resp = app.handle_ipc_request(req.clone());
        assert_eq!(resp.error.as_deref(), Some(WEB_NO_PLACE), "{req:?}");
    }
    // With the file in front again they are answered by the document.
    app.test_state_mut().set_front(a, PaneFront::File);
    let resp = app.handle_ipc_request(IpcRequest::Outline { terminal: id(a) });
    assert_ne!(resp.error.as_deref(), Some(WEB_NO_PLACE));
}

#[test]
fn view_status_of_a_web_front_cleans_the_title() {
    let (mut app, a, _) = app_with_two();
    assert!(open_url(&mut app, a, URL).ok);
    let g = app.state().browser.get(a).unwrap().generation;
    app.on_browser_event(a, g, BrowserEvent::TitleChanged("a\nb\u{202E}".into()));
    let status = |app: &mut App| {
        app.handle_ipc_request(IpcRequest::ViewStatus {
            terminal: id(a),
            slot: None,
        })
        .data
        .unwrap()
    };
    assert!(status(&mut app).ends_with("(Web, \"a b\")"));
    // The query never reaches the reply (the persisted form).
    assert!(open_url(&mut app, a, "https://a.example/p?token=secret#f").ok);
    // The status names the page that is showing: the target is pending
    // until the engine reports it committed.
    let g = app.state().browser.get(a).unwrap().generation;
    app.on_browser_event(
        a,
        g,
        BrowserEvent::Navigated {
            url: "https://a.example/p?token=secret#f".into(),
            can_go_back: false,
            can_go_forward: false,
            security: crate::browser::state::Security::Https,
        },
    );
    let s = status(&mut app);
    assert!(s.starts_with("https://a.example/p ("), "{s}");
}

#[test]
fn slot_web_is_honoured_while_the_file_is_in_front() {
    let (mut app, a, _) = app_with_two();
    let dir = tempfile::tempdir().unwrap();
    open_file(&mut app, a, &dir);
    assert!(open_url(&mut app, a, URL).ok);
    app.test_state_mut().set_front(a, PaneFront::File);
    let status = |app: &mut App, slot| {
        app.handle_ipc_request(IpcRequest::ViewStatus {
            terminal: id(a),
            slot,
        })
    };
    // The web slot is answered even though the file is in front.
    let web = status(&mut app, Some(Slot::Web));
    assert!(web.ok, "{web:?}");
    assert!(web.data.unwrap().contains("(Web,"));
    // Closing it leaves the file in front and open.
    let r = app.handle_ipc_request(IpcRequest::Close {
        terminal: id(a),
        slot: Some(Slot::Web),
    });
    assert!(r.ok, "{r:?}");
    assert!(app.state().browser.get(a).is_none());
    assert!(app.state().viewer.get(a).is_some());
    assert_eq!(app.state().effective_front(a), Some(PaneFront::File));
    // With no page, the slot reports so.
    let none = status(&mut app, Some(Slot::Web));
    assert_eq!(none.error.as_deref(), Some(NO_PAGE));
}

#[test]
fn view_status_cleans_a_title_set_behind_the_hubs_back() {
    let (mut app, a, _) = app_with_two();
    assert!(open_url(&mut app, a, URL).ok);
    app.test_state_mut().browser.get_mut(a).unwrap().title = "a\nb\u{202E}".into();
    let data = app
        .handle_ipc_request(IpcRequest::ViewStatus {
            terminal: id(a),
            slot: None,
        })
        .data
        .unwrap();
    assert!(data.ends_with("(Web, \"a b\")"), "{data}");
}

#[test]
fn open_url_accepts_a_serialization_longer_than_the_typed_text_cap() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = app_with_two();
    let typed = format!("https://a.example/{}", "あ".repeat(2000));
    let serialized = noriba_viewer::web::WebUrl::parse(&typed)
        .unwrap()
        .as_str()
        .to_owned();
    assert!(serialized.chars().count() > 2048);
    let resp = open_url(&mut app, a, &serialized);
    assert!(resp.ok, "{resp:?}");
    assert!(app.state().browser.get(a).is_some());
}

#[test]
fn opening_a_url_over_a_page_that_holds_the_keyboard_hands_it_back_to_the_terminal() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = app_with_two();
    app.resize(1600, 900);
    app.render().expect("render");
    assert!(open_url(&mut app, a, URL).ok);
    app.render().expect("render");
    app.set_browser_focused(true);
    assert!(app.test_browser_focused());
    assert!(open_url(&mut app, a, "https://other.example/").ok);
    assert!(
        !app.test_browser_focused(),
        "page A's typing must not reach page B"
    );
}

#[test]
fn open_url_refuses_a_serialization_past_sixteen_times_the_typed_cap() {
    let _guard = super::viewer_test_guard();
    let (mut app, a, _) = app_with_two();
    let max = 16 * noriba_viewer::web::MAX_URL_CHARS;
    let prefix = "https://a.example/";
    let ok = format!("{prefix}{}", "x".repeat(max - prefix.len()));
    assert!(open_url(&mut app, a, &ok).ok, "at the cap");
    let too_long = format!("{ok}x");
    let resp = open_url(&mut app, a, &too_long);
    assert!(!resp.ok);
    assert!(resp.error.unwrap_or_default().contains("too long"));
}
