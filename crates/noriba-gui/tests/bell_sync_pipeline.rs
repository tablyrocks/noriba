#![cfg(target_os = "windows")]

use noriba_config::BellStyle;
use noriba_gui::app::{App, BellDispatchActions, BellFlashAnim, evaluate_bell_dispatch};
use noriba_gui::session::session_with_fake;
use noriba_gui::state::ids::TerminalId;
use noriba_gui::state::project::{TerminalSpec, TerminalStatus};
use noriba_gui::state::shell_choice::ShellChoice;

fn terminal_spec(id: TerminalId) -> TerminalSpec {
    TerminalSpec {
        id,
        shell: ShellChoice::PowerShell5,
        name: String::new(),
        cwd: None,
        status: TerminalStatus::Alive,
        profile_id: None,
        command: None,
    }
}

#[test]
fn bell_style_off_drains_session_bells_without_feedback_or_unread() {
    let tid_active = TerminalId::new();
    let tid_inactive = TerminalId::new();

    // 1. Pure matrix evaluation test.
    let actions = evaluate_bell_dispatch(
        BellStyle::Off,
        true,
        Some(tid_active),
        &[(tid_active, 3), (tid_inactive, 2)],
    );
    assert_eq!(actions, BellDispatchActions::default());
    assert!(!actions.play_sound);
    assert!(!actions.flash_screen);
    assert!(!actions.flash_taskbar);
    assert!(actions.unread_terminals.is_empty());

    // 2. Full App test with sessions.
    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    app.settings.terminal.bell = BellStyle::Off;

    app.state_mut().projects[0]
        .terminals
        .push(terminal_spec(tid_active));
    app.state_mut().projects[0]
        .terminals
        .push(terminal_spec(tid_inactive));
    app.state_mut().set_active_terminal(tid_active);

    let (mut s_active, fake_active) = session_with_fake(80, 24);
    fake_active.lock().unwrap().push_incoming(b"\x07\x07");
    s_active.pump();

    let (mut s_inactive, fake_inactive) = session_with_fake(80, 24);
    fake_inactive.lock().unwrap().push_incoming(b"\x07\x07");
    s_inactive.pump();

    app.insert_test_session(tid_active, s_active);
    app.insert_test_session(tid_inactive, s_inactive);

    app.sync_bell_events();

    assert!(app.bell_flash.is_none());
    assert!(app.state().unread_bells.is_empty());
}

#[test]
fn bell_style_audible_on_active_terminal_triggers_sound_only() {
    let tid_active = TerminalId::new();

    let actions = evaluate_bell_dispatch(
        BellStyle::Audible,
        true,
        Some(tid_active),
        &[(tid_active, 1)],
    );
    assert!(actions.play_sound);
    assert!(!actions.flash_screen);
    assert!(!actions.flash_taskbar);
    assert!(actions.unread_terminals.is_empty());

    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    app.settings.terminal.bell = BellStyle::Audible;

    app.state_mut().projects[0]
        .terminals
        .push(terminal_spec(tid_active));
    app.state_mut().set_active_terminal(tid_active);

    let (mut s_active, fake_active) = session_with_fake(80, 24);
    fake_active.lock().unwrap().push_incoming(b"\x07");
    s_active.pump();
    app.insert_test_session(tid_active, s_active);

    app.sync_bell_events();

    assert!(app.bell_flash.is_none());
    assert!(app.state().unread_bells.is_empty());
}

#[test]
fn bell_style_visual_on_active_terminal_triggers_flash_only() {
    let tid_active = TerminalId::new();

    let actions = evaluate_bell_dispatch(
        BellStyle::Visual,
        true,
        Some(tid_active),
        &[(tid_active, 1)],
    );
    assert!(!actions.play_sound);
    assert!(actions.flash_screen);
    assert!(!actions.flash_taskbar);
    assert!(actions.unread_terminals.is_empty());

    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    app.settings.terminal.bell = BellStyle::Visual;

    app.state_mut().projects[0]
        .terminals
        .push(terminal_spec(tid_active));
    app.state_mut().set_active_terminal(tid_active);

    let (mut s_active, fake_active) = session_with_fake(80, 24);
    fake_active.lock().unwrap().push_incoming(b"\x07");
    s_active.pump();
    app.insert_test_session(tid_active, s_active);

    app.sync_bell_events();

    assert!(app.bell_flash.is_some());
    let anim: BellFlashAnim = app.bell_flash.unwrap();
    assert_eq!(anim.duration_ms, 120);
    assert!(app.state().unread_bells.is_empty());
}

#[test]
fn bell_style_all_on_inactive_terminal_inserts_tid_into_unread_bells() {
    let tid_active = TerminalId::new();
    let tid_inactive = TerminalId::new();

    let actions =
        evaluate_bell_dispatch(BellStyle::All, true, Some(tid_active), &[(tid_inactive, 1)]);
    assert!(actions.play_sound);
    assert!(!actions.flash_screen);
    assert!(!actions.flash_taskbar);
    assert_eq!(actions.unread_terminals, vec![tid_inactive]);

    let mut app = App::new_test_app().expect("App::new_test_app should succeed");
    app.settings.terminal.bell = BellStyle::All;

    app.state_mut().projects[0]
        .terminals
        .push(terminal_spec(tid_active));
    app.state_mut().projects[0]
        .terminals
        .push(terminal_spec(tid_inactive));
    app.state_mut().set_active_terminal(tid_active);

    let (mut s_inactive, fake_inactive) = session_with_fake(80, 24);
    fake_inactive.lock().unwrap().push_incoming(b"\x07");
    s_inactive.pump();
    app.insert_test_session(tid_inactive, s_inactive);

    app.sync_bell_events();

    assert!(app.bell_flash.is_none());
    assert!(app.state().unread_bells.contains(&tid_inactive));
}

#[test]
fn burst_of_bells_across_sessions_triggers_at_most_one_beep_per_frame() {
    let tid_active = TerminalId::new();
    let tid_inactive1 = TerminalId::new();
    let tid_inactive2 = TerminalId::new();

    let actions = evaluate_bell_dispatch(
        BellStyle::All,
        true,
        Some(tid_active),
        &[(tid_active, 10), (tid_inactive1, 5), (tid_inactive2, 20)],
    );
    // Rate-limited to exactly one boolean flag per frame.
    assert!(actions.play_sound);
    assert!(actions.flash_screen);
    assert_eq!(actions.unread_terminals.len(), 2);
    assert!(actions.unread_terminals.contains(&tid_inactive1));
    assert!(actions.unread_terminals.contains(&tid_inactive2));
}

#[test]
fn window_inactive_triggers_taskbar_flash_for_all_and_visual() {
    let tid_active = TerminalId::new();

    // Window inactive with BellStyle::All -> taskbar flash = true
    let actions_all = evaluate_bell_dispatch(
        BellStyle::All,
        false, // inactive window
        Some(tid_active),
        &[(tid_active, 1)],
    );
    assert!(actions_all.flash_taskbar);

    // Window inactive with BellStyle::Visual -> taskbar flash = true
    let actions_visual = evaluate_bell_dispatch(
        BellStyle::Visual,
        false, // inactive window
        Some(tid_active),
        &[(tid_active, 1)],
    );
    assert!(actions_visual.flash_taskbar);

    // Window inactive with BellStyle::Audible -> taskbar flash = false
    let actions_audible = evaluate_bell_dispatch(
        BellStyle::Audible,
        false, // inactive window
        Some(tid_active),
        &[(tid_active, 1)],
    );
    assert!(!actions_audible.flash_taskbar);

    // Window active with BellStyle::All -> taskbar flash = false
    let actions_active_win = evaluate_bell_dispatch(
        BellStyle::All,
        true, // active window
        Some(tid_active),
        &[(tid_active, 1)],
    );
    assert!(!actions_active_win.flash_taskbar);
}
