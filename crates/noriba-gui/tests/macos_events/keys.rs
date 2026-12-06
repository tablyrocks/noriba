//! Key, IME and key-equivalent events through the real `TerminalView`
//! (v0.4.18 Task 6). Command chords use the key-equivalent search
//! (window, then the main menu) because no window is ever key (spec §9.1).

use objc2::msg_send;
use objc2_app_kit::NSEventModifierFlags as F;
use objc2_foundation::{NSRange, NSRect, NSString};

use noriba_config::settings::OptionAsMeta;
use noriba_gui::app::{App, KeyRouted};
use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::events::{self, kc, left_option, right_option};
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_gui::state::ids::ProjectId;
use noriba_gui::state::shell_choice::ShellChoice;

fn outgoing(fake: &std::sync::Mutex<noriba_pty::FakePty>) -> Vec<u8> {
    fake.lock().unwrap().outgoing().to_vec()
}

/// `keyDown:` straight on the view (the path AppKit takes for a non-Command key).
fn key_down(h: &MacHarness, flags: F, chars: &str, ignoring: &str, code: u16) {
    let ev = events::key_down(h.window_number(), flags, chars, ignoring, code);
    h.main.view.keyDown(&ev);
}

/// A Command chord through the key-equivalent order: the window's search
/// (which asks the ContainerView, the window's content view), then the
/// main menu's. `NSApp.sendEvent:` never reaches an inactive app's window
/// (Task 0 Q3 / Q11). Returns what the
/// view's router answered, so a test can prove the chord really went
/// through the view and not only through the menu.
fn send_key(h: &MacHarness, flags: F, chars: &str, ignoring: &str, code: u16) -> Vec<KeyRouted> {
    let ev = events::key_down(h.window_number(), flags, chars, ignoring, code);
    if !h.main.window.performKeyEquivalent(&ev) {
        h.main
            .app
            .mainMenu()
            .expect("main menu")
            .performKeyEquivalent(&ev);
    }
    h.take_key_routed()
}

fn insert_text(h: &MacHarness, s: &str) {
    let text = NSString::from_str(s);
    let none = NSRange::new(usize::MAX >> 1, 0);
    // SAFETY: TerminalView implements insertText:replacementRange:.
    let _: () = unsafe { msg_send![h.view_object(), insertText: &*text, replacementRange: none] };
}

pub fn mev001_special_keys_are_routed_and_consumed() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    key_down(&h, F::empty(), "\u{F700}", "\u{F700}", kc::UP);
    key_down(&h, F::empty(), "\r", "\r", kc::RETURN);
    assert_eq!(
        h.take_key_routed(),
        vec![KeyRouted::Consumed, KeyRouted::Consumed]
    );
    assert_eq!(outgoing(&fake), b"\x1b[A\r");
}

pub fn mev001_plain_letters_are_not_consumed_by_the_router() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    key_down(&h, F::empty(), "a", "a", kc::A);
    // Routing only: what interpretKeyEvents: then does depends on the
    // developer's input source.
    assert_eq!(h.take_key_routed(), vec![KeyRouted::NotConsumed]);
}

pub fn insert_text_reaches_the_pty_verbatim() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    let s = "aé™¥\\日本🎉";
    insert_text(&h, s);
    assert_eq!(outgoing(&fake), s.as_bytes());
    assert!(
        h.take_dispatched()
            .contains(&PendingInput::ImeInsert(s.into()))
    );
}

pub fn mev002_cmd_release_commits_the_project_cycle() {
    let h = MacHarness::new();
    h.with_app(|app| app.test_state_mut().add_project("second".into()));
    h.render();
    let first = h.with_app(|app| app.test_state_mut().active_project);
    let order = h.with_app(display_order);
    let win = h.window_number();
    h.main
        .view
        .flagsChanged(&events::flags_changed(win, F::Command, kc::COMMAND));
    assert_eq!(
        send_key(&h, F::Command, "\u{F701}", "\u{F701}", kc::DOWN),
        vec![KeyRouted::Consumed]
    );
    let (active, front) =
        h.with_app(|app| (app.test_state_mut().active_project, app.project_mru()[0]));
    assert_ne!(
        active, first,
        "the cycle activates the next project at once"
    );
    assert_eq!(
        Some(front),
        first,
        "the MRU reorder is not committed while Cmd is held"
    );
    h.main
        .view
        .flagsChanged(&events::flags_changed(win, F::empty(), kc::COMMAND));
    let dispatched = h.take_dispatched();
    assert_eq!(
        dispatched
            .iter()
            .filter(|i| matches!(i, PendingInput::KeyUp(_)))
            .count(),
        1
    );
    let (active, front) =
        h.with_app(|app| (app.test_state_mut().active_project, app.project_mru()[0]));
    assert_eq!(
        Some(front),
        active,
        "releasing Cmd committed the MRU reorder"
    );
    assert_eq!(
        h.with_app(display_order),
        order,
        "releasing Cmd leaves the display order alone"
    );
}

/// #15: Cmd-Tab hands the key window to another app before Command is
/// released, so the release never reaches noriba; losing key status
/// commits the cycle instead.
pub fn mev046_losing_key_status_commits_the_project_cycle() {
    let h = MacHarness::new();
    h.with_app(|app| app.test_state_mut().add_project("second".into()));
    h.render();
    let first = h.with_app(|app| app.test_state_mut().active_project);
    let win = h.window_number();
    h.main
        .view
        .flagsChanged(&events::flags_changed(win, F::Command, kc::COMMAND));
    assert_eq!(
        send_key(&h, F::Command, "\u{F701}", "\u{F701}", kc::DOWN),
        vec![KeyRouted::Consumed]
    );
    let (active, front) =
        h.with_app(|app| (app.test_state_mut().active_project, app.project_mru()[0]));
    assert_ne!(
        active, first,
        "the cycle activates the next project at once"
    );
    assert_eq!(Some(front), first, "not committed while Cmd is held");
    let _ = h.take_dispatched();
    // SAFETY: a valid AppKit notification name.
    h.notify_window(unsafe { objc2_app_kit::NSWindowDidResignKeyNotification });
    assert_eq!(h.take_dispatched(), vec![PendingInput::Focus(false)]);
    let (active, front) =
        h.with_app(|app| (app.test_state_mut().active_project, app.project_mru()[0]));
    assert_eq!(
        Some(front),
        active,
        "losing key status committed the MRU reorder"
    );
}

/// The sidebar display order, which the project cycle never changes.
pub(crate) fn display_order(app: &mut App) -> Vec<ProjectId> {
    app.test_state_mut().projects.iter().map(|p| p.id).collect()
}

/// MEV-003: the container asks the router once; a bound chord is consumed,
/// an unbound one is returned to AppKit.
pub fn mev003_the_container_consumes_bound_chords_and_returns_unbound_ones() {
    let h = MacHarness::new();
    let container = &h.main.container;
    let win = h.window_number();
    let t = events::key_down(win, F::Command, "t", "t", kc::T);
    let k = events::key_down(win, F::Command, "k", "k", kc::K);
    // Cmd+H is only handed to the container itself, never through NSApp / the menu.
    let hide = events::key_down(win, F::Command, "h", "h", kc::H);
    assert!(container.performKeyEquivalent(&t), "Cmd+T is noriba's");
    assert!(!container.performKeyEquivalent(&k), "Cmd+K is nobody's");
    assert!(
        !container.performKeyEquivalent(&hide),
        "Cmd+H goes back to AppKit"
    );
    assert_eq!(
        h.take_key_routed(),
        vec![
            KeyRouted::Consumed,
            KeyRouted::NotConsumed,
            KeyRouted::NotConsumed
        ],
        "the router was asked exactly once per chord"
    );
}

/// MEV-027: the terminal view itself no longer asks the router, so a chord
/// that reaches it through AppKit's subview search is decided only once.
pub fn mev027_the_terminal_view_never_asks_the_router() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    let t = events::key_down(h.window_number(), F::Command, "t", "t", kc::T);
    assert!(
        !h.main.view.performKeyEquivalent(&t),
        "the terminal view leaves Cmd+T to the container"
    );
    assert!(
        h.take_key_routed().is_empty(),
        "the terminal view did not ask the router"
    );
    h.pump();
    h.pump();
    let before = h.with_app(|app| app.test_fake_spawns().len());
    assert!(h.main.window.performKeyEquivalent(&t), "Cmd+T consumed");
    assert_eq!(
        h.take_key_routed(),
        vec![KeyRouted::Consumed],
        "the window's search asked the router once"
    );
    h.pump();
    h.pump();
    assert_eq!(
        h.with_app(|app| app.test_fake_spawns().len()),
        before + 1,
        "exactly one new terminal"
    );
}

pub fn mev008_ime_marked_text_unmark_and_candidate_rect() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    let marked = NSString::from_str("にほん");
    let sel = NSRange::new(3, 0);
    let none = NSRange::new(usize::MAX >> 1, 0);
    // SAFETY: NSTextInputClient selectors implemented by TerminalView.
    unsafe {
        let _: () = msg_send![h.view_object(), setMarkedText: &*marked, selectedRange: sel, replacementRange: none];
    }
    h.render();
    let has: bool = unsafe { msg_send![h.view_object(), hasMarkedText] };
    assert!(has, "marked text is reported back to the IME");
    let rect: NSRect = unsafe {
        msg_send![h.view_object(), firstRectForCharacterRange: NSRange::new(0, 0), actualRange: std::ptr::null_mut::<NSRange>()]
    };
    // The anchor is in screen coordinates, inside the window, on the
    // cursor row, one cell tall.
    let win_frame = h.main.window.frame();
    let to_screen = |p| h.main.window.convertPointToScreen(p);
    let c00 = to_screen(h.cell_point(0, 0));
    let c01 = to_screen(h.cell_point(0, 1));
    let cell_h = (c01.y - c00.y).abs();
    let cell_w = (to_screen(h.cell_point(1, 0)).x - c00.x).abs();
    assert!(cell_h > 1.0 && cell_w > 1.0);
    assert!(
        (rect.size.height - cell_h).abs() < 1.0,
        "anchor height {} is one cell ({cell_h})",
        rect.size.height
    );
    assert!(
        rect.origin.x >= win_frame.origin.x
            && rect.origin.x + rect.size.width <= win_frame.origin.x + win_frame.size.width
            && rect.origin.y >= win_frame.origin.y
            && rect.origin.y + rect.size.height <= win_frame.origin.y + win_frame.size.height,
        "anchor {rect:?} lies inside the window {win_frame:?}"
    );
    let mid_y = rect.origin.y + rect.size.height / 2.0;
    assert!(
        (mid_y - c00.y).abs() < cell_h / 2.0,
        "anchor is on the cursor row (row 0 centre y {}, anchor centre y {mid_y})",
        c00.y
    );
    assert!(
        rect.origin.x >= c00.x - cell_w && rect.origin.x <= c00.x + 8.0 * cell_w,
        "anchor is at the cursor column (within the 6-cell preedit)"
    );
    unsafe {
        let _: () = msg_send![h.view_object(), unmarkText];
    }
    let dispatched = h.take_dispatched();
    assert!(
        dispatched
            .iter()
            .any(|i| matches!(i, PendingInput::ImeSetMarked { text, .. } if text == "にほん"))
    );
    assert!(dispatched.contains(&PendingInput::ImeUnmark));
    assert_eq!(
        outgoing(&fake),
        "にほん".as_bytes(),
        "unmarkText commits the preedit (mac.3)"
    );
}

pub fn key004_unbound_cmd_chords_insert_nothing() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    // Each chord must really reach the view's router (and be refused).
    // AppKit then sends an unhandled chord to the first responder as
    // `keyDown:`: step 0 must drop it before routing (nothing logged) and
    // before `interpretKeyEvents:`.
    for (chars, code) in [("k", kc::K), ("\u{F729}", kc::HOME), ("\r", kc::RETURN)] {
        assert_eq!(
            send_key(&h, F::Command, chars, chars, code),
            vec![KeyRouted::NotConsumed]
        );
        key_down(&h, F::Command, chars, chars, code);
        assert!(
            h.take_key_routed().is_empty(),
            "keyDown: of Cmd chord {chars:?} is dropped before routing"
        );
    }
    h.pump();
    assert!(
        outgoing(&fake).is_empty(),
        "nothing reached the shell: {:?}",
        outgoing(&fake)
    );
}

// Synthesized keys bypass the input method (Task 0 Q2), so these assert
// routing and "no ESC" only; characters are proven by
// `insert_text_reaches_the_pty_verbatim`. The dead-key half stays manual.

pub fn key007_right_option_is_not_meta() {
    let h = MacHarness::new(); // default option_as_meta = left
    let (_tid, fake) = h.seed_fake_session();
    key_down(&h, right_option(), "´", "e", kc::E);
    key_down(&h, right_option(), "™", "2", kc::TWO);
    assert_eq!(
        h.take_key_routed(),
        vec![KeyRouted::NotConsumed, KeyRouted::NotConsumed]
    );
    assert!(
        !outgoing(&fake).contains(&0x1b),
        "right Option never sends ESC"
    );
}

pub fn key009_jis_yen_with_option_is_never_meta() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    key_down(&h, left_option(), "\\", "¥", kc::JIS_YEN);
    assert_eq!(h.take_key_routed(), vec![KeyRouted::NotConsumed]);
    assert!(!outgoing(&fake).contains(&0x1b), "never Meta");
    // The characters themselves arrive through insertText:.
    insert_text(&h, "\\");
    insert_text(&h, "¥");
    assert!(
        outgoing(&fake).ends_with("\\¥".as_bytes()),
        "backslash and yen reach the shell verbatim"
    );
}

pub fn key011_modal_open_left_option_goes_to_appkit_and_meta_returns_after_close() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    assert_eq!(
        send_key(&h, F::Command, "n", "n", kc::N),
        vec![KeyRouted::Consumed],
        "Cmd+N went through the view"
    );
    assert_eq!(h.with_app(|app| app.modal_stack().len()), 1);
    key_down(&h, left_option(), "∫", "b", kc::B);
    assert_eq!(
        h.take_key_routed(),
        vec![KeyRouted::NotConsumed],
        "modal open: left Option+B is left to AppKit"
    );
    assert!(
        outgoing(&fake).is_empty(),
        "nothing reached the shell while the modal was open"
    );
    key_down(&h, F::empty(), "\u{1b}", "\u{1b}", kc::ESCAPE);
    // Closing animates: render until the modal has left the stack.
    h.pump_until("the modal to close", |h| {
        h.render();
        h.with_app(|app| app.modal_stack().is_empty())
    });
    h.take_key_routed();
    // Meta is decided by the router before interpretKeyEvents:, so the
    // bytes no longer depend on the input source.
    key_down(&h, left_option(), "∫", "b", kc::B);
    assert_eq!(h.take_key_routed().last(), Some(&KeyRouted::Consumed));
    assert_eq!(outgoing(&fake), b"\x1bb", "left Option+B is Meta again");
}

pub fn key008_option_arrows_are_word_motion_through_the_view() {
    for setting in [OptionAsMeta::Left, OptionAsMeta::Both, OptionAsMeta::Off] {
        let mut settings = noriba_config::settings::SettingsState::default();
        settings.keyboard.option_as_meta = setting;
        let dir = HarnessDir::new();
        let h = MacHarness::boot(&dir, settings);
        let (_tid, fake) = h.seed_fake_session();
        key_down(&h, left_option(), "\u{F702}", "\u{F702}", kc::LEFT);
        assert_eq!(
            h.take_key_routed(),
            vec![KeyRouted::Consumed],
            "{setting:?}"
        );
        let out = outgoing(&fake);
        assert!(
            !out.is_empty() && out[0] == 0x1b,
            "{setting:?}: word motion is an ESC sequence, got {out:?}"
        );
    }
}

pub fn menu005_bound_chords_run_exactly_once() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    assert_eq!(
        send_key(&h, F::Command, "t", "t", kc::T),
        vec![KeyRouted::Consumed],
        "Cmd+T went through the view"
    );
    h.pump();
    h.pump();
    assert_eq!(
        h.with_app(|app| app.test_fake_spawns().len()),
        1,
        "Cmd+T spawned once (the menu did not fire too)"
    );
    // Final review I3a: the one spawn is the login-shell launch (`-l`;
    // `hook_dir = None`, so the plain launch), not some other shell.
    let (spawned, expected) = h.with_app(|app| {
        let s = &app.test_fake_spawns()[0];
        let (spec, _) = app.launch_spec(&ShellChoice::LoginShell, 80, 24, None);
        ((s.exe.clone(), s.args.clone()), (spec.exe, spec.args))
    });
    assert_eq!(spawned, expected, "Cmd+T launched the login shell");
    assert!(
        spawned.1.iter().any(|a| a == "-l"),
        "a login shell is started with -l: {:?}",
        spawned.1
    );
    assert!(
        h.with_app(|app| app.modal_stack().is_empty()),
        "one login shell: no picker modal (SESS-007)"
    );
    assert_eq!(
        send_key(&h, F::Command, "w", "w", kc::W),
        vec![KeyRouted::Consumed]
    );
    h.pump();
    assert_eq!(
        h.with_app(|app| app
            .modal_stack()
            .iter()
            .map(|m| m.form.kind_name())
            .collect::<Vec<_>>()),
        vec!["CloseTerminal"],
        "Cmd+W opened one CloseTerminal modal"
    );
}

/// MEV-040 (v0.5.1): ⌘B goes through the container's key equivalent into
/// the router and toggles the sidebar once — the View menu's ⌘B item does
/// not fire a second time (which would toggle it straight back).
pub fn mev040_cmd_b_toggles_the_sidebar_exactly_once() {
    let h = MacHarness::new();
    let (_tid, _fake) = h.seed_fake_session();
    assert!(!h.with_app(|app| app.state().sidebar_collapsed));
    assert_eq!(
        send_key(&h, F::Command, "b", "b", kc::B),
        vec![KeyRouted::Consumed],
        "Cmd+B went through the view"
    );
    h.pump();
    assert!(
        h.with_app(|app| app.state().sidebar_collapsed),
        "Cmd+B collapsed the sidebar once"
    );
    assert_eq!(
        send_key(&h, F::Command, "b", "b", kc::B),
        vec![KeyRouted::Consumed]
    );
    h.pump();
    assert!(!h.with_app(|app| app.state().sidebar_collapsed));
}
