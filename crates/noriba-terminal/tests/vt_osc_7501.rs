use noriba_terminal::{ProgramBlockedKind, ProgramState, ProgramStatusEvent, Terminal};

#[test]
fn test_osc_7501_state_working_progress() {
    let mut term = Terminal::new(80, 24);
    term.process(b"\x1b]7501;state=working:progress=45\x07");

    let mut events = Vec::new();
    term.drain_program_status_events(&mut events);
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        ProgramStatusEvent {
            state: ProgramState::Working,
            kind: None,
            title: None,
            message: None,
            progress: Some(45),
            id: None,
        }
    );
}

#[test]
fn test_osc_7501_state_blocked_permission_msg() {
    let mut term = Terminal::new(80, 24);
    // "execute cargo test" base64 is "ZXhlY3V0ZSBjYXJnbyB0ZXN0"
    term.process(b"\x1b]7501;state=blocked:kind=permission:msg=ZXhlY3V0ZSBjYXJnbyB0ZXN0\x07");

    let mut events = Vec::new();
    term.drain_program_status_events(&mut events);
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        ProgramStatusEvent {
            state: ProgramState::Blocked,
            kind: Some(ProgramBlockedKind::Permission),
            title: None,
            message: Some("execute cargo test".to_string()),
            progress: None,
            id: None,
        }
    );
}

#[test]
fn test_osc_7501_corrupted_base64_handled_gracefully() {
    let mut term = Terminal::new(80, 24);
    term.process(b"\x1b]7501;state=error:msg=???invalid-base64!!!\x07");

    let mut events = Vec::new();
    term.drain_program_status_events(&mut events);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].state, ProgramState::Error);
    assert_eq!(events[0].message, None);
}

#[test]
fn test_osc_7501_overlength_sanitization_capped_at_2048_bytes() {
    let mut term = Terminal::new(80, 24);
    // "QUFB" is 3 'A's in base64. 1000 repetitions = 3000 'A's.
    let b64 = "QUFB".repeat(1000);
    let seq = format!("\x1b]7501;state=working:msg={b64}\x07");
    term.process(seq.as_bytes());

    let mut events = Vec::new();
    term.drain_program_status_events(&mut events);
    assert_eq!(events.len(), 1);
    let msg = events[0]
        .message
        .as_ref()
        .expect("message should be present");
    assert_eq!(msg.len(), 2048);
    assert_eq!(msg, &"A".repeat(2048));
}

#[test]
fn test_osc_7501_control_codes_sanitized_to_spaces() {
    let mut term = Terminal::new(80, 24);
    // raw: "hello\nworld\r\x1b[31m\x00test"
    // base64: "aGVsbG8Kd29ybGQNElszMW0AdGVzdA=="
    term.process(b"\x1b]7501;state=blocked:kind=question:msg=aGVsbG8Kd29ybGQNElszMW0AdGVzdA==\x07");

    let mut events = Vec::new();
    term.drain_program_status_events(&mut events);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].state, ProgramState::Blocked);
    assert_eq!(events[0].kind, Some(ProgramBlockedKind::Question));
    assert_eq!(events[0].message.as_deref(), Some("hello world  [31m test"));
}

#[test]
fn test_osc_7501_drain_program_status_events() {
    let mut term = Terminal::new(80, 24);
    term.process(b"\x1b]7501;state=working:progress=10\x07");
    term.process(b"\x1b]7501;state=blocked:kind=auth\x07");
    term.process(b"\x1b]7501;state=done\x07");

    let mut events = Vec::new();
    term.drain_program_status_events(&mut events);
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].state, ProgramState::Working);
    assert_eq!(events[0].progress, Some(10));
    assert_eq!(events[1].state, ProgramState::Blocked);
    assert_eq!(events[1].kind, Some(ProgramBlockedKind::Auth));
    assert_eq!(events[2].state, ProgramState::Done);

    // Second drain should be empty
    let mut second = Vec::new();
    term.drain_program_status_events(&mut second);
    assert!(second.is_empty());

    // Drain should append to existing vector
    term.process(b"\x1b]7501;state=idle\x07");
    let mut existing = vec![ProgramStatusEvent {
        state: ProgramState::Clear,
        kind: None,
        title: None,
        message: None,
        progress: None,
        id: None,
    }];
    term.drain_program_status_events(&mut existing);
    assert_eq!(existing.len(), 2);
    assert_eq!(existing[0].state, ProgramState::Clear);
    assert_eq!(existing[1].state, ProgramState::Idle);
}

#[test]
fn test_osc_7501_semicolon_delimited_and_st_terminator() {
    let mut term = Terminal::new(80, 24);
    term.process(b"\x1b]7501;state=working;progress=75;id=agent-1\x1b\\");

    let mut events = Vec::new();
    term.drain_program_status_events(&mut events);
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0],
        ProgramStatusEvent {
            state: ProgramState::Working,
            kind: None,
            title: None,
            message: None,
            progress: Some(75),
            id: Some("agent-1".to_string()),
        }
    );
}

#[test]
fn test_osc_7501_title_base64_decoded() {
    let mut term = Terminal::new(80, 24);
    // "Task title" base64 is "VGFzayB0aXRsZQ=="
    term.process(b"\x1b]7501;state=working:title=VGFzayB0aXRsZQ==\x07");

    let mut events = Vec::new();
    term.drain_program_status_events(&mut events);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].title.as_deref(), Some("Task title"));
}
