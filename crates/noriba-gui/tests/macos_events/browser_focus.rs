//! #169: who may give a browser page the keyboard (spec §4 [focus]), the
//! Edit menu and edit chords of a focused page (spec §5.5), and the page
//! sharing the pane with the viewer page.

use super::browser::{Web, page};
use crate::keys::display_order;
use noriba_gui::app::MenuCommand;
use noriba_gui::browser::event::BrowserEvent;
use noriba_gui::browser::pane::PaneFront;
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::events::{self, kc};
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_viewer::protocol::Slot;
use noriba_viewer::web::WebUrl;
use objc2::ClassType;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEventModifierFlags as F, NSEventType as T, NSPasteboard, NSView};
use objc2_foundation::NSPoint;

fn terminal_is_first_responder(h: &MacHarness) -> bool {
    let terminal: &AnyObject = h.main.view.as_ref();
    h.main
        .window
        .firstResponder()
        .is_some_and(|r| std::ptr::eq::<AnyObject>(r.as_ref(), terminal))
}

fn app_focused(w: &Web) -> bool {
    w.h.with_app(|a| a.browser_focused())
}

/// The centre of the page body, in the container's points.
fn body_center(w: &Web) -> NSPoint {
    let r = w.services().test_browser_surface().unwrap().body_rect_dip;
    NSPoint::new(
        f64::from(r.x + r.width / 2.0),
        f64::from(r.y + r.height / 2.0),
    )
}

/// A press of the user in the middle of the page, delivered to the view
/// AppKit's hit test finds there, as `-[NSWindow sendEvent:]` does for a
/// key window (the harness window is never key, where AppKit would spend
/// the press on activating it).
fn click_page(w: &Web) {
    w.settle(100);
    let at = body_center(w);
    let hit = w.h.container_hit_test(at).expect("a view under the press");
    let page = w.services().test_browser_page(w.tid).unwrap();
    let page_view: &NSView = page.as_super();
    assert!(
        std::ptr::eq(&*hit, page_view),
        "the press lands on the page"
    );
    let container: &NSView = w.h.main.container.as_super();
    let in_window = container.convertPoint_toView(at, None);
    let win = w.h.window_number();
    hit.mouseDown(&events::mouse(
        T::LeftMouseDown,
        win,
        in_window,
        F::empty(),
        1,
    ));
    hit.mouseUp(&events::mouse(
        T::LeftMouseUp,
        win,
        in_window,
        F::empty(),
        1,
    ));
}

fn focus_events(w: &Web) -> Vec<bool> {
    w.take_events()
        .into_iter()
        .filter_map(|e| match e {
            BrowserEvent::Focus(f) => Some(f),
            _ => None,
        })
        .collect()
}

pub fn open_url_and_page_focus_calls_do_not_take_first_responder() {
    let body = "<input id=i autofocus>";
    let w = Web::open(&[("/a", page("A", body)), ("/b", page("B", body))], "/a");
    w.until_url("/a");
    w.take_events();
    // The page asks for focus every way a script can.
    w.eval("document.getElementById('i').focus(); window.focus(); 1");
    w.settle(300);
    let page_focused = |w: &Web| w.h.main.container.browser_page_has_focus();
    assert!(!page_focused(&w), "a script took the keyboard");
    assert!(!app_focused(&w));
    // AppKit asking on the page's behalf (the key view loop, WebKit itself)
    // is refused: no press of the user, no request of the host.
    let services = w.services();
    let web = services.test_browser_page(w.tid).unwrap();
    let refused = services.test_browser_refused_focus(w.tid);
    // (`makeFirstResponder:` itself answers YES here: the window stays
    // its own first responder, which is what it already was.)
    w.h.main.window.makeFirstResponder(Some(web.as_super()));
    assert_eq!(services.test_browser_refused_focus(w.tid), refused + 1);
    assert!(!page_focused(&w));
    // Opening another URL moves no focus either.
    w.open_url("/b");
    w.until_url("/b");
    w.settle(300);
    assert!(!page_focused(&w), "OpenUrl took the keyboard");
    assert!(!app_focused(&w));
    assert_eq!(
        focus_events(&w),
        Vec::<bool>::new(),
        "no focus was reported"
    );
}

pub fn a_press_in_the_page_gives_it_the_keyboard_once_and_closing_hands_it_back() {
    let w = Web::open(&[("/a", page("A", "<p>text</p>"))], "/a");
    w.until_url("/a");
    w.take_events();
    click_page(&w);
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    assert!(
        w.h.main.container.page_has_focus(),
        "page_has_focus covers it"
    );
    assert!(!w.h.main.container.viewer_page_has_focus());
    assert_eq!(focus_events(&w), vec![true], "reported once");
    // The declaration that follows keeps it (it is not taken back), and a
    // second press reports nothing new.
    w.settle(300);
    assert!(w.h.main.container.browser_page_has_focus());
    click_page(&w);
    w.settle(200);
    assert_eq!(focus_events(&w), Vec::<bool>::new());

    // The press's mark was used up: once the host has taken the keyboard
    // back, the page cannot take it again without another press.
    w.h.with_app(|a| a.set_browser_focused(false));
    w.until("the terminal has the keyboard", |w| {
        terminal_is_first_responder(&w.h)
    });
    let web = w.services().test_browser_page(w.tid).unwrap();
    w.h.main.window.makeFirstResponder(Some(web.as_super()));
    assert!(
        !w.h.main.container.browser_page_has_focus(),
        "the page took the keyboard without a press"
    );
    w.h.main
        .window
        .makeFirstResponder(Some(w.h.main.view.as_super()));
    click_page(&w);
    w.until("the page has the keyboard again", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });

    // Closing the focused page hands the keyboard back to the terminal.
    let tid = w.tid;
    w.h.with_app(|a| a.close_pane(tid, Some(Slot::Web)));
    w.until("the page is gone", |w| {
        w.services().test_browser_page_count() == 0
    });
    assert!(
        terminal_is_first_responder(&w.h),
        "the terminal has the keyboard"
    );
    assert!(!app_focused(&w));
    assert_eq!(
        w.h.main.container.subviews().count(),
        1,
        "only the terminal"
    );
}

pub fn the_declared_focus_moves_the_first_responder_both_ways() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    w.take_events();
    w.h.with_app(|a| a.set_browser_focused(true));
    w.until("the page is first responder", |w| {
        w.h.main.container.browser_page_has_focus()
    });
    assert!(app_focused(&w));
    // The host's own request is not reported back as a press.
    assert!(!focus_events(&w).contains(&true));
    w.h.with_app(|a| a.set_browser_focused(false));
    w.until("the terminal is first responder", |w| {
        terminal_is_first_responder(&w.h)
    });
    assert!(!app_focused(&w));
}

pub fn a_page_that_is_not_shown_never_keeps_the_keyboard() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    click_page(&w);
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    // Another terminal comes forward: the page is hidden.
    let other = w.other;
    w.h.with_app(|a| a.set_active_terminal(other));
    w.until("the page is hidden", |w| {
        w.services()
            .test_browser_page(w.tid)
            .is_some_and(|p| p.isHidden())
    });
    assert!(terminal_is_first_responder(&w.h));
    assert!(!app_focused(&w));
    // A focus declared for nothing on screen is not applied.
    w.h.with_app(|a| a.set_browser_focused(true));
    w.settle(300);
    assert!(!w.h.main.container.browser_page_has_focus());
}

pub fn cmd_release_in_the_page_commits_the_project_cycle_once() {
    let w = Web::open(&[("/a", page("A", "a"))], "/a");
    w.until_url("/a");
    let h = &w.h;
    h.with_app(|app| app.test_state_mut().add_project("second".into()));
    h.render();
    let first = h.with_app(|app| app.test_state_mut().active_project);
    let _order = h.with_app(display_order);
    click_page(&w);
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    let win = h.window_number();
    // Delivered as AppKit delivers it; the local monitor sees it first.
    h.main
        .app
        .sendEvent(&events::flags_changed(win, F::Command, kc::COMMAND));
    let down = events::key_down(win, F::Command, "\u{F701}", "\u{F701}", kc::DOWN);
    assert!(h.main.window.performKeyEquivalent(&down));
    let (active, front) =
        h.with_app(|app| (app.test_state_mut().active_project, app.project_mru()[0]));
    assert_ne!(active, first, "the cycle activates the next project");
    assert_eq!(Some(front), first, "not committed while Cmd is held");
    h.take_dispatched();
    h.main
        .app
        .sendEvent(&events::flags_changed(win, F::empty(), kc::COMMAND));
    h.pump();
    let key_ups = h
        .take_dispatched()
        .iter()
        .filter(|i| matches!(i, PendingInput::KeyUp(_)))
        .count();
    assert_eq!(key_ups, 1, "one release");
}

/// The page records the clipboard events it gets and cancels them, so the
/// test never reads or writes the user's real pasteboard.
const EDIT_PAGE: &str = "<p id=t>copy me</p><input id=i value='abc'>\
    <script>window.__ev = []; for (const n of ['copy', 'paste', 'cut']) \
    document.addEventListener(n, e => { window.__ev.push(n + ':' + getSelection().toString()); \
    e.preventDefault(); });</script>";

fn select_paragraph(w: &Web) {
    w.eval(
        "{ const r = document.createRange(); r.selectNodeContents(document.getElementById('t')); \
         getSelection().removeAllRanges(); getSelection().addRange(r); } 1",
    );
}

/// Choose the Edit menu item of `cmd` as a click would (validation first).
fn choose_menu(h: &MacHarness, cmd: MenuCommand) {
    let main = h.main.app.mainMenu().expect("a main menu");
    for item in main.itemArray().iter() {
        if let Some(sub) = item.submenu() {
            let index = sub.indexOfItemWithTag(cmd.tag());
            if index >= 0 {
                sub.update();
                return sub.performActionForItemAtIndex(index);
            }
        }
    }
    panic!("no menu item for {cmd:?}");
}

pub fn copy_and_paste_menu_items_reach_the_focused_page() {
    let w = Web::open(&[("/a", page("A", EDIT_PAGE))], "/a");
    w.until_url("/a");
    let pasteboard = NSPasteboard::generalPasteboard();
    let changes = pasteboard.changeCount();
    select_paragraph(&w);
    // The terminal has the keyboard: Copy is noriba's own command.
    choose_menu(&w.h, MenuCommand::Copy);
    w.settle(300);
    assert_eq!(
        w.eval("window.__ev.join()"),
        "\"\"",
        "the page was not asked"
    );

    click_page(&w);
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    select_paragraph(&w);
    choose_menu(&w.h, MenuCommand::Copy);
    w.until_eval("window.__ev.join()", "\"copy:copy me\"");
    choose_menu(&w.h, MenuCommand::Paste);
    w.until_eval("window.__ev.join()", "\"copy:copy me,paste:copy me\"");
    assert_eq!(
        pasteboard.changeCount(),
        changes,
        "the test left the user's pasteboard alone"
    );
}

/// A Command chord through AppKit's key-equivalent search: the window's
/// (content view first), then the main menu's.
fn send_chord(h: &MacHarness, flags: F, chars: &str, code: u16) -> bool {
    let ev = events::key_down(h.window_number(), flags, chars, chars, code);
    h.main.window.performKeyEquivalent(&ev)
        || h.main.app.mainMenu().unwrap().performKeyEquivalent(&ev)
}

pub fn cut_select_all_undo_and_redo_chords_reach_the_focused_page() {
    let w = Web::open(&[("/a", page("A", EDIT_PAGE))], "/a");
    w.until_url("/a");
    let pasteboard = NSPasteboard::generalPasteboard();
    let changes = pasteboard.changeCount();
    click_page(&w);
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    w.h.take_key_routed();

    // Cmd+A selects everything in the page.
    w.eval("getSelection().removeAllRanges(); 1");
    assert!(send_chord(&w.h, F::Command, "a", kc::A));
    w.until("everything is selected", |w| {
        w.eval("getSelection().toString()").contains("copy me")
    });
    // Cmd+X cuts (the page sees the event).
    assert!(send_chord(&w.h, F::Command, "x", kc::X));
    w.until("the cut event", |w| {
        w.eval("window.__ev.join()").starts_with("\"cut:")
    });
    // Cmd+Z undoes and Shift+Cmd+Z redoes an edit in a field.
    w.eval(
        "{ const i = document.getElementById('i'); i.focus(); i.setSelectionRange(3, 3); \
         document.execCommand('insertText', false, 'xyz'); } 1",
    );
    w.until_eval("document.getElementById('i').value", "\"abcxyz\"");
    assert!(send_chord(&w.h, F::Command, "z", kc::Z));
    w.until_eval("document.getElementById('i').value", "\"abc\"");
    assert!(send_chord(&w.h, F::Command | F::Shift, "Z", kc::Z));
    w.until_eval("document.getElementById('i').value", "\"abcxyz\"");
    // None of them went to noriba's router.
    assert_eq!(
        w.h.take_key_routed(),
        Vec::new(),
        "the router was not asked"
    );
    assert_eq!(
        pasteboard.changeCount(),
        changes,
        "the test left the user's pasteboard alone"
    );
}

pub fn exactly_one_of_the_viewer_page_and_the_browser_page_is_shown() {
    let dir = HarnessDir::new();
    let doc = dir.path().join("a.md");
    std::fs::write(&doc, "# File\n").unwrap();
    let http = super::browser::HttpFixture::start();
    http.route("/a", page("A", "a"));
    let h = MacHarness::boot_with_viewer(dir);
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    h.with_app(|a| a.test_seed_fake_session_inactive());
    h.with_app(|a| a.open_viewer(tid, doc));
    let services = h.main_window_services();
    let wait = |what: &str, cond: &dyn Fn() -> bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !cond() {
            assert!(std::time::Instant::now() < deadline, "timed out: {what}");
            h.render();
            h.pump();
        }
    };
    wait("the viewer page is shown", &|| {
        services.test_viewer_hidden() == Some(false)
    });
    // A URL opens: the web pane comes forward and the viewer page hides.
    let url = WebUrl::parse(&http.url("/a")).unwrap();
    h.with_app(|a| a.open_url_in_browser(tid, url));
    let shown = || {
        (
            services.test_viewer_hidden() == Some(false),
            services
                .test_browser_page(tid)
                .is_some_and(|p| !p.isHidden()),
        )
    };
    wait("only the browser page is shown", &|| {
        shown() == (false, true)
    });
    assert_eq!(h.main.container.subviews().count(), 3);
    // The pane switch brings the file forward again, and back.
    h.with_app(|a| a.dispatch(WidgetAction::PaneSwitch(tid, PaneFront::File)));
    wait("only the viewer page is shown", &|| {
        shown() == (true, false)
    });
    h.with_app(|a| a.dispatch(WidgetAction::PaneSwitch(tid, PaneFront::Web)));
    wait("only the browser page is shown again", &|| {
        shown() == (false, true)
    });
}

pub fn only_the_declared_terminals_page_is_shown() {
    let w = Web::open(&[("/a", page("A", "a")), ("/b", page("B", "b"))], "/a");
    w.until_url("/a");
    // The other terminal comes forward and opens a page of its own.
    let (tid, other) = (w.tid, w.other);
    let url = WebUrl::parse(&w.http.url("/b")).unwrap();
    w.h.with_app(|a| {
        a.set_active_terminal(other);
        a.open_url_in_browser(other, url);
    });
    let hidden = |w: &Web, t| w.services().test_browser_page(t).map(|p| p.isHidden());
    w.until("only the other terminal's page is shown", |w| {
        hidden(w, tid) == Some(true) && hidden(w, other) == Some(false)
    });
    assert_eq!(
        w.services().test_browser_page_count(),
        2,
        "one page per terminal"
    );
    // Back to the first terminal: its page (and its history) is still there.
    w.h.with_app(|a| a.set_active_terminal(tid));
    w.until("only the first terminal's page is shown", |w| {
        hidden(w, tid) == Some(false) && hidden(w, other) == Some(true)
    });
    assert_eq!(w.eval("document.title"), "\"A\"");
}
