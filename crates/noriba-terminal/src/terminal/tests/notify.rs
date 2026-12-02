use super::super::*;

fn kinds(t: &mut Terminal) -> Vec<NotificationKind> {
    t.take_notifications().into_iter().map(|n| n.kind).collect()
}

#[test]
fn osc_9_message_is_one_notification_with_bel_or_st() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]9;Claude is waiting for your input\x07");
    assert_eq!(kinds(&mut t), vec![NotificationKind::Osc9]);
    t.feed(b"\x1b]9;Agent turn complete\x1b\\");
    assert_eq!(kinds(&mut t), vec![NotificationKind::Osc9]);
}

#[test]
fn osc_9_numeric_subcommands_are_not_notifications() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]9;4;1;50\x07");
    t.feed(b"\x1b]9;9;C:\\Users\\x\x07");
    t.feed(b"\x1b]9;\x07");
    assert!(kinds(&mut t).is_empty());
}

#[test]
fn osc_777_notify_counts_and_other_777_commands_do_not() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]777;notify;Claude Code;waiting\x07");
    t.feed(b"\x1b]777;preexec\x07");
    assert_eq!(kinds(&mut t), vec![NotificationKind::Osc777]);
}

#[test]
fn osc_99_claude_code_triple_counts_once_even_across_takes() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]99;i=7:d=0:p=title;Claude Code\x1b\\");
    assert!(kinds(&mut t).is_empty(), "d=0 is not done yet");
    t.feed(b"\x1b]99;i=7:p=body;waiting\x1b\\");
    assert_eq!(kinds(&mut t), vec![NotificationKind::Osc99]);
    t.feed(b"\x1b]99;i=7:d=1:a=focus;\x1b\\");
    assert!(kinds(&mut t).is_empty(), "same id counts once");
}

#[test]
fn osc_99_distinct_ids_and_missing_ids_each_count() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]99;i=1;one\x1b\\\x1b]99;i=2;two\x1b\\");
    t.feed(b"\x1b]99;;plain\x1b\\\x1b]99;;plain again\x1b\\");
    assert_eq!(kinds(&mut t).len(), 4);
}

#[test]
fn osc_99_queries_are_ignored() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]99;i=3:p=?;\x1b\\");
    assert!(kinds(&mut t).is_empty());
}

#[test]
fn take_notifications_drains() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]9;hi\x07");
    assert_eq!(t.take_notifications().len(), 1);
    assert!(t.take_notifications().is_empty());
}

#[test]
fn a_bel_that_ends_an_osc_is_not_a_bell() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]9;hi\x07\x1b]0;title\x07");
    assert_eq!(t.take_bell_events(), 0);
    t.feed(b"\x07");
    assert_eq!(t.take_bell_events(), 1);
}

#[test]
fn decset_1004_toggles_focus_reporting() {
    let mut t = Terminal::new(10, 2);
    assert!(!t.focus_reporting());
    t.feed(b"\x1b[?1004h");
    assert!(t.focus_reporting());
    t.feed(b"\x1b[?1004l");
    assert!(!t.focus_reporting());
}

#[test]
fn alternate_screen_switches_keep_focus_reporting() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b[?1004h\x1b[?1049h\x1b[?1049l");
    assert!(t.focus_reporting());
}

#[test]
fn reset_focus_reporting_turns_it_off() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b[?1004h");
    t.reset_focus_reporting();
    assert!(!t.focus_reporting());
}

#[test]
fn focus_report_bytes_are_csi_i_and_csi_o() {
    assert_eq!(Terminal::focus_report_bytes(true), b"\x1b[I");
    assert_eq!(Terminal::focus_report_bytes(false), b"\x1b[O");
}

fn texts(t: &mut Terminal) -> Vec<(Option<String>, Option<String>)> {
    t.take_notifications()
        .into_iter()
        .map(|n| (n.title, n.body))
        .collect()
}

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

#[test]
fn osc_9_body_is_the_message() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]9;Claude needs your permission to use Bash\x07");
    assert_eq!(
        texts(&mut t),
        vec![(None, s("Claude needs your permission to use Bash"))]
    );
}

#[test]
fn osc_9_body_keeps_semicolons() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]9;Run cargo test; then deploy\x07");
    assert_eq!(
        texts(&mut t),
        vec![(None, s("Run cargo test; then deploy"))]
    );
}

#[test]
fn osc_777_has_title_and_body() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]777;notify;Claude Code;waiting; really\x07");
    assert_eq!(
        texts(&mut t),
        vec![(s("Claude Code"), s("waiting; really"))]
    );
}

#[test]
fn osc_99_claude_code_triple_joins_title_and_body() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]99;i=7:d=0:p=title;Claude Code\x1b\\");
    t.feed(b"\x1b]99;i=7:p=body;Claude is waiting for your input\x1b\\");
    t.feed(b"\x1b]99;i=7:d=1:a=focus;\x1b\\");
    assert_eq!(
        texts(&mut t),
        vec![(s("Claude Code"), s("Claude is waiting for your input"))]
    );
}

#[test]
fn osc_99_plain_payload_is_the_body() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]99;;plain; with semicolon\x1b\\");
    assert_eq!(texts(&mut t), vec![(None, s("plain; with semicolon"))]);
}

#[test]
fn osc_99_base64_payload_is_dropped() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]99;i=9:e=1;aGVsbG8=\x1b\\");
    assert_eq!(texts(&mut t), vec![(None, None)]);
}

#[test]
fn osc_99_new_id_discards_the_old_buffer() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]99;i=1:d=0:p=title;Old\x1b\\");
    t.feed(b"\x1b]99;i=2:p=body;New body\x1b\\");
    assert_eq!(texts(&mut t), vec![(None, s("New body"))]);
}

#[test]
fn notification_text_is_capped_at_4_kb_and_lossy() {
    let mut t = Terminal::new(10, 2);
    let mut msg = b"\x1b]9;".to_vec();
    msg.extend(std::iter::repeat_n(b'a', 5000));
    msg.extend(b"\xff\x07");
    t.feed(&msg);
    let (_, body) = texts(&mut t).remove(0);
    assert_eq!(body.unwrap().len(), 4096);
}

#[test]
fn empty_texts_are_none() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]777;notify;;\x07");
    assert_eq!(texts(&mut t), vec![(None, None)]);
}

#[test]
fn osc_99_chunks_of_one_id_are_appended() {
    let mut t = Terminal::new(10, 2);
    t.feed(b"\x1b]99;i=5:d=0:p=title;Build \x1b\\");
    t.feed(b"\x1b]99;i=5:d=0:p=title;finished\x1b\\");
    t.feed(b"\x1b]99;i=5:d=0:p=body;All tests \x1b\\");
    t.feed(b"\x1b]99;i=5:p=body;passed\x1b\\");
    assert_eq!(
        texts(&mut t),
        vec![(s("Build finished"), s("All tests passed"))]
    );
}

#[test]
fn osc_99_appended_chunks_are_capped_at_4_kb_on_a_char_boundary() {
    let mut t = Terminal::new(10, 2);
    let mut first = b"\x1b]99;i=6:d=0:p=body;".to_vec();
    first.extend(std::iter::repeat_n(b'a', 4095));
    first.extend(b"\x1b\\");
    t.feed(&first);
    t.feed("\x1b]99;i=6:p=body;\u{e9}z\x1b\\".as_bytes());
    let (_, body) = texts(&mut t).remove(0);
    assert_eq!(body, Some("a".repeat(4095)));
}
