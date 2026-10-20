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
    // The tracker was reset, not only seeded: a new cue still enters.
    fresh.lock().unwrap().push_incoming(b"\x1b]9;x\x07");
    f.app.test_pump_all_sessions();
    f.app.test_run_notification_syncs();
    assert!(f.waiting(bg.0));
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

/// Looking at a waiting terminal is noticing it: activating it clears ✋
/// even while its title still says it waits, the same title does not bring
/// it back, and a new cue from the agent does.
#[test]
fn activating_a_waiting_terminal_acknowledges_its_wait() {
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07"); // waiting title
    assert!(f.waiting(bg.0));
    f.app.set_active_terminal(bg.0);
    f.app.test_run_notification_syncs();
    assert!(!f.waiting(bg.0), "noticed: back to the plain idle look");
    f.feed(&bg, b"");
    assert!(!f.waiting(bg.0), "the unchanged title does not re-enter");
    f.feed(&bg, b"\x1b]9;need you again\x07");
    assert!(f.waiting(bg.0), "a new cue marks it again");
}

/// noriba was in the background when the active terminal started waiting:
/// coming back to the window is noticing it.
#[test]
fn returning_to_the_window_acknowledges_the_active_terminals_wait() {
    let mut f = fx();
    let a = f.active.clone();
    f.app.set_window_active_for_test(false);
    f.app.test_run_notification_syncs();
    f.feed(&a, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    f.app.test_run_notification_syncs();
    assert!(
        f.waiting(a.0),
        "still waiting while noriba is in the background"
    );
    f.app.set_window_active_for_test(true);
    f.app.test_run_notification_syncs();
    assert!(!f.waiting(a.0));
}

/// A wait that starts on the terminal the user is already looking at stays
/// until input or the agent moves on (2026-10-07 decision: only becoming
/// seen acknowledges, not being seen).
#[test]
fn a_wait_that_starts_on_the_terminal_being_looked_at_stays() {
    let mut f = fx();
    let a = f.active.clone();
    f.feed(&a, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    f.app.test_run_notification_syncs();
    f.app.test_run_notification_syncs();
    assert!(f.waiting(a.0));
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

#[test]
fn typing_ends_a_title_wait_once_the_shell_retitled_without_osc_133_d() {
    // An agent that exits without OSC 133 D (ssh, fish, shell integration
    // off): the title no longer says waiting, so the next key ends the wait.
    let mut f = fx();
    let a = f.active.clone();
    f.feed(&a, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07"); // "✳ Claude Code"
    f.feed(&a, b"\x1b]0;pwsh\x07");
    assert!(f.waiting(a.0), "a retitle alone does not end the wait");
    assert!(f.app.handle_char('x'));
    assert!(!f.waiting(a.0));
}

use noriba_gui::state::project::TerminalStatus;

fn outgoing(p: &Arc<Mutex<FakePty>>) -> Vec<u8> {
    p.lock().unwrap().outgoing().to_vec()
}

fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|w| *w == needle)
        .count()
}

#[test]
fn enabling_1004_reports_the_current_focus_once() {
    let mut f = fx();
    f.app.set_window_focus(true);
    let (a, b) = (f.active.clone(), f.background.clone());
    f.feed(&a, b"\x1b[?1004h");
    f.feed(&b, b"\x1b[?1004h");
    assert_eq!(count(&outgoing(&a.1), b"\x1b[I"), 1);
    assert_eq!(count(&outgoing(&b.1), b"\x1b[O"), 1);
    // Nothing changed: no repeat.
    f.app.test_run_notification_syncs();
    assert_eq!(count(&outgoing(&a.1), b"\x1b[I"), 1);
}

#[test]
fn switching_terminals_moves_the_focus_report() {
    let mut f = fx();
    f.app.set_window_focus(true);
    let (a, b) = (f.active.clone(), f.background.clone());
    f.feed(&a, b"\x1b[?1004h");
    f.feed(&b, b"\x1b[?1004h");
    f.app.set_active_terminal(b.0);
    f.app.test_run_notification_syncs();
    assert_eq!(count(&outgoing(&a.1), b"\x1b[O"), 1);
    assert_eq!(count(&outgoing(&b.1), b"\x1b[I"), 1);
}

#[test]
fn a_session_without_1004_gets_no_focus_reports() {
    let mut f = fx();
    f.app.set_window_focus(true);
    let a = f.active.clone();
    f.app.test_run_notification_syncs();
    f.app.set_window_focus(false);
    assert_eq!(
        count(&outgoing(&a.1), b"\x1b[I") + count(&outgoing(&a.1), b"\x1b[O"),
        0
    );
}

#[test]
fn losing_window_focus_writes_focus_out_without_a_frame() {
    let mut f = fx();
    f.app.set_window_focus(true);
    let a = f.active.clone();
    f.feed(&a, b"\x1b[?1004h");
    f.app.set_window_focus(false); // no render / Phase A after this
    assert_eq!(count(&outgoing(&a.1), b"\x1b[O"), 1);
}

#[test]
fn a_dead_session_gets_no_focus_reports() {
    let mut f = fx();
    f.app.set_window_focus(true);
    let b = f.background.clone();
    f.feed(&b, b"\x1b[?1004h");
    let before = outgoing(&b.1).len();
    // Mark it Dead in AppState but keep its FakePty (simulate_session_exit
    // would swap the PTY and hide any write).
    f.app.state_mut().find_terminal_mut(b.0).unwrap().status = TerminalStatus::Dead {
        exit_code: Some(1),
        signal: None,
    };
    f.app.set_active_terminal(b.0);
    f.app.test_run_notification_syncs();
    f.app.set_window_focus(false);
    assert_eq!(outgoing(&b.1).len(), before);
}

#[test]
fn reconnect_stops_focus_reports_until_the_new_shell_asks() {
    let mut f = fx();
    f.app.set_window_focus(true);
    let b = f.background.clone();
    f.feed(&b, b"\x1b[?1004h");
    f.app.simulate_session_exit(b.0, Some(1), false);
    let fresh = Arc::new(Mutex::new(FakePty::new()));
    f.app
        .reconnect_terminal_with_pty(b.0, noriba_gui::session::fake_pty_box(fresh.clone()));
    f.app.test_run_notification_syncs();
    f.app.set_window_focus(false);
    assert!(
        outgoing(&fresh).is_empty(),
        "no ESC[I / ESC[O to the new shell"
    );
}

use noriba_gui::widget_tree::WidgetNode;

#[test]
fn a_waiting_running_terminal_shows_waiting_not_running() {
    let mut f = fx();
    let a = f.active.clone();
    f.feed(&a, b"\x1b]133;C\x1b\\"); // shell: the agent command runs
    f.feed(&a, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07");
    let tree = f.app.test_build_widget_tree();
    let mut saw_card = false;
    for node in &tree.nodes {
        match node {
            WidgetNode::PreviewCarousel { cards, .. } => {
                let card = cards.iter().find(|c| c.tid == a.0).expect("card");
                assert!(card.is_waiting);
                assert!(!card.is_running, "✋ hides ⏳");
                saw_card = true;
            }
            WidgetNode::MainTerminalContainer { status_label, .. } => {
                let text = &status_label.as_ref().expect("label").text;
                assert!(text.starts_with("✋ Waiting for input"), "{text}");
            }
            _ => {}
        }
    }
    assert!(saw_card);
}

use noriba_gui::shortcut::ShortcutAction;

#[test]
fn jump_cycles_through_waiting_terminals_oldest_first() {
    let mut f = fx();
    let (a, b) = (f.active.clone(), f.background.clone());
    f.feed(&b, b"\x1b]9;first\x07");
    std::thread::sleep(std::time::Duration::from_millis(5));
    f.feed(&a, b"\x1b]9;second\x07");
    // Active is `a` (second oldest): next is the oldest after wrapping, `b`.
    assert!(f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting));
    assert_eq!(f.app.active_terminal(), Some(b.0));
    f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting);
    assert_eq!(f.app.active_terminal(), Some(a.0));
}

/// Jumping is looking (2026-10-07): the terminal jumped to is acknowledged
/// on the next frame, so repeated jumps walk the remaining waits like
/// "next unread".
#[test]
fn jumping_to_a_waiting_terminal_acknowledges_it() {
    let mut f = fx();
    let (a, b) = (f.active.clone(), f.background.clone());
    f.feed(&b, b"\x1b]9;first\x07");
    f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting);
    assert_eq!(f.app.active_terminal(), Some(b.0));
    f.app.test_run_notification_syncs();
    assert!(!f.waiting(b.0));
    assert!(!f.waiting(a.0));
    f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting);
    assert_eq!(
        f.app.active_terminal(),
        Some(b.0),
        "nothing else waits, so the jump stays"
    );
}

#[test]
fn jump_does_nothing_when_only_the_active_terminal_waits() {
    let mut f = fx();
    let a = f.active.clone();
    f.feed(&a, b"\x1b]9;hi\x07");
    f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting);
    assert_eq!(f.app.active_terminal(), Some(a.0));
}

#[test]
fn jump_with_nothing_waiting_keeps_the_active_terminal() {
    let mut f = fx();
    let a = f.active.clone();
    f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting);
    assert_eq!(f.app.active_terminal(), Some(a.0));
}

#[test]
fn jump_moves_to_another_project_and_expands_it() {
    let mut f = fx();
    let (pid, tid, fake) = f.app.test_add_project_with_fake_terminal();
    // `add_project` expands the new project; collapse it to see the jump expand it.
    f.app.state_mut().expanded_projects.remove(&pid);
    fake.lock().unwrap().push_incoming(b"\x1b]9;hi\x07");
    f.app.test_pump_all_sessions();
    f.app.test_run_notification_syncs();
    f.app.dispatch_shortcut(ShortcutAction::JumpToNextWaiting);
    assert_eq!(f.app.active_terminal(), Some(tid));
    assert_eq!(f.app.state().active_project, Some(pid));
    assert!(f.app.state().expanded_projects.contains(&pid));
}

/// The same no-op host `tests/mouse_clipboard_router.rs` uses.
struct QuietHost;

impl noriba_gui::app::InputHost for QuietHost {
    fn set_cursor(&mut self, _shape: noriba_gui::app::CursorShape) {}
    fn double_click_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(10)
    }
    fn double_click_slop(&self) -> (i32, i32) {
        (4, 4)
    }
    fn live_modifiers(&self) -> u32 {
        0
    }
    fn arm_sync_watchdog(&mut self) {}
    fn cancel_sync_watchdog(&mut self) {}
}

#[test]
fn jump_key_routes_to_the_waiting_terminal_without_a_modal() {
    // Positive control for the modal test below: the same route_key call
    // jumps when no modal is open.
    use noriba_gui::app::InputRouter;
    use noriba_gui::shortcut::ShortcutScheme;
    use noriba_gui::window::{MOD_CTRL, MOD_SHIFT};
    let mut f = fx();
    let b = f.background.clone();
    f.feed(&b, b"\x1b]9;hi\x07");
    let mut router = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mut host = QuietHost;
    router.route_key(&mut f.app, &mut host, 0x4A, MOD_CTRL | MOD_SHIFT, false, 1);
    assert_eq!(f.app.active_terminal(), Some(b.0));
}

#[test]
fn jump_is_ignored_while_a_modal_is_open() {
    use noriba_gui::app::InputRouter;
    use noriba_gui::shortcut::ShortcutScheme;
    use noriba_gui::window::{MOD_CTRL, MOD_SHIFT};
    let mut f = fx();
    let b = f.background.clone();
    f.feed(&b, b"\x1b]9;hi\x07");
    f.app.test_push_dummy_modal();
    let mut router = InputRouter::with_scheme(ShortcutScheme::Windows);
    let mut host = QuietHost;
    router.route_key(&mut f.app, &mut host, 0x4A, MOD_CTRL | MOD_SHIFT, false, 1);
    assert_ne!(f.app.active_terminal(), Some(b.0));
}

#[test]
fn antigravity_ready_notification_marks_the_terminal_waiting() {
    // Recorded from agy 1.2.17 (findings doc, 2026-10-06).
    let mut f = fx();
    let bg = f.background.clone();
    f.feed(&bg, b"\x1b]9;Antigravity CLI is ready for input\x07");
    assert!(f.waiting(bg.0));
}

// --- v0.5.4: the header keeps the attention / session label next to the messaging role ---

use noriba_viewer::protocol::IpcRequest;

fn join_active(f: &mut Fx, auto_enter: bool) {
    let pid = f.app.state().active_project.expect("seeded project");
    let project = f
        .app
        .state_mut()
        .projects
        .iter_mut()
        .find(|p| p.id == pid)
        .expect("project");
    project.passcode = Some("hunter2".into());
    let resp = f.app.handle_ipc_request(IpcRequest::MsgJoin {
        terminal: f.active.0.into_uuid().to_string(),
        role: "dev".into(),
        desc: None,
        auto_enter,
        raw: false,
        share_screen: true,
    });
    assert!(resp.ok, "{resp:?}");
}

fn header_label(f: &mut Fx) -> Option<noriba_gallery::widgets::StatusLabel> {
    let tree = f.app.test_build_widget_tree();
    tree.nodes
        .iter()
        .find_map(|node| match node {
            WidgetNode::MainTerminalContainer { status_label, .. } => Some(status_label.clone()),
            _ => None,
        })
        .expect("main terminal container")
}

#[test]
fn a_joined_terminal_shows_its_role_after_the_waiting_label_not_instead_of_it() {
    let mut f = fx();
    join_active(&mut f, true);
    let label = header_label(&mut f).expect("a joined idle terminal shows its role");
    assert_eq!(label.text, "⚡ dev");

    let a = f.active.clone();
    f.feed(&a, b"\x1b]133;C\x1b\\");
    let label = header_label(&mut f).expect("running");
    assert!(label.text.starts_with("⏳ Running — "), "{}", label.text);
    assert!(label.text.ends_with(" · ⚡ dev"), "{}", label.text);
    assert_eq!(label.tone, noriba_gallery::widgets::StatusTone::Running);

    f.feed(&a, b"\x1b]0;\xe2\x9c\xb3 Claude Code\x07"); // "✳ Claude Code": waiting
    let label = header_label(&mut f).expect("waiting");
    assert!(
        label.text.starts_with("✋ Waiting for input — "),
        "the v0.5.2 attention label survives a join: {}",
        label.text
    );
    assert!(label.text.ends_with(" · ⚡ dev"), "{}", label.text);
    assert_eq!(
        label.tone,
        noriba_gallery::widgets::StatusTone::Waiting,
        "the attention tone wins"
    );
}

#[test]
fn a_manual_join_shows_the_pause_badge_in_the_header() {
    let mut f = fx();
    join_active(&mut f, false);
    assert_eq!(header_label(&mut f).expect("label").text, "⏸️ dev");
}

#[test]
fn a_join_puts_the_same_badge_on_the_sidebar_row_and_the_preview_card() {
    use noriba_gallery::widgets::BadgeKind;
    let mut f = fx();
    join_active(&mut f, true);
    let active = f.active.0;
    let other = f.background.0;
    let tree = f.app.test_build_widget_tree();
    let (mut saw_row, mut saw_card) = (false, false);
    for node in &tree.nodes {
        match node {
            WidgetNode::Sidebar { project_rows, .. } => {
                for row in project_rows {
                    for terminal in &row.terminals {
                        if terminal.tid == active {
                            assert_eq!(terminal.messaging_badge, Some(BadgeKind::MsgAutoEnter));
                            saw_row = true;
                        } else if terminal.tid == other {
                            assert_eq!(terminal.messaging_badge, None);
                        }
                    }
                }
            }
            WidgetNode::PreviewCarousel { cards, .. } => {
                for card in cards {
                    if card.tid == active {
                        assert_eq!(card.messaging_badge, Some(BadgeKind::MsgAutoEnter));
                        saw_card = true;
                    } else if card.tid == other {
                        assert_eq!(card.messaging_badge, None);
                    }
                }
            }
            _ => {}
        }
    }
    assert!(saw_row && saw_card, "row {saw_row}, card {saw_card}");
}
