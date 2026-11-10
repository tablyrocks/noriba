use crate::ShellIntegrationEvent;
use crate::Terminal;

#[test]
fn shell_events_is_empty_before_any_osc_133() {
    let t = Terminal::new(80, 24);
    assert!(t.shell_events_len_for_test() == 0);
}

#[test]
fn osc_133_a_produces_prompt_start() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;A\x07");
    let events = t.take_shell_events();
    assert_eq!(events, vec![ShellIntegrationEvent::PromptStart]);
}

#[test]
fn osc_133_b_produces_prompt_end() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;B\x07");
    let events = t.take_shell_events();
    assert_eq!(events, vec![ShellIntegrationEvent::PromptEnd]);
}

#[test]
fn osc_133_c_alone_produces_command_exec_none() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;C\x07");
    let events = t.take_shell_events();
    assert_eq!(
        events,
        vec![ShellIntegrationEvent::CommandExec { command: None }]
    );
}

#[test]
fn osc_133_e_then_c_populates_command() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;E;cmd=cargo build\x07");
    t.feed(b"\x1b]133;C\x07");
    let events = t.take_shell_events();
    assert_eq!(
        events,
        vec![ShellIntegrationEvent::CommandExec {
            command: Some("cargo build".to_string())
        }]
    );
}

#[test]
fn osc_133_e_alone_does_not_produce_event() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;E;cmd=orphan\x07");
    let events = t.take_shell_events();
    assert!(events.is_empty());
}

#[test]
fn osc_133_e_multiple_overwrites_pending() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;E;cmd=first\x07");
    t.feed(b"\x1b]133;E;cmd=second\x07");
    t.feed(b"\x1b]133;C\x07");
    let events = t.take_shell_events();
    assert_eq!(
        events,
        vec![ShellIntegrationEvent::CommandExec {
            command: Some("second".to_string())
        }]
    );
}

#[test]
fn osc_133_d_no_exit_code() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;D\x07");
    let events = t.take_shell_events();
    assert_eq!(
        events,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: None }]
    );
}

#[test]
fn osc_133_d_exit_zero() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;D;0\x07");
    let events = t.take_shell_events();
    assert_eq!(
        events,
        vec![ShellIntegrationEvent::CommandFinish { exit_code: Some(0) }]
    );
}

#[test]
fn osc_133_d_exit_nonzero_and_negative() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;D;1\x07");
    t.feed(b"\x1b]133;D;130\x07");
    t.feed(b"\x1b]133;D;-1\x07");
    let events = t.take_shell_events();
    assert_eq!(
        events,
        vec![
            ShellIntegrationEvent::CommandFinish { exit_code: Some(1) },
            ShellIntegrationEvent::CommandFinish {
                exit_code: Some(130)
            },
            ShellIntegrationEvent::CommandFinish {
                exit_code: Some(-1)
            },
        ]
    );
}

#[test]
fn osc_133_unknown_subtype_ignored() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;Z\x07");
    t.feed(b"\x1b]133;F;something\x07");
    let events = t.take_shell_events();
    assert!(events.is_empty());
}

#[test]
fn osc_133_empty_params_ignored() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133\x07");
    let events = t.take_shell_events();
    assert!(events.is_empty());
}

#[test]
fn take_shell_events_drains_buffer() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;A\x07\x1b]133;B\x07");
    let first = t.take_shell_events();
    assert_eq!(first.len(), 2);
    let second = t.take_shell_events();
    assert!(second.is_empty());
}

#[test]
fn osc_133_parser_1000_events_under_5ms() {
    // Loose upper bound to absorb CI environment variance while catching
    // orders-of-magnitude regressions. Local dev typically completes in
    // under 100µs; CI may run 5-10x slower. The 5ms threshold gives ~50x
    // headroom over the local baseline so ordinary jitter (thread
    // scheduler, kernel timer ticks) does not flake the test, while
    // still catching real regressions that would push into the tens of ms.
    let mut t = Terminal::new(80, 24);
    let payload = concat!(
        "\x1b]133;A\x07",
        "\x1b]133;E;cmd=echo hi\x07",
        "\x1b]133;C\x07",
        "\x1b]133;D;0\x07",
        "\x1b]133;B\x07",
    );
    // 200 iterations * 5 events per iteration = 1000 events.
    let start = std::time::Instant::now();
    for _ in 0..200 {
        t.feed(payload.as_bytes());
    }
    // Drain to include queue mgmt in the measurement.
    let _ = t.take_shell_events();
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_millis(5),
        "OSC 133 parser processed 1000 events in {elapsed:?} (>5ms threshold)"
    );
}

#[test]
fn osc_133_st_and_bel_terminators_both_parse() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;A\x07"); // BEL terminator
    t.feed(b"\x1b]133;B\x1b\\"); // ST terminator
    let events = t.take_shell_events();
    assert_eq!(
        events,
        vec![
            ShellIntegrationEvent::PromptStart,
            ShellIntegrationEvent::PromptEnd,
        ]
    );
}

#[test]
fn osc_133_p_home_populates_terminal_home() {
    let mut t = Terminal::new(80, 24);
    assert_eq!(t.home(), None);
    t.feed(b"\x1b]133;P;home=/home/yoichiro\x07");
    assert_eq!(t.home(), Some("/home/yoichiro"));
}

#[test]
fn osc_133_p_home_decodes_percent_encoded_characters() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;P;home=/home/%E3%83%86%E3%82%B9%E3%83%88%20user\x07");
    assert_eq!(t.home(), Some("/home/テスト user"));
}

#[test]
fn osc_133_p_home_rejects_oversized_payload() {
    let mut t = Terminal::new(80, 24);
    let mut payload = b"\x1b]133;P;home=/home/".to_vec();
    payload.extend(vec![b'a'; 1050]);
    payload.push(0x07);
    t.feed(&payload);
    assert_eq!(t.home(), None);
}

#[test]
fn osc_133_p_home_rejects_control_characters() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]133;P;home=/home/foo\nbar\x07");
    assert_eq!(t.home(), None);
}
