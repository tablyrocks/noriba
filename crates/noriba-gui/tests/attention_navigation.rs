//! Integration tests for OSC 7501 selective acknowledgment and Ctrl+Shift+J navigation (D4, D5).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use noriba_config::BellStyle;
use noriba_gallery::widgets::WaitKind;
use noriba_gui::app::App;
use noriba_gui::shortcut::ShortcutAction;
use noriba_gui::state::ids::TerminalId;
use noriba_pty::FakePty;

struct Fx {
    app: App,
    _active: (TerminalId, Arc<Mutex<FakePty>>),
}

fn fx() -> Fx {
    let mut app = App::new_test_app().expect("test app");
    app.settings.terminal.bell = BellStyle::All;
    app.set_window_active_for_test(true);
    let _active = app.test_seed_fake_session();
    Fx { app, _active }
}

impl Fx {
    fn spawn_terminal(&mut self) -> (TerminalId, Arc<Mutex<FakePty>>) {
        self.app.test_seed_fake_session_inactive()
    }

    fn feed(&mut self, which: &(TerminalId, Arc<Mutex<FakePty>>), bytes: &[u8]) {
        which.1.lock().unwrap().push_incoming(bytes);
        self.app.test_pump_all_sessions();
        self.app.test_run_notification_syncs();
    }

    fn waiting(&self, tid: TerminalId) -> bool {
        self.app.state().attention.contains_key(&tid)
    }

    fn wait_kind(&self, tid: TerminalId) -> Option<WaitKind> {
        self.app
            .state()
            .attention
            .get(&tid)
            .and_then(|a| a.wait_kind())
    }
}

/// D5: Done (✅) and Error (❌) are cleared when the terminal is activated.
#[test]
fn terminal_activation_clears_done_and_error() {
    let mut f = fx();
    let bg_done = f.spawn_terminal();
    let bg_err = f.spawn_terminal();

    // Done wait kind
    f.feed(&bg_done, b"\x1b]7501;state=done\x07");
    assert!(f.waiting(bg_done.0));
    assert_eq!(f.wait_kind(bg_done.0), Some(WaitKind::Done));

    f.app.set_active_terminal(bg_done.0);
    f.app.test_run_notification_syncs();
    assert!(
        !f.waiting(bg_done.0),
        "Done wait kind must be cleared upon terminal activation"
    );

    // Error wait kind
    f.feed(&bg_err, b"\x1b]7501;state=error\x07");
    assert!(f.waiting(bg_err.0));
    assert_eq!(f.wait_kind(bg_err.0), Some(WaitKind::Error));

    f.app.set_active_terminal(bg_err.0);
    f.app.test_run_notification_syncs();
    assert!(
        !f.waiting(bg_err.0),
        "Error wait kind must be cleared upon terminal activation"
    );
}

/// D5: Permission (✋), Question (❓), and Auth (🔑) must NOT be cleared on activation;
/// they stay waiting until the user actually sends keyboard input to the terminal.
#[test]
fn terminal_activation_keeps_permission_question_auth_until_key_input() {
    let mut f = fx();
    let bg_perm = f.spawn_terminal();
    let bg_quest = f.spawn_terminal();
    let bg_auth = f.spawn_terminal();

    // 1. Permission (✋)
    f.feed(&bg_perm, b"\x1b]7501;state=blocked:kind=permission\x07");
    assert!(f.waiting(bg_perm.0));
    assert_eq!(f.wait_kind(bg_perm.0), Some(WaitKind::Permission));

    f.app.set_active_terminal(bg_perm.0);
    f.app.test_run_notification_syncs();
    assert!(
        f.waiting(bg_perm.0),
        "Permission must remain waiting after activation"
    );
    assert_eq!(f.wait_kind(bg_perm.0), Some(WaitKind::Permission));

    // Sending keyboard input acknowledges Permission
    f.app.test_send_user_input(bg_perm.0, b"y");
    assert!(
        !f.waiting(bg_perm.0),
        "Permission must be cleared after user keyboard input"
    );

    // 2. Question (❓)
    f.feed(&bg_quest, b"\x1b]7501;state=blocked:kind=question\x07");
    assert!(f.waiting(bg_quest.0));
    assert_eq!(f.wait_kind(bg_quest.0), Some(WaitKind::Question));

    f.app.set_active_terminal(bg_quest.0);
    f.app.test_run_notification_syncs();
    assert!(
        f.waiting(bg_quest.0),
        "Question must remain waiting after activation"
    );
    assert_eq!(f.wait_kind(bg_quest.0), Some(WaitKind::Question));

    f.app.test_send_user_input(bg_quest.0, b"answer\r");
    assert!(
        !f.waiting(bg_quest.0),
        "Question must be cleared after user keyboard input"
    );

    // 3. Auth (🔑)
    f.feed(&bg_auth, b"\x1b]7501;state=blocked:kind=auth\x07");
    assert!(f.waiting(bg_auth.0));
    assert_eq!(f.wait_kind(bg_auth.0), Some(WaitKind::Auth));

    f.app.set_active_terminal(bg_auth.0);
    f.app.test_run_notification_syncs();
    assert!(
        f.waiting(bg_auth.0),
        "Auth must remain waiting after activation"
    );
    assert_eq!(f.wait_kind(bg_auth.0), Some(WaitKind::Auth));

    f.app.test_send_user_input(bg_auth.0, b"\n");
    assert!(
        !f.waiting(bg_auth.0),
        "Auth must be cleared after user keyboard input"
    );
}

/// D4: Ctrl+Shift+J jumps through all 5 wait kinds: Permission, Question, Auth, Done, Error.
#[test]
fn ctrl_shift_j_visits_all_five_wait_kinds() {
    let mut f = fx();
    let t_perm = f.spawn_terminal();
    let t_quest = f.spawn_terminal();
    let t_auth = f.spawn_terminal();
    let t_done = f.spawn_terminal();
    let t_err = f.spawn_terminal();

    // Feed in order with small sleep to ensure strictly increasing timestamps
    f.feed(&t_perm, b"\x1b]7501;state=blocked:kind=permission\x07");
    std::thread::sleep(Duration::from_millis(5));
    f.feed(&t_quest, b"\x1b]7501;state=blocked:kind=question\x07");
    std::thread::sleep(Duration::from_millis(5));
    f.feed(&t_auth, b"\x1b]7501;state=blocked:kind=auth\x07");
    std::thread::sleep(Duration::from_millis(5));
    f.feed(&t_done, b"\x1b]7501;state=done\x07");
    std::thread::sleep(Duration::from_millis(5));
    f.feed(&t_err, b"\x1b]7501;state=error\x07");

    assert_eq!(f.app.state().waiting_terminals().len(), 5);

    // Initial active terminal is f._active (not waiting).
    // Jump 1: visits t_perm (Permission)
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_perm.0));

    // Jump 2: visits t_quest (Question)
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_quest.0));

    // Jump 3: visits t_auth (Auth)
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_auth.0));

    // Jump 4: visits t_done (Done)
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_done.0));

    // Jump 5: visits t_err (Error)
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_err.0));

    // Jump 6: wraps back to t_perm
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_perm.0));
}

/// D4 + D5: Ctrl+Shift+J navigation with selective acknowledgment:
/// Done and Error clear when activated on sync, while Permission, Question, Auth
/// persist until user sends keyboard input.
#[test]
fn ctrl_shift_j_navigation_with_selective_acknowledgment() {
    let mut f = fx();
    let t_perm = f.spawn_terminal();
    let t_quest = f.spawn_terminal();
    let t_auth = f.spawn_terminal();
    let t_done = f.spawn_terminal();
    let t_err = f.spawn_terminal();

    f.feed(&t_perm, b"\x1b]7501;state=blocked:kind=permission\x07");
    std::thread::sleep(Duration::from_millis(5));
    f.feed(&t_quest, b"\x1b]7501;state=blocked:kind=question\x07");
    std::thread::sleep(Duration::from_millis(5));
    f.feed(&t_auth, b"\x1b]7501;state=blocked:kind=auth\x07");
    std::thread::sleep(Duration::from_millis(5));
    f.feed(&t_done, b"\x1b]7501;state=done\x07");
    std::thread::sleep(Duration::from_millis(5));
    f.feed(&t_err, b"\x1b]7501;state=error\x07");

    // Jump to t_perm: Permission stays waiting after sync
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_perm.0));
    f.app.test_run_notification_syncs();
    assert!(f.waiting(t_perm.0));

    // Jump to t_quest: Question stays waiting after sync
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_quest.0));
    f.app.test_run_notification_syncs();
    assert!(f.waiting(t_quest.0));

    // Jump to t_auth: Auth stays waiting after sync
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_auth.0));
    f.app.test_run_notification_syncs();
    assert!(f.waiting(t_auth.0));

    // Jump to t_done: Done is cleared after sync
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_done.0));
    f.app.test_run_notification_syncs();
    assert!(!f.waiting(t_done.0), "Done cleared upon activation sync");

    // Since t_done was cleared, active is not in waiting. Next jump goes to oldest remaining: t_perm
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_perm.0));

    // Jump to t_quest
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_quest.0));

    // Jump to t_auth
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_auth.0));

    // Jump to t_err: Error is cleared after sync
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_err.0));
    f.app.test_run_notification_syncs();
    assert!(!f.waiting(t_err.0), "Error cleared upon activation sync");

    // Remaining waiting terminals: t_perm, t_quest, t_auth.
    // Next jump goes to oldest: t_perm
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_perm.0));

    // Now answer t_perm with key input
    f.app.test_send_user_input(t_perm.0, b"ok");
    assert!(!f.waiting(t_perm.0));

    // Next jump visits t_quest
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_quest.0));
    f.app.test_send_user_input(t_quest.0, b"answer");
    assert!(!f.waiting(t_quest.0));

    // Next jump visits t_auth
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(t_auth.0));
    f.app.test_send_user_input(t_auth.0, b"pass");
    assert!(!f.waiting(t_auth.0));

    // Nothing waiting anymore
    assert_eq!(f.app.state().waiting_terminals().len(), 0);
    assert!(!f.app.jump_to_next_waiting());
}

/// Verify backward compatibility: legacy title and notification waits without OSC 7501
/// continue to be cleared when activated.
#[test]
fn legacy_title_and_notification_acknowledge_on_activation() {
    let mut f = fx();
    let bg = f.spawn_terminal();

    // Legacy title wait
    f.feed(&bg, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    assert!(f.waiting(bg.0));

    f.app.set_active_terminal(bg.0);
    f.app.test_run_notification_syncs();
    assert!(
        !f.waiting(bg.0),
        "Legacy title wait must be cleared on activation"
    );
}

fn posted_bodies(f: &Fx) -> Vec<String> {
    f.app
        .window()
        .test_os_notify_commands()
        .into_iter()
        .filter_map(|c| match c {
            noriba_gui::os_notify::OsNotifyCommand::Post { body, .. } => Some(body),
            _ => None,
        })
        .collect()
}

/// #129: a kind change inside one wait flashes and drops the stale wait text.
#[test]
fn a_kind_change_without_a_new_text_drops_the_old_wait_text_and_flashes() {
    let mut f = fx();
    let t = f.spawn_terminal();
    f.app.set_window_active_for_test(false);
    let _ = f.app.window().test_os_notify_commands();

    let before = f.app.flash_taskbar_call_count();
    f.feed(
        &t,
        b"]7501;state=blocked:kind=permission:msg=QWxsb3cgQmFzaD8=",
    );
    assert_eq!(posted_bodies(&f), vec!["Allow Bash?".to_string()]);
    assert_eq!(f.app.flash_taskbar_call_count(), before + 1);

    let before = f.app.flash_taskbar_call_count();
    f.feed(&t, b"]7501;state=done");
    assert_eq!(posted_bodies(&f), vec!["Turn complete".to_string()]);
    assert_eq!(f.app.flash_taskbar_call_count(), before + 1);

    f.feed(&t, b"]7501;state=error:msg=RWRpdGVkIG1haW4ucnM=");
    assert_eq!(posted_bodies(&f), vec!["Edited main.rs".to_string()]);
}

/// #129: Hide Message shows only the kind's fallback, never the 7501 text.
#[test]
fn osc_7501_msg_is_hidden_by_hide_body() {
    let mut f = fx();
    let t = f.spawn_terminal();
    f.app.settings.notification.os_notifications_hide_body = true;
    f.app.set_window_active_for_test(false);
    let _ = f.app.window().test_os_notify_commands();

    f.feed(
        &t,
        b"]7501;state=blocked:kind=question:msg=QWxsb3cgQmFzaD8=",
    );
    let bodies = posted_bodies(&f);
    assert_eq!(bodies, vec!["Question".to_string()]);
    assert!(bodies.iter().all(|b| !b.contains("Allow Bash?")));
}
