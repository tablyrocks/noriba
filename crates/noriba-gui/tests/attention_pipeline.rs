//! v0.4.23: titles, notification OSCs and BELs from a session turn into
//! `AppState::attention`, the taskbar / Dock request and the bell badge
//! rules (spec §2.5 / §2.6). Runs on both OSes (`App::new_test_app`).

use std::sync::{Arc, Mutex};

use noriba_config::BellStyle;
use noriba_gui::app::App;
use noriba_gui::state::ids::TerminalId;
use noriba_pty::FakePty;

struct Fx {
    app: App,
    active: (TerminalId, Arc<Mutex<FakePty>>),
    background: (TerminalId, Arc<Mutex<FakePty>>),
}

fn fx() -> Fx {
    let mut app = App::new_test_app().expect("test app");
    app.settings.terminal.bell = BellStyle::All;
    app.set_window_active_for_test(true);
    let active = app.test_seed_fake_session();
    let background = app.test_seed_fake_session_inactive();
    Fx {
        app,
        active,
        background,
    }
}

impl Fx {
    fn feed(&mut self, which: &(TerminalId, Arc<Mutex<FakePty>>), bytes: &[u8]) {
        which.1.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
        self.app.test_run_notification_syncs();
    }
    fn waiting(&self, tid: TerminalId) -> bool {
        self.app.state().attention.contains_key(&tid)
    }
}

#[test]
fn an_agent_waiting_title_marks_the_terminal_waiting() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07"); // "✳ Claude Code"
    assert!(f.waiting(bg.0));
    f.feed(&bg, b"\x1b]0;\xe2\x97\x90 Fix\x07"); // "◐ Fix"
    assert!(!f.waiting(bg.0));
}

#[test]
fn a_notification_osc_marks_the_terminal_waiting() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]9;Agent turn complete\x07");
    assert!(f.waiting(bg.0));
}

#[test]
fn a_bell_from_a_plain_shell_keeps_the_bell_badge_and_no_attention() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x07");
    assert!(!f.waiting(bg.0));
    assert!(f.app.state().unread_bells.contains(&bg.0));
}

#[test]
fn an_agent_bell_waits_without_the_bell_badge() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]0;\xe2\xa0\x8b thread\x07"); // "⠋ thread" (working)
    let sounds = f.app.bell_sound_call_count();
    f.feed(&bg, b"\x07");
    assert!(f.waiting(bg.0));
    assert!(
        !f.app.state().unread_bells.contains(&bg.0),
        "no 🔊 on a waiting terminal"
    );
    assert_eq!(
        f.app.bell_sound_call_count(),
        sounds + 1,
        "BellStyle::All still sounds"
    );
}

#[test]
fn bell_style_off_still_feeds_attention() {
    let mut f = fx();
    f.app.settings.terminal.bell = BellStyle::Off;
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]0;\xe2\xa0\x8b thread\x07");
    f.feed(&bg, b"\x07");
    assert!(f.waiting(bg.0));
}

#[test]
fn entering_in_the_background_flashes_once() {
    let mut f = fx();
    f.app.set_window_active_for_test(false);
    let bg = f.background.clone();
    let before = f.app.flash_taskbar_call_count();
    f.feed(&bg, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    assert_eq!(f.app.flash_taskbar_call_count(), before + 1);
    // Still waiting: more cues do not flash again.
    f.feed(&bg, b"\x1b]9;again\x07");
    assert_eq!(f.app.flash_taskbar_call_count(), before + 1);
}

#[test]
fn entering_in_the_foreground_does_not_flash() {
    let mut f = fx();
    let bg = f.background.clone();
    let before = f.app.flash_taskbar_call_count();
    f.feed(&bg, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    assert_eq!(f.app.flash_taskbar_call_count(), before);
}

#[test]
fn killing_an_agent_mid_work_leaves_no_badge() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]133;C\x1b\\\x1b]0;\xe2\x97\x90 work\x07");
    // Ctrl+C: the prompt hook retitles and OSC 133 D arrives in one chunk.
    f.feed(&bg, b"\x1b]133;D;130\x1b\\\x1b]0;pwsh\x07");
    assert!(!f.waiting(bg.0));
}

#[test]
fn closing_a_terminal_forgets_its_attention() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]9;hi\x07");
    f.app.test_close_terminal(bg.0);
    assert!(!f.waiting(bg.0));
}

#[test]
fn the_dead_transition_clears_an_existing_wait() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]9;hi\x07");
    assert!(f.waiting(bg.0));
    f.app.simulate_session_exit(bg.0, Some(1), false);
    assert!(!f.waiting(bg.0), "Dead clears it");
}

#[test]
fn a_dead_session_does_not_enter_from_queued_cues() {
    // Spec §2.6-4: an agent that was working (tracker not waiting) dies
    // with a notification and a BEL still queued; neither may enter.
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]9;hi\x07");
    assert!(f.waiting(bg.0));
    f.feed(&bg, b"\x1b]0;\xe2\x97\x90 work\x07"); // "◐ work"
    assert!(!f.waiting(bg.0), "working title exits the wait");
    f.app.simulate_session_exit(bg.0, Some(1), false);
    let tid = bg.0;
    f.app.test_push_session_bytes(tid, b"\x1b]9;late\x07\x07");
    f.app.test_run_notification_syncs();
    assert!(!f.waiting(tid));
}

#[test]
fn reconnect_does_not_reenter_from_the_stale_title() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    f.app.simulate_session_exit(bg.0, Some(1), false);
    let fresh = Arc::new(Mutex::new(FakePty::new()));
    f.app
        .reconnect_terminal_with_pty(bg.0, noriba_gui::session::fake_pty_box(fresh.clone()));
    f.app.test_pump_all_sessions();
    f.app.test_run_notification_syncs();
    assert!(!f.waiting(bg.0));
}

#[test]
fn the_active_terminal_waits_too() {
    // Attention is a state, not an unread mark (spec §0): the terminal the
    // user is looking at is marked waiting as well.
    let mut f = fx();
    let active = f.active.clone();
    f.feed(&active, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    assert!(f.waiting(active.0));
}

fn notify_active(f: &mut Fx) -> TerminalId {
    let a = f.active.clone();
    f.feed(&a, b"\x1b]9;waiting\x07");
    assert!(f.waiting(a.0));
    a.0
}

#[test]
fn typing_ends_a_notification_wait() {
    let mut f = fx();
    let tid = notify_active(&mut f);
    assert!(f.app.handle_char('y'));
    assert!(!f.waiting(tid));
}

#[test]
fn an_ime_commit_ends_a_notification_wait() {
    let mut f = fx();
    let tid = notify_active(&mut f);
    f.app.commit_composition("はい".to_string());
    assert!(!f.waiting(tid));
}

#[test]
fn a_paste_ends_a_notification_wait() {
    let mut f = fx();
    let tid = notify_active(&mut f);
    f.app.test_send_as_paste("yes");
    assert!(!f.waiting(tid));
}

#[test]
fn typing_does_not_end_a_title_wait() {
    let mut f = fx();
    let a = f.active.clone();
    f.feed(&a, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    f.app.handle_char('y');
    assert!(f.waiting(a.0), "the agent's title decides");
}
