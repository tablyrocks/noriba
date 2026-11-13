//! #169: keyboard focus of the browser page (spec §5.5) and the focus rules
//! the two panes share.

use noriba_viewer::web::WebUrl;

use crate::app::App;
use crate::browser::event::BrowserEvent;
use crate::browser::pane::PaneFront;
use crate::dispatch::WidgetAction;
use crate::shortcut::ShortcutAction;
use crate::state::ids::TerminalId;

fn app_with_page() -> (App, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .open_web(tid, WebUrl::parse("https://a.example/").unwrap());
    app.resize(1600, 900);
    app.render().expect("render");
    (app, tid)
}

fn generation(app: &App, tid: TerminalId) -> u64 {
    app.state().browser.get(tid).unwrap().generation
}

#[test]
fn platform_focus_counts_only_while_the_web_pane_is_shown() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    app.open_viewer(tid, "/w/a.md".into());
    app.render().expect("render");
    assert_eq!(app.state().effective_front(tid), Some(PaneFront::File));
    let g = generation(&app, tid);
    // The page is not in front: a late GotFocus must not focus it.
    app.on_browser_event(tid, g, BrowserEvent::Focus(true));
    assert!(!app.state().browser.focused);

    app.dispatch(WidgetAction::PaneSwitch(tid, PaneFront::Web));
    app.render().expect("render");
    app.on_browser_event(tid, g, BrowserEvent::Focus(true));
    assert!(app.state().browser.focused);
    app.on_browser_event(tid, g, BrowserEvent::Focus(false));
    assert!(!app.state().browser.focused);

    // A stale generation is dropped before it can move focus.
    app.on_browser_event(tid, g + 100, BrowserEvent::Focus(true));
    assert!(!app.state().browser.focused);
}

#[test]
fn a_focused_page_hollows_the_cursor_and_the_focus_shortcut_toggles_it() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    assert!(app.test_grid_window_focused());
    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    app.render().expect("render");
    assert!(app.state().browser.focused);
    assert!(!app.test_grid_window_focused());
    assert!(app.window().test_browser_surface().unwrap().focus);

    app.dispatch_shortcut(ShortcutAction::ToggleViewerFocus);
    app.render().expect("render");
    assert!(!app.state().browser.focused);
    assert!(app.test_grid_window_focused());
    assert!(!app.window().test_browser_surface().unwrap().focus);

    // A click on the page area takes focus too, only while it is shown.
    app.dispatch(WidgetAction::BrowserFocusBody);
    assert!(app.state().browser.focused);
    // The terminal body click gives it back.
    app.set_browser_focused(false);
    assert!(app.test_grid_window_focused());
    let _ = tid;
}

#[test]
fn switching_terminals_or_panes_drops_the_page_focus() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    app.open_viewer(tid, "/w/a.md".into());
    app.dispatch(WidgetAction::PaneSwitch(tid, PaneFront::Web));
    app.render().expect("render");
    app.dispatch(WidgetAction::BrowserFocusBody);
    assert!(app.state().browser.focused);
    // Bringing the file forward hides the page: its focus goes with it.
    app.dispatch(WidgetAction::PaneSwitch(tid, PaneFront::File));
    app.render().expect("render");
    assert!(!app.state().browser.focused);
    assert!(!app.window().test_browser_surface().is_some_and(|s| s.focus));
}

#[test]
fn a_crashed_or_missing_runtime_page_cannot_hold_the_keys() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    let g = generation(&app, tid);
    app.dispatch(WidgetAction::BrowserFocusBody);
    assert!(app.state().browser.focused);
    app.on_browser_event(tid, g, BrowserEvent::Unavailable("no runtime".into()));
    assert!(!app.state().browser.focused);
    app.render().expect("render");
    assert!(!app.browser_focusable());
    let spec = app.window().test_browser_surface().unwrap();
    assert_eq!(spec.status_text.as_deref(), Some("no runtime"));
    app.on_browser_event(tid, g, BrowserEvent::Created);
    app.render().expect("render");
    assert!(app.browser_focusable());
}

#[test]
fn the_close_shortcut_closes_a_focused_page_without_asking() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_page();
    app.dispatch(WidgetAction::BrowserFocusBody);
    app.dispatch_shortcut(ShortcutAction::CloseActiveTerminal);
    assert!(app.state().browser.get(tid).is_none());
    assert!(app.modal_stack().is_empty());
    assert!(!app.state().browser.focused);
}
