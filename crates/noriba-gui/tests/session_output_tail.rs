#![cfg(target_os = "windows")]

use noriba_gui::session::session_with_fake;

#[test]
fn session_without_output_tail_no_op_push() {
    let (mut s, fake) = session_with_fake(80, 24);
    assert!(s.output_tail.is_none());
    fake.lock().unwrap().push_incoming(b"hello\nworld\n");
    s.pump();
    // Not opted in: pump must not allocate/populate a tail buffer.
    assert!(s.output_tail.is_none());
}

#[test]
fn session_with_output_tail_push_and_cap() {
    let (mut s, fake) = session_with_fake(80, 24);
    s.enable_output_tail();
    assert!(s.output_tail.is_some());

    for i in 0..60 {
        // No trailing newline: each pump call is its own chunk, so
        // `split('\n')` yields exactly one line per iteration.
        fake.lock()
            .unwrap()
            .push_incoming(format!("line {i}").as_bytes());
        s.pump();
    }

    let tail = s.output_tail.as_ref().unwrap().lock().unwrap();
    assert_eq!(tail.len(), 50);
    assert_eq!(tail.front().unwrap(), "line 10");
    assert_eq!(tail.back().unwrap(), "line 59");
}

#[test]
fn output_tail_drops_trailing_newline_artifact() {
    // Simulates a typical PTY chunk: 60 newline-terminated lines delivered
    // in one read, the shape real shell output actually takes.
    let (mut s, fake) = session_with_fake(80, 24);
    s.enable_output_tail();

    let chunk: String = (0..60).map(|i| format!("line {i}\n")).collect();
    fake.lock().unwrap().push_incoming(chunk.as_bytes());
    s.pump();

    let tail = s.output_tail.as_ref().unwrap().lock().unwrap();
    assert_eq!(tail.len(), 50, "no empty-string dilution from split('\\n')");
    assert_eq!(tail.front().unwrap(), "line 10");
    assert_eq!(tail.back().unwrap(), "line 59");
}

#[test]
fn output_tail_preserves_real_blank_lines() {
    let (mut s, fake) = session_with_fake(80, 24);
    s.enable_output_tail();

    fake.lock().unwrap().push_incoming(b"a\n\nb\n");
    s.pump();

    let tail = s.output_tail.as_ref().unwrap().lock().unwrap();
    assert_eq!(
        tail.iter().cloned().collect::<Vec<_>>(),
        vec!["a".to_string(), "".to_string(), "b".to_string()]
    );
}
