use super::*;
use noriba_pty::FakePty;
use std::sync::{Arc, Mutex};

#[test]
fn new_reports_requested_dimensions() {
    let (s, _) = session_with_fake(80, 24);
    assert_eq!(s.cols(), 80);
    assert_eq!(s.rows(), 24);
    assert_eq!(s.terminal().dims(), (80, 24));
}

#[test]
fn new_clamps_zero_dimensions_to_one() {
    let (s, _) = session_with_fake(0, 0);
    assert_eq!(s.cols(), 1);
    assert_eq!(s.rows(), 1);
}

#[test]
fn is_alive_reflects_the_underlying_pty() {
    let (s, fake) = session_with_fake(4, 3);
    assert!(s.is_alive());
    fake.lock().unwrap().kill();
    assert!(!s.is_alive());
}

#[test]
fn send_forwards_bytes_to_the_pty() {
    let (mut s, fake) = session_with_fake(80, 24);
    s.send(b"hello").unwrap();
    assert_eq!(fake.lock().unwrap().outgoing(), b"hello");
}

#[test]
fn pump_reports_bytes_fed_and_the_budget() {
    let (mut s, fake) = session_with_fake(80, 24);
    assert_eq!(
        s.pump(),
        PumpOutcome {
            bytes_fed: 0,
            hit_budget: false,
            change: FedChange::Nothing,
        }
    );
    fake.lock().unwrap().push_incoming(b"hi");
    assert_eq!(
        s.pump(),
        PumpOutcome {
            bytes_fed: 2,
            hit_budget: false,
            change: FedChange::Content,
        }
    );
    let budget = PUMP_READS_PER_CALL * 8192;
    fake.lock().unwrap().push_incoming(&vec![b'y'; budget + 10]);
    let first = s.pump();
    assert_eq!(first.bytes_fed, budget);
    assert!(first.hit_budget, "more may be queued");
    assert_eq!(s.pump().bytes_fed, 10);
}

#[test]
fn pump_drains_incoming_into_the_terminal_buffer() {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(b"hi");
    s.pump();
    let t = s.terminal();
    assert_eq!(t.cell(0, 0).ch, 'h');
    assert_eq!(t.cell(1, 0).ch, 'i');
}

#[test]
fn resize_propagates_to_pty_and_terminal() {
    let (mut s, fake) = session_with_fake(80, 24);
    s.resize(120, 40).unwrap();
    assert_eq!(s.cols(), 120);
    assert_eq!(s.rows(), 40);
    assert_eq!(s.terminal().dims(), (120, 40));
    assert_eq!(fake.lock().unwrap().size(), (120, 40));
}

#[test]
fn resize_is_a_noop_when_dimensions_are_unchanged() {
    let (mut s, fake) = session_with_fake(80, 24);
    s.resize(80, 24).unwrap();
    assert_eq!(fake.lock().unwrap().size(), (80, 24));
}

#[test]
fn resize_clamps_zero_to_one() {
    let (mut s, _) = session_with_fake(80, 24);
    s.resize(0, 0).unwrap();
    assert_eq!(s.cols(), 1);
    assert_eq!(s.rows(), 1);
}

// ---------- viewport / scrollback UI (delegated to Terminal) ----------

/// Push enough LFs into the terminal to grow scrollback by roughly
/// `n` rows.
fn accumulate_scrollback(session: &mut Session, fake: &Arc<Mutex<FakePty>>, n: usize) {
    let mut payload = Vec::new();
    for i in 0..n {
        payload.push(b'A' + (i as u8 % 26));
        payload.extend_from_slice(b"\r\n");
    }
    fake.lock().unwrap().push_incoming(&payload);
    session.pump();
}

#[test]
fn is_scrolled_defaults_to_false() {
    let (s, _) = session_with_fake(4, 3);
    assert!(!s.is_scrolled());
}

#[test]
fn scroll_by_positive_pushes_off_live() {
    let (mut s, fake) = session_with_fake(4, 3);
    accumulate_scrollback(&mut s, &fake, 5);
    s.scroll_by(3);
    assert!(s.is_scrolled());
}

#[test]
fn scroll_by_negative_walks_back_toward_live() {
    let (mut s, fake) = session_with_fake(4, 3);
    accumulate_scrollback(&mut s, &fake, 8);
    s.scroll_by(4);
    s.scroll_by(-100);
    assert!(!s.is_scrolled());
}

#[test]
fn scroll_by_on_empty_scrollback_stays_at_live() {
    let (mut s, _) = session_with_fake(4, 3);
    s.scroll_by(50);
    assert!(!s.is_scrolled());
}

#[test]
fn scroll_to_live_resets_the_pinned_state() {
    let (mut s, fake) = session_with_fake(4, 3);
    accumulate_scrollback(&mut s, &fake, 5);
    s.scroll_by(3);
    s.scroll_to_live();
    assert!(!s.is_scrolled());
}

#[test]
fn prepare_for_typing_snaps_to_live_and_drops_the_selection() {
    let (mut s, fake) = session_with_fake(4, 3);
    accumulate_scrollback(&mut s, &fake, 5);
    s.scroll_by(3);
    s.begin_selection(0, 0, noriba_terminal::SelectionMode::Character);
    s.update_selection(0, 1);
    s.prepare_for_typing();
    assert!(!s.is_scrolled());
    assert!(s.selected_text().is_none());
}

#[test]
fn output_keeps_the_selection() {
    let (mut s, fake) = session_with_fake(6, 3);
    fake.lock().unwrap().push_incoming(b"abc");
    s.pump();
    s.begin_selection(0, 0, noriba_terminal::SelectionMode::Character);
    s.update_selection(0, 2);
    fake.lock().unwrap().push_incoming(b"\r\nmore output");
    s.pump();
    assert_eq!(s.selected_text().as_deref(), Some("abc"));
}

#[test]
fn a_scrollback_selection_survives_output_while_scrolled_back() {
    let (mut s, fake) = session_with_fake(4, 3);
    accumulate_scrollback(&mut s, &fake, 8);
    s.scroll_by(4);
    s.begin_selection(0, 0, noriba_terminal::SelectionMode::Character);
    s.update_selection(1, 0);
    let selected = s.selected_text().expect("scrollback rows selected");
    assert_eq!(selected.lines().count(), 2, "{selected:?}");

    accumulate_scrollback(&mut s, &fake, 3);
    assert!(s.is_scrolled(), "still looking at the scrollback");
    assert_eq!(s.selected_text().as_deref(), Some(selected.as_str()));

    s.scroll_to_live();
    assert_eq!(s.selected_text().as_deref(), Some(selected.as_str()));
    s.scroll_by(4);
    assert_eq!(s.selected_text().as_deref(), Some(selected.as_str()));
}

#[test]
fn visible_rows_length_matches_configured_rows() {
    let (mut s, fake) = session_with_fake(4, 3);
    assert_eq!(s.visible_rows().len(), 3);
    accumulate_scrollback(&mut s, &fake, 5);
    assert_eq!(s.visible_rows().len(), 3);
    s.scroll_by(2);
    assert_eq!(s.visible_rows().len(), 3);
}

#[test]
fn output_while_scrolled_keeps_viewport_pinned_and_visible_rows_unchanged() {
    let (mut s, fake) = session_with_fake(4, 3);
    accumulate_scrollback(&mut s, &fake, 5);
    s.scroll_by(2);
    let before: Vec<char> = s.visible_rows().iter().map(|r| r.cells[0].ch).collect();
    accumulate_scrollback(&mut s, &fake, 3);
    let after: Vec<char> = s.visible_rows().iter().map(|r| r.cells[0].ch).collect();
    assert_eq!(before, after);
}

#[test]
fn observed_title_returns_none_before_shell_emits_osc() {
    let (mut s, fake) = session_with_fake(80, 24);
    assert_eq!(s.observed_title(), None);
    fake.lock().unwrap().push_incoming(b"\x1b]0;hello\x07");
    s.pump();
    assert_eq!(s.observed_title(), Some("hello"));
}

#[test]
fn observed_cwd_returns_none_before_shell_emits_osc_7() {
    let (mut s, fake) = session_with_fake(80, 24);
    assert_eq!(s.observed_cwd(), None);
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/tmp\x07");
    s.pump();
    assert_eq!(s.observed_cwd(), Some("/tmp"));
}

#[test]
fn observed_cwd_reflects_latest_osc_7_after_multiple_pumps() {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/first\x07");
    s.pump();
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7;file://host/second\x07");
    s.pump();
    assert_eq!(s.observed_cwd(), Some("/second"));
}

#[test]
fn resize_snaps_the_viewport_back_to_live() {
    let (mut s, fake) = session_with_fake(4, 3);
    accumulate_scrollback(&mut s, &fake, 5);
    s.scroll_by(3);
    assert!(s.is_scrolled());
    s.resize(6, 5).unwrap();
    assert!(!s.is_scrolled());
}

#[test]
fn session_reconnect_replaces_pty_and_appends_banner() {
    let mut fake1 = Box::new(FakePty::new());
    fake1.kill();
    let mut s = Session::new(fake1, 80, 24);
    assert!(!s.is_alive());

    let fake2 = Box::new(FakePty::new());
    s.reconnect(fake2);

    assert!(s.is_alive());
    let rows: Vec<String> = s
        .visible_rows()
        .iter()
        .map(|r| r.cells.iter().map(|c| c.ch).collect())
        .collect();
    assert!(
        rows.iter().any(|r| r.contains("Session Reconnected")),
        "terminal buffer should contain reconnection banner"
    );
}

#[test]
fn session_reconnect_keeps_earlier_output_and_scrollback_above_the_banner() {
    let (mut s, fake) = session_with_fake(80, 5);
    let mut output = Vec::new();
    for i in 1..=12 {
        output.extend_from_slice(format!("line-{i:02}\r\n").as_bytes());
    }
    fake.lock().unwrap().push_incoming(&output);
    s.pump();
    fake.lock().unwrap().kill();
    assert!(!s.is_alive());
    let scrollback_before = s.terminal().scrollback_len();
    assert!(scrollback_before > 0, "the dead shell left scrollback");

    s.reconnect(Box::new(FakePty::new()));

    assert!(s.is_alive());
    let rows: Vec<String> = s
        .visible_rows()
        .iter()
        .map(|r| r.cells.iter().map(|c| c.ch).collect())
        .collect();
    let last_line = rows
        .iter()
        .position(|r| r.contains("line-12"))
        .expect("the last printed line is still on screen");
    let banner = rows
        .iter()
        .position(|r| r.contains("Session Reconnected"))
        .expect("the banner is on screen");
    assert!(last_line < banner, "banner goes below earlier output");
    assert!(
        s.terminal().scrollback_len() >= scrollback_before,
        "scrollback is not discarded by a reconnect"
    );
    let oldest = s
        .terminal()
        .scrollback_row(s.terminal().scrollback_len() - 1)
        .expect("oldest scrollback row");
    let text: String = oldest.cells.iter().map(|c| c.ch).collect();
    assert!(text.contains("line-01"), "oldest row is {text:?}");
}

#[test]
fn session_exit_status_delegates_to_pty() {
    let mut fake = FakePty::new();
    fake.set_exit_status(Some(noriba_pty::ProcessExitStatus {
        code: Some(42),
        success: false,
        signal: None,
    }));
    let s = Session::new(Box::new(fake), 80, 24);
    assert_eq!(
        s.exit_status(),
        Some(noriba_pty::ProcessExitStatus {
            code: Some(42),
            success: false,
            signal: None,
        })
    );
}

#[test]
fn last_synced_title_defaults_to_none() {
    let (s, _) = session_with_fake(80, 24);
    assert_eq!(s.last_synced_title(), None);
}

#[test]
fn set_last_synced_title_updates_value() {
    let (mut s, _) = session_with_fake(80, 24);
    s.set_last_synced_title(Some("my-title".into()));
    assert_eq!(s.last_synced_title(), Some("my-title"));
    s.set_last_synced_title(None);
    assert_eq!(s.last_synced_title(), None);
}

#[test]
fn osc_7501_msg_becomes_the_notification_text() {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(
        b"\x1b]7501;state=blocked:kind=permission:title=Q2xhdWRlIENvZGU=:msg=QWxsb3cgQmFzaD8=\x07",
    );
    s.pump();
    s.observe_attention(0, false, Instant::now());
    let t = s.take_notification_text().expect("a text");
    assert_eq!(t.title.as_deref(), Some("Claude Code"));
    assert_eq!(t.body.as_deref(), Some("Allow Bash?"));
    assert!(s.take_notification_text().is_none(), "taken once");
}

#[test]
fn osc_7501_working_msg_is_not_a_notification_text() {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7501;state=working:msg=QWxsb3cgQmFzaD8=\x07");
    s.pump();
    s.observe_attention(0, false, Instant::now());
    assert!(s.take_notification_text().is_none());
}

#[test]
fn osc_7501_msg_wins_over_osc_9_in_the_same_frame() {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(b"\x1b]9;from osc 9\x07");
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b]7501;state=blocked:kind=permission:msg=RWRpdGVkIG1haW4ucnM=\x07");
    s.pump();
    s.observe_attention(0, false, Instant::now());
    let t = s.take_notification_text().expect("a text");
    assert_eq!(t.body.as_deref(), Some("Edited main.rs"));
}

#[test]
fn osc_7501_only_the_last_event_of_a_frame_names_the_text() {
    let (mut s, fake) = session_with_fake(80, 24);
    fake.lock().unwrap().push_incoming(
        b"\x1b]7501;state=blocked:kind=permission:msg=QWxsb3cgQmFzaD8=\x07\x1b]7501;state=working\x07\x1b]7501;state=done\x07",
    );
    s.pump();
    s.observe_attention(0, false, Instant::now());
    assert!(
        s.take_notification_text().is_none(),
        "an earlier event's msg is stale"
    );

    fake.lock().unwrap().push_incoming(
        b"\x1b]7501;state=working\x07\x1b]7501;state=blocked:kind=question:msg=QWxsb3cgQmFzaD8=\x07",
    );
    s.pump();
    s.observe_attention(0, false, Instant::now());
    let t = s.take_notification_text().expect("a text");
    assert_eq!(t.body.as_deref(), Some("Allow Bash?"));
}

mod v0_4_6_tests {
    use super::*;
    use crate::state::session_status::{RunBy, SessionStatus};

    #[test]
    fn new_session_starts_with_status_unknown() {
        let s = Session::new_for_test();
        assert!(matches!(s.status(), SessionStatus::Unknown));
    }

    #[test]
    fn new_session_has_empty_command_history() {
        let s = Session::new_for_test();
        assert_eq!(s.command_history().len(), 0);
    }

    #[test]
    fn command_history_ring_buffer_caps_at_100() {
        let mut s = Session::new_for_test();
        for _ in 0..150 {
            s.push_command_record_for_test(CommandRecord {
                command: None,
                start: std::time::Instant::now(),
                duration: std::time::Duration::from_millis(1),
                exit_code: Some(0),
                finished_at: std::time::SystemTime::now(),
            });
        }
        assert_eq!(s.command_history().len(), 100, "must cap at 100");
    }

    #[test]
    fn session_osc7501_pump_and_status_derivation() {
        let (mut s, fake) = session_with_fake(80, 24);
        s.set_status(SessionStatus::Running {
            command: Some("agent-cli".into()),
            start: Instant::now(),
            by: RunBy::Process,
        });
        assert!(matches!(s.status(), SessionStatus::Running { .. }));
        assert!(!s.is_osc7501_active());

        // Feed OSC 7501 working sequence
        fake.lock()
            .unwrap()
            .push_incoming(b"\x1b]7501;state=working\x07");
        s.pump();
        s.sync_program_status();

        assert!(s.is_osc7501_active());
        assert_eq!(s.osc7501_state(), Some(&ProgramState::Working));
        assert!(matches!(s.status(), SessionStatus::Running { .. }));

        // Feed OSC 7501 blocked sequence
        fake.lock()
            .unwrap()
            .push_incoming(b"\x1b]7501;state=blocked:kind=auth\x07");
        s.pump();
        s.sync_program_status();

        assert!(s.is_osc7501_active());
        assert_eq!(s.osc7501_state(), Some(&ProgramState::Blocked));
        assert!(matches!(s.status(), SessionStatus::Idle));

        // Feed OSC 7501 clear sequence
        fake.lock()
            .unwrap()
            .push_incoming(b"\x1b]7501;state=clear\x07");
        s.pump();
        s.sync_program_status();

        assert!(!s.is_osc7501_active());
        assert_eq!(s.osc7501_state(), None);
        // Returns to Running because shell_status was Running
        assert!(matches!(s.status(), SessionStatus::Running { .. }));
    }

    fn running_by_process() -> SessionStatus {
        SessionStatus::Running {
            command: Some("python".into()),
            start: Instant::now(),
            by: RunBy::Process,
        }
    }

    #[test]
    fn osc7501_working_is_running_by_agent() {
        let (mut s, fake) = session_with_fake(80, 24);
        feed_7501(&mut s, &fake, "working");
        assert!(matches!(
            s.status(),
            SessionStatus::Running {
                by: RunBy::Agent,
                ..
            }
        ));
    }

    #[test]
    fn osc133_command_is_running_by_process() {
        let mut s = Session::new_for_test();
        s.set_status(running_by_process());
        assert!(matches!(
            s.status(),
            SessionStatus::Running {
                by: RunBy::Process,
                ..
            }
        ));
    }

    #[test]
    fn osc7501_working_inside_a_shell_command_is_agent() {
        let (mut s, fake) = session_with_fake(80, 24);
        s.set_status(running_by_process());
        feed_7501(&mut s, &fake, "working");
        assert!(matches!(
            s.status(),
            SessionStatus::Running {
                by: RunBy::Agent,
                command: Some(_),
                ..
            }
        ));
    }

    #[test]
    fn osc7501_idle_inside_a_shell_command_is_idle_not_process() {
        let (mut s, fake) = session_with_fake(80, 24);
        s.set_status(running_by_process());
        feed_7501(&mut s, &fake, "idle");
        assert!(matches!(s.status(), SessionStatus::Idle));
        assert!(s.is_osc7501_idle());
    }

    #[test]
    fn osc7501_done_acknowledged_becomes_agent_idle() {
        let (mut s, fake) = session_with_fake(80, 24);
        s.set_status(running_by_process());
        feed_7501(&mut s, &fake, "done");
        s.observe_attention(0, false, Instant::now());
        // While waiting for attention, not yet idle
        assert!(!s.is_osc7501_idle());
        assert_eq!(s.osc7501_state(), Some(&ProgramState::Done));

        // When acknowledged (seen), it becomes agent idle (ready)
        let change = s.acknowledge_attention();
        assert_eq!(change, Some(AttentionChange::Exited));
        assert!(s.is_osc7501_idle());
        assert_eq!(s.osc7501_state(), Some(&ProgramState::Idle));
    }

    #[test]
    fn osc7501_blocked_input_becomes_agent_idle() {
        let (mut s, fake) = session_with_fake(80, 24);
        s.set_status(running_by_process());
        feed_7501(&mut s, &fake, "blocked:kind=question");
        s.observe_attention(0, false, Instant::now());
        assert!(!s.is_osc7501_idle());
        assert_eq!(s.osc7501_state(), Some(&ProgramState::Blocked));

        // When user sends input, attention exits and agent is in standby
        let change = s.note_user_input();
        assert_eq!(change, Some(AttentionChange::Exited));
        assert!(s.is_osc7501_idle());
        assert_eq!(s.osc7501_state(), Some(&ProgramState::Idle));
    }
}

#[test]
fn a_session_answers_xtversion_with_the_noriba_release_version() {
    let mut fake = FakePty::new();
    fake.push_incoming(b"\x1b[>0q");
    let defaults =
        crate::app::lifecycle::terminal_defaults(noriba_terminal::CursorStyle::Block, true, 100);
    let mut session = Session::with_defaults(Box::new(fake), 80, 24, defaults);
    session.pump();
    let expected = format!("\x1bP>|noriba {}\x1b\\", env!("CARGO_PKG_VERSION"));
    assert_eq!(session.drain_terminal_out(), expected.into_bytes());
}

// ---------- delivery hold (#438) ----------

fn feed_7501(s: &mut Session, fake: &Arc<Mutex<FakePty>>, state: &str) {
    let seq = format!("\x1b]7501;state={state}\x07");
    fake.lock().unwrap().push_incoming(seq.as_bytes());
    s.pump();
    s.sync_program_status();
}

#[test]
fn input_holds_only_when_osc7501_is_active() {
    let (mut s, fake) = session_with_fake(80, 24);
    let t0 = Instant::now();
    s.send_input(b"a", t0).unwrap();
    assert_eq!(fake.lock().unwrap().outgoing(), b"a");
    assert_eq!(s.input_hold_until(), None);
    feed_7501(&mut s, &fake, "idle");
    assert_eq!(s.input_hold_until(), None);
    s.send_input(b"b", t0).unwrap();
    assert_eq!(s.input_hold_until(), Some(t0 + input_ledger::HOLD_TIMEOUT));
}

#[test]
fn input_typed_before_osc7501_starts_is_forgotten() {
    for state in ["idle", "working", "blocked", "done", "error"] {
        let (mut s, fake) = session_with_fake(80, 24);
        s.send_input(b"claude", Instant::now()).unwrap();
        s.send_input(b"\r", Instant::now()).unwrap();
        feed_7501(&mut s, &fake, state);
        assert_eq!(s.input_hold_until(), None, "{state}");
    }
}

#[test]
fn input_typed_after_osc7501_starts_holds() {
    let (mut s, fake) = session_with_fake(80, 24);
    feed_7501(&mut s, &fake, "idle");
    let t0 = Instant::now();
    s.send_input(b"a", t0).unwrap();
    // A later report of an already active program forgets nothing.
    feed_7501(&mut s, &fake, "idle");
    assert_eq!(s.input_hold_until(), Some(t0 + input_ledger::HOLD_TIMEOUT));
}

#[test]
fn a_confirmed_submit_ends_the_hold() {
    let (mut s, fake) = session_with_fake(80, 24);
    feed_7501(&mut s, &fake, "idle");
    s.send_input(b"a", Instant::now()).unwrap();
    s.send_input(b"\r", Instant::now()).unwrap();
    assert!(s.input_hold_until().is_some(), "not confirmed yet");
    feed_7501(&mut s, &fake, "working");
    assert_eq!(s.input_hold_until(), None);
}

#[test]
fn enter_while_working_ends_the_hold() {
    let (mut s, fake) = session_with_fake(80, 24);
    feed_7501(&mut s, &fake, "working");
    s.send_input(b"a", Instant::now()).unwrap();
    assert!(s.input_hold_until().is_some());
    s.send_input(b"\r", Instant::now()).unwrap();
    assert_eq!(s.input_hold_until(), None);
}

/// One way a session stops being an OSC 7501 session.
type Clear = fn(&mut Session, &Arc<Mutex<FakePty>>);

#[test]
fn clearing_osc7501_resets_the_ledger() {
    let clears: [Clear; 3] = [
        |s, fake| feed_7501(s, fake, "clear"),
        |s, _| s.clear_osc7501(),
        |s, _| s.settle_dead(),
    ];
    for (i, clear) in clears.iter().enumerate() {
        let (mut s, fake) = session_with_fake(80, 24);
        feed_7501(&mut s, &fake, "idle");
        s.send_input(b"a", Instant::now()).unwrap();
        clear(&mut s, &fake);
        feed_7501(&mut s, &fake, "idle");
        assert_eq!(s.input_hold_until(), None, "way {i}");
    }
}

#[test]
fn a_reconnect_resets_the_ledger() {
    let (mut s, fake) = session_with_fake(80, 24);
    feed_7501(&mut s, &fake, "idle");
    s.send_input(b"a", Instant::now()).unwrap();
    let next = Arc::new(Mutex::new(FakePty::new()));
    s.reconnect(fake_pty_box(next.clone()));
    feed_7501(&mut s, &next, "idle");
    assert_eq!(s.input_hold_until(), None);
}

#[test]
fn plain_send_is_not_input() {
    let (mut s, fake) = session_with_fake(80, 24);
    feed_7501(&mut s, &fake, "idle");
    s.send(b"a").unwrap();
    assert_eq!(s.input_hold_until(), None);
}

#[test]
fn a_failed_write_records_nothing() {
    let (mut s, fake) = session_with_fake(80, 24);
    feed_7501(&mut s, &fake, "idle");
    fake.lock().unwrap().kill();
    assert!(s.send_input(b"a", Instant::now()).is_err());
    assert_eq!(s.input_hold_until(), None);
}

#[test]
fn a_state_other_than_working_keeps_the_hold() {
    for state in ["idle", "blocked", "done", "error"] {
        let (mut s, fake) = session_with_fake(80, 24);
        feed_7501(&mut s, &fake, "idle");
        s.send_input(b"a", Instant::now()).unwrap();
        s.send_input(b"\r", Instant::now()).unwrap();
        feed_7501(&mut s, &fake, state);
        assert!(s.input_hold_until().is_some(), "{state}");
    }
}
