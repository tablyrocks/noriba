use noriba_terminal::Terminal;

#[test]
fn osc_7501_query_triggers_response() {
    let mut term = Terminal::new(80, 24);
    term.process(b"\x1b]7501;?\x07");
    let out = term.drain_out();
    assert_eq!(out, b"\x1b]7501;?\x07");
}

#[test]
fn osc_7501_query_triggers_response_with_st_terminator() {
    let mut term = Terminal::new(80, 24);
    term.process(b"\x1b]7501;?\x1b\\");
    let out = term.drain_out();
    assert_eq!(out, b"\x1b]7501;?\x07");
}

#[test]
fn osc_7501_non_query_does_not_trigger_response() {
    let mut term = Terminal::new(80, 24);
    term.process(b"\x1b]7501;state=working\x07");
    let out = term.drain_out();
    assert!(out.is_empty());
}
