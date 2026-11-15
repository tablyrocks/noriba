//! #169: who may give a browser page the keyboard (spec §4 [focus]), the
//! Edit menu and edit chords of a focused page (spec §5.5), and the page
//! sharing the pane with the viewer page.

use super::browser::{Web, page};
use crate::keys::display_order;
use noriba_gui::app::MenuCommand;
use noriba_gui::browser::event::BrowserEvent;
use noriba_gui::browser::pane::PaneFront;
use noriba_gui::dispatch::WidgetAction;
use noriba_gui::platform::macos::browser as host;
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::events::{self, kc};
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_viewer::protocol::Slot;
use noriba_viewer::web::WebUrl;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{ClassType, sel};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventModifierFlags as F, NSEventType as T, NSMenuItem, NSPasteboard,
    NSView, NSWindow,
};
use objc2_foundation::NSPoint;

fn terminal_is_first_responder(h: &MacHarness) -> bool {
    let terminal: &AnyObject = h.main.view.as_ref();
    h.main
        .window
        .firstResponder()
        .is_some_and(|r| std::ptr::eq::<AnyObject>(r.as_ref(), terminal))
}

fn app_focused(w: &Web) -> bool {
    w.h.with_app(|a| a.test_browser_focused())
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
pub fn click_page(w: &Web) {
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

/// The Edit menu item of `cmd`, validated as AppKit does before showing it.
fn menu_item(h: &MacHarness, cmd: MenuCommand) -> Retained<NSMenuItem> {
    let main = h.main.app.mainMenu().expect("a main menu");
    for item in main.itemArray().iter() {
        if let Some(sub) = item.submenu()
            && let Some(found) = sub.itemWithTag(cmd.tag())
        {
            sub.update();
            return found;
        }
    }
    panic!("no menu item for {cmd:?}");
}

/// Choose the Edit menu item of `cmd` as a click would (validation first).
fn choose_menu(h: &MacHarness, cmd: MenuCommand) {
    let item = menu_item(h, cmd);
    // SAFETY: main thread; the menu holding the item keeps it alive.
    let menu = unsafe { item.menu() }.expect("the item's menu");
    menu.performActionForItemAtIndex(menu.indexOfItem(&item));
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
    // The chords take the same way. The container leaves Cmd+C / Cmd+V to
    // the page (it does not ask the router); the page does not use them as
    // key equivalents, so AppKit's search goes on to the main menu, whose
    // Copy / Paste items carry them. (WebKit re-sends a key equivalent it
    // did not use to the key window, which the harness window never is, so
    // the menu's half of the search is driven here directly.)
    let win = w.h.window_number();
    let menu = w.h.main.app.mainMenu().expect("a main menu");
    w.h.take_key_routed();
    for (chars, code, want) in [
        ("c", kc::C, "\"copy:copy me,paste:copy me,copy:copy me\""),
        (
            "v",
            kc::V,
            "\"copy:copy me,paste:copy me,copy:copy me,paste:copy me\"",
        ),
    ] {
        let ev = events::key_down(win, F::Command, chars, chars, code);
        assert!(
            !w.h.main.container.test_would_ask_router(&ev),
            "Cmd+{chars} is the page's"
        );
        assert!(
            menu.performKeyEquivalent(&ev),
            "the Edit menu takes Cmd+{chars}"
        );
        w.until_eval("window.__ev.join()", want);
    }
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

/// WebKit sends a Command chord the page did not use once more, through
/// `-[NSApplication sendEvent:]`, which hands a key event to the key
/// window. The harness window is never key, so while this lives every
/// keydown given to `sendEvent:` is handed to the harness window's
/// key-equivalent search instead: WebKit's real second pass, with only the
/// key-window hop replaced.
///
/// `sendEvent:` itself is replaced for that (once per process, passing
/// everything on while no bridge lives). A local event monitor is not
/// enough: in some application states AppKit does not call one for an
/// event given to `sendEvent:` directly, and the resend went unseen.
struct ResentKeys {
    seen: Rc<Cell<u32>>,
}

type SendEvent = unsafe extern "C-unwind" fn(&NSApplication, Sel, &NSEvent);

/// The window keydowns are handed to, and how many were.
type Bridge = (Retained<NSWindow>, Rc<Cell<u32>>);

thread_local! {
    /// The living bridge.
    static BRIDGE: RefCell<Option<Bridge>> = const { RefCell::new(None) };
    /// AppKit's own `sendEvent:`, once replaced.
    static APPKIT_SEND_EVENT: Cell<Option<SendEvent>> = const { Cell::new(None) };
}

/// `sendEvent:` while replaced: a keydown goes to the bridge when one
/// lives, everything else to AppKit.
unsafe extern "C-unwind" fn send_event(app: &NSApplication, cmd: Sel, event: &NSEvent) {
    let bridge = BRIDGE.with(|b| b.borrow().clone());
    match bridge {
        Some((window, seen)) if event.r#type() == T::KeyDown => {
            seen.set(seen.get() + 1);
            window.performKeyEquivalent(event);
        }
        _ => {
            if let Some(original) = APPKIT_SEND_EVENT.with(Cell::get) {
                // SAFETY: AppKit's own implementation, with the arguments
                // this method was called with.
                unsafe { original(app, cmd, event) }
            }
        }
    }
}

impl ResentKeys {
    fn bridge(h: &MacHarness) -> ResentKeys {
        if APPKIT_SEND_EVENT.with(Cell::get).is_none() {
            let method = h
                .main
                .app
                .class()
                .instance_method(sel!(sendEvent:))
                .expect("-[NSApplication sendEvent:]");
            // SAFETY: main thread; both implementations take the event and
            // return nothing (`v@:@`), and the old one is kept to be called.
            unsafe {
                let original = objc2::ffi::method_setImplementation(
                    std::ptr::from_ref(method).cast_mut(),
                    std::mem::transmute::<SendEvent, objc2::runtime::Imp>(send_event),
                )
                .expect("the implementation of sendEvent:");
                APPKIT_SEND_EVENT.with(|o| {
                    o.set(Some(std::mem::transmute::<objc2::runtime::Imp, SendEvent>(
                        original,
                    )));
                });
            }
        }
        let seen = Rc::new(Cell::new(0));
        BRIDGE.with(|b| *b.borrow_mut() = Some((h.main.window.clone(), seen.clone())));
        ResentKeys { seen }
    }

    /// How many keydowns WebKit sent back so far.
    fn count(&self) -> u32 {
        self.seen.get()
    }

    /// Wait until WebKit sent `n` keydowns back; a timeout says what the
    /// page saw.
    fn wait_for(&self, w: &Web, n: u32) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while self.count() < n {
            w.settle(20);
            assert!(
                std::time::Instant::now() < deadline,
                "WebKit sent {} of {n} chords back: page keys {}, selection {}",
                self.count(),
                w.eval("window.__k.join()"),
                w.eval("getSelection().toString()"),
            );
        }
    }
}

impl Drop for ResentKeys {
    fn drop(&mut self) {
        BRIDGE.with(|b| *b.borrow_mut() = None);
    }
}

/// The page records every keydown it gets (`__k`) next to the clipboard
/// events of [`EDIT_PAGE`].
const KEY_LOG: &str = "<script>window.__k = []; document.addEventListener('keydown', e => \
    window.__k.push((e.metaKey ? 'cmd+' : '') + (e.shiftKey ? 'shift+' : '') + e.key.toLowerCase()));\
    </script>";

/// A Command chord through AppKit's key-equivalent search: the window's
/// (content view first), then the main menu's.
fn send_chord(h: &MacHarness, flags: F, chars: &str, code: u16) -> bool {
    let ev = events::key_down(h.window_number(), flags, chars, chars, code);
    h.main.window.performKeyEquivalent(&ev)
        || h.main.app.mainMenu().unwrap().performKeyEquivalent(&ev)
}

pub fn cut_select_all_undo_and_redo_chords_reach_the_focused_page() {
    let body = format!("{EDIT_PAGE}{KEY_LOG}");
    let w = Web::open(&[("/a", page("A", &body))], "/a");
    w.until_url("/a");
    let pasteboard = NSPasteboard::generalPasteboard();
    let changes = pasteboard.changeCount();
    click_page(&w);
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    w.h.take_key_routed();
    let resent = ResentKeys::bridge(&w.h);

    // Cmd+A selects everything in the page: the page's script sees the
    // key first, and the native action runs when WebKit sends the chord
    // back unused.
    w.eval("getSelection().removeAllRanges(); 1");
    assert!(send_chord(&w.h, F::Command, "a", kc::A));
    w.until_eval("window.__k.join()", "\"cmd+a\"");
    resent.wait_for(&w, 1);
    w.until("everything is selected", |w| {
        w.eval("getSelection().toString()").contains("copy me")
    });
    assert_eq!(resent.count(), 1, "WebKit sent the chord back once");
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
    assert_eq!(
        w.eval("window.__k.join()"),
        "\"cmd+a,cmd+x,cmd+z,cmd+shift+z\"",
        "the page saw every chord"
    );
    assert_eq!(resent.count(), 4, "each came back once");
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

pub fn a_page_that_uses_an_edit_chord_keeps_it() {
    // An editor of its own: the page takes Cmd+A / Cmd+X / Cmd+Z /
    // Shift+Cmd+Z in its script and cancels the default.
    let body = format!(
        "{EDIT_PAGE}{KEY_LOG}<script>document.addEventListener('keydown', e => \
         {{ if (e.metaKey) e.preventDefault(); }});</script>"
    );
    let w = Web::open(&[("/a", page("A", &body))], "/a");
    w.until_url("/a");
    click_page(&w);
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    w.h.take_key_routed();
    let resent = ResentKeys::bridge(&w.h);
    w.eval(
        "{ const i = document.getElementById('i'); i.focus(); i.setSelectionRange(3, 3); \
         document.execCommand('insertText', false, 'xyz'); getSelection().removeAllRanges(); \
         i.blur(); } 1",
    );
    for (flags, chars, code, want) in [
        (F::Command, "a", kc::A, "\"cmd+a\""),
        (F::Command, "x", kc::X, "\"cmd+a,cmd+x\""),
        (F::Command, "z", kc::Z, "\"cmd+a,cmd+x,cmd+z\""),
        (
            F::Command | F::Shift,
            "Z",
            kc::Z,
            "\"cmd+a,cmd+x,cmd+z,cmd+shift+z\"",
        ),
    ] {
        assert!(send_chord(&w.h, flags, chars, code), "{chars} was taken");
        w.until_eval("window.__k.join()", want);
    }
    w.settle(500);
    // No native action ran: nothing selected, nothing cut, nothing undone.
    assert_eq!(w.eval("getSelection().toString()"), "\"\"");
    assert_eq!(w.eval("window.__ev.join()"), "\"\"");
    assert_eq!(w.eval("document.getElementById('i').value"), "\"abcxyz\"");
    assert_eq!(resent.count(), 0, "WebKit sent nothing back");
    assert_eq!(
        w.h.take_key_routed(),
        Vec::new(),
        "the router was not asked"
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

pub fn a_right_press_in_the_page_gives_it_the_keyboard() {
    let w = Web::open(&[("/a", page("A", "<p>text</p>"))], "/a");
    w.until_url("/a");
    w.take_events();
    // The context menu the press opens is cancelled at once.
    host::test_probe_menus(true);
    let at = body_center(&w);
    let hit = w.h.container_hit_test(at).expect("a view under the press");
    let container: &NSView = w.h.main.container.as_super();
    let in_window = container.convertPoint_toView(at, None);
    let win = w.h.window_number();
    hit.rightMouseDown(&events::mouse(
        T::RightMouseDown,
        win,
        in_window,
        F::empty(),
        1,
    ));
    hit.rightMouseUp(&events::mouse(
        T::RightMouseUp,
        win,
        in_window,
        F::empty(),
        1,
    ));
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    assert_eq!(focus_events(&w), vec![true], "reported once");
    w.settle(300);
    host::test_probe_menus(false);
    host::test_take_probed_menus();
}

/// Edit > Copy / Paste are noriba's own commands: the items are enabled
/// only when the App says so (not kept enabled for the page), and their
/// action arrives at the App as a menu command, not at the page.
fn assert_the_app_owns_copy_and_paste(w: &Web, when: &str) {
    w.h.take_dispatched();
    for cmd in [MenuCommand::Copy, MenuCommand::Paste] {
        let item = menu_item(&w.h, cmd);
        let enabled_by_app = w.h.with_app(|a| a.menu_item_enabled(cmd));
        assert_eq!(
            item.isEnabled(),
            enabled_by_app,
            "{when}: {cmd:?} follows the App"
        );
        // The action itself, as a click on an enabled item sends it.
        let (action, target) = (item.action().unwrap(), item.target().unwrap());
        let sender: &AnyObject = &item;
        // SAFETY: main thread; the item's own action, target and sender.
        unsafe {
            w.h.main
                .app
                .sendAction_to_from(action, Some(&target), Some(sender))
        };
    }
    let menus: Vec<MenuCommand> =
        w.h.take_dispatched()
            .into_iter()
            .filter_map(|i| match i {
                PendingInput::Menu(cmd) => Some(cmd),
                _ => None,
            })
            .collect();
    assert_eq!(
        menus,
        vec![MenuCommand::Copy, MenuCommand::Paste],
        "{when}: the App got the commands"
    );
}

/// Spec §5.5 / `invariants.md` §8: while a noriba modal is in front, the
/// page behind it (still the main window's first responder) gets neither
/// the Edit menu's actions nor the edit chords: from the moment the modal's
/// native surface is declared (before its sheet exists), and while the
/// sheet is attached.
pub fn edit_actions_do_not_reach_a_page_behind_a_sheet() {
    let w = Web::open(&[("/a", page("A", EDIT_PAGE))], "/a");
    w.until_url("/a");
    click_page(&w);
    w.until("the page has the keyboard", |w| {
        w.h.main.container.browser_page_has_focus() && app_focused(w)
    });
    select_paragraph(&w);
    w.settle(200);
    // An executable download asks. The event is handed to the App directly
    // and one frame is rendered without pumping the main queue, so the
    // modal's native surface is declared but its sheet is not attached yet.
    let tid = w.tid;
    let generation = w.services().test_browser_surface().unwrap().generation;
    w.h.with_app(|a| {
        a.on_browser_event(
            tid,
            generation,
            BrowserEvent::DownloadConfirm {
                request: 4242,
                file_name: "setup.dmg".into(),
            },
        );
    });
    w.h.render();
    assert!(
        w.services().modal_surface_is_native() && w.h.main.window.attachedSheet().is_none(),
        "the modal is declared and no sheet is attached yet"
    );
    assert!(
        w.h.main.container.browser_page_has_focus(),
        "the page is still the main window's first responder"
    );
    assert_the_app_owns_copy_and_paste(&w, "declared, no sheet yet");
    // The edit chords the container would send to a focused page are not
    // sent (what they would have done shows below, once the page answers).
    let win = w.h.window_number();
    for (chars, code) in [("x", kc::X), ("a", kc::A)] {
        let ev = events::key_down(win, F::Command, chars, chars, code);
        w.h.main.container.performKeyEquivalent(&ev);
    }

    // The sheet attaches: the same holds while it is in front.
    w.h.wait_for_sheets(1);
    assert!(w.h.main.window.attachedSheet().is_some());
    assert!(
        w.h.main.container.browser_page_has_focus(),
        "the page is still the main window's first responder"
    );
    assert_the_app_owns_copy_and_paste(&w, "sheet attached");
    // The edit chords are not sent to the page either.
    send_chord(&w.h, F::Command, "x", kc::X);
    send_chord(&w.h, F::Command, "a", kc::A);
    send_chord(&w.h, F::Command, "c", kc::C);
    send_chord(&w.h, F::Command, "v", kc::V);
    w.settle(400);
    assert_eq!(
        w.eval("window.__ev.join()"),
        "\"\"",
        "the page behind the sheet got an edit event"
    );
    assert_eq!(
        w.eval("getSelection().toString()"),
        "\"copy me\"",
        "Cmd+A reached the page behind the sheet"
    );
    // With the modal gone and the page still focused, they work again.
    w.h.with_app(|a| a.dispatch(noriba_gui::dispatch::WidgetAction::ModalCancel));
    w.until("the sheet is gone", |w| {
        w.h.main.window.attachedSheet().is_none() && w.h.with_app(|a| a.modal_stack().is_empty())
    });
    choose_menu(&w.h, MenuCommand::Copy);
    w.until_eval("window.__ev.join()", "\"copy:copy me\"");

    // A sheet that is not a noriba modal (the file panel of an upload) is
    // in front of the page just the same.
    noriba_gui::platform::macos::os_state::update_overrides_for_test(|o| {
        o.attached_sheet = Some(true);
    });
    assert!(!w.services().modal_surface_is_native());
    assert_the_app_owns_copy_and_paste(&w, "another sheet attached");
    noriba_gui::platform::macos::os_state::update_overrides_for_test(|o| {
        o.attached_sheet = None;
    });
    w.settle(200);
    assert_eq!(w.eval("window.__ev.join()"), "\"copy:copy me\"");
}
