use super::*;

fn msg(text: &str) -> InputEvent {
    InputEvent::Message(text.to_string())
}

#[test]
fn a_bracketed_delivery_then_enter_is_one_message() {
    let mut r = PasteReader::new();
    let ev = r.feed(b"\x1b[200~[noriba msg from w@h id]\nhi\x1b[201~\r");
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\nhi")]);
}

#[test]
fn markers_split_across_reads_are_still_recognized() {
    let mut r = PasteReader::new();
    let input = b"\x1b[200~[noriba msg from w@h id]\nhi\x1b[201~\r";
    let mut ev = Vec::new();
    for b in input {
        ev.extend(r.feed(&[*b]));
    }
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\nhi")]);
}

#[test]
fn two_deliveries_in_one_read_are_two_messages() {
    let mut r = PasteReader::new();
    let ev = r.feed(
        b"\x1b[200~[noriba msg from a@h 1]\nx\x1b[201~\r\x1b[200~[noriba msg from b@h 2]\ny\x1b[201~\r",
    );
    assert_eq!(
        ev,
        vec![
            msg("[noriba msg from a@h 1]\nx"),
            msg("[noriba msg from b@h 2]\ny")
        ]
    );
}

#[test]
fn a_carriage_return_inside_the_paste_is_content() {
    let mut r = PasteReader::new();
    let ev = r.feed(b"\x1b[200~[noriba msg from w@h id]\r\nline\x1b[201~\r");
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\r\nline")]);
}

#[test]
fn a_plain_delivery_without_markers_ends_at_the_carriage_return() {
    let mut r = PasteReader::new();
    let ev = r.feed(b"[noriba msg from w@h id]\nhi\r");
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\nhi")]);
}

#[test]
fn text_without_the_header_is_ignored() {
    let mut r = PasteReader::new();
    // Dropped as text; the Enter that ended it is still an Enter.
    assert_eq!(r.feed(b"hello\r"), vec![InputEvent::Enter]);
    assert_eq!(
        r.feed(b"\x1b[200~hello\x1b[201~\r"),
        vec![InputEvent::Enter]
    );
    // The dropped text does not leak into the next message.
    assert_eq!(
        r.feed(b"[noriba msg from w@h id]\r"),
        vec![msg("[noriba msg from w@h id]")]
    );
}

#[test]
fn ctrl_c_outside_a_paste_interrupts_and_inside_is_content() {
    let mut r = PasteReader::new();
    assert_eq!(
        r.feed(b"[noriba msg from w@h id]\x03"),
        vec![InputEvent::Interrupt]
    );
    // The interrupt cleared what was buffered: this Enter is a bare one.
    assert_eq!(r.feed(b"\r"), vec![InputEvent::Enter]);
    let ev = r.feed(b"\x1b[200~[noriba msg from w@h id]\x03\x1b[201~\r");
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\u{3}")]);
}

#[test]
fn an_oversized_message_is_dropped_once_and_the_next_one_arrives() {
    let mut r = PasteReader::new();
    let mut input = b"\x1b[200~[noriba msg from w@h id]\n".to_vec();
    input.extend(std::iter::repeat_n(b'a', MAX_MESSAGE_BYTES + 10));
    input.extend_from_slice(b"\x1b[201~\r");
    assert_eq!(r.feed(&input), vec![InputEvent::Oversized]);
    assert_eq!(
        r.feed(b"\x1b[200~[noriba msg from w@h id]\nok\x1b[201~\r"),
        vec![msg("[noriba msg from w@h id]\nok")]
    );
}

#[test]
fn no_enter_yet_means_no_message() {
    let mut r = PasteReader::new();
    assert!(
        r.feed(b"\x1b[200~[noriba msg from w@h id]\nhi\x1b[201~")
            .is_empty()
    );
    assert_eq!(r.feed(b"\r"), vec![msg("[noriba msg from w@h id]\nhi")]);
}

#[test]
fn an_escape_that_is_not_a_marker_is_kept_as_content() {
    let mut r = PasteReader::new();
    // Outside a paste: ESC [ A is not a paste start.
    let ev = r.feed(b"[noriba msg from w@h id]\x1b[A!\r");
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\x1b[A!")]);
    // Inside a paste: an ESC [ 2 0 0 ~ is not an end, and ESC ESC [ 2 0 1 ~ still ends.
    let ev = r.feed(b"\x1b[200~[noriba msg from w@h id]\x1b[2x\x1b\x1b[201~\r");
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\x1b[2x\x1b")]);
}

#[test]
fn invalid_utf8_is_replaced_lossily() {
    let mut r = PasteReader::new();
    let ev = r.feed(b"[noriba msg from w@h id]\xff\r");
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\u{fffd}")]);
}

#[test]
fn a_message_of_exactly_the_limit_arrives_and_one_byte_more_is_oversized() {
    let header = b"[noriba msg from w@h id]";
    let mut at_limit = header.to_vec();
    at_limit.resize(MAX_MESSAGE_BYTES, b'a');
    let mut r = PasteReader::new();
    at_limit.push(b'\r');
    let ev = r.feed(&at_limit);
    assert_eq!(ev.len(), 1);
    assert!(matches!(&ev[0], InputEvent::Message(t) if t.len() == MAX_MESSAGE_BYTES));

    let mut over = header.to_vec();
    over.resize(MAX_MESSAGE_BYTES + 1, b'a');
    over.push(b'\r');
    assert_eq!(r.feed(&over), vec![InputEvent::Oversized]);
}

#[test]
fn text_typed_before_a_paste_is_not_part_of_the_message() {
    let mut r = PasteReader::new();
    let ev = r.feed(b"\x1b[A\x1b[200~[noriba msg from w@h id]\nhi\x1b[201~\r");
    assert_eq!(ev, vec![msg("[noriba msg from w@h id]\nhi")]);
}

#[test]
fn a_paste_without_enter_is_replaced_by_the_next_paste() {
    let mut r = PasteReader::new();
    let ev = r.feed(
        b"\x1b[200~[noriba msg from a@h 1]\nx\x1b[201~\x1b[200~[noriba msg from b@h 2]\ny\x1b[201~\r",
    );
    assert_eq!(ev, vec![msg("[noriba msg from b@h 2]\ny")]);
}

#[test]
fn a_new_paste_starts_a_fresh_message_after_an_oversized_one_without_enter() {
    let mut r = PasteReader::new();
    let mut input = b"\x1b[200~[noriba msg from w@h id]\n".to_vec();
    input.extend(std::iter::repeat_n(b'a', MAX_MESSAGE_BYTES + 10));
    input.extend_from_slice(b"\x1b[201~");
    assert_eq!(r.feed(&input), vec![InputEvent::Oversized]);
    assert_eq!(
        r.feed(b"\x1b[200~[noriba msg from w@h id]\nok\x1b[201~\r"),
        vec![msg("[noriba msg from w@h id]\nok")]
    );
}

#[test]
fn ctrl_c_ends_an_oversized_message() {
    let mut r = PasteReader::new();
    let mut input = b"[noriba msg from w@h id]".to_vec();
    input.extend(std::iter::repeat_n(b'a', MAX_MESSAGE_BYTES + 10));
    assert_eq!(r.feed(&input), vec![InputEvent::Oversized]);
    assert_eq!(r.feed(b"\x03"), vec![InputEvent::Interrupt]);
    // Collected again: the next message arrives.
    assert_eq!(
        r.feed(b"[noriba msg from w@h id]\r"),
        vec![msg("[noriba msg from w@h id]")]
    );
}

#[test]
fn an_enter_with_nothing_before_it_is_an_enter_event() {
    let mut r = PasteReader::new();
    assert_eq!(r.feed(b"\r"), vec![InputEvent::Enter]);
    assert_eq!(r.feed(b"\r\r"), vec![InputEvent::Enter, InputEvent::Enter]);
    // An empty paste is no delivery (a delivery starts with the header).
    assert_eq!(r.feed(b"\x1b[200~\x1b[201~\r"), vec![InputEvent::Enter]);
}

#[test]
fn an_enter_that_does_not_complete_a_message_is_an_enter_event() {
    let mut r = PasteReader::new();
    // Typed text, an escape sequence, Alt+Enter and a lone Esc left in the
    // buffer must not swallow the next Enter at the prompt.
    assert_eq!(r.feed(b"hello\r"), vec![InputEvent::Enter]);
    assert_eq!(r.feed(b"\x1b[A\r"), vec![InputEvent::Enter]);
    assert_eq!(r.feed(b"\x1b\r"), vec![InputEvent::Enter]);
    assert_eq!(r.feed(b"x"), vec![]);
    assert_eq!(r.feed(b"\r"), vec![InputEvent::Enter]);
    // And then nothing is left over: the next Enter is a plain one too.
    assert_eq!(r.feed(b"\r"), vec![InputEvent::Enter]);
}

#[test]
fn the_enter_of_a_delivery_is_not_an_enter_event_and_the_next_bare_one_is() {
    let mut r = PasteReader::new();
    let ev = r.feed(b"\x1b[200~[noriba msg from w@h id]\nhi\x1b[201~\r\r");
    assert_eq!(
        ev,
        vec![msg("[noriba msg from w@h id]\nhi"), InputEvent::Enter]
    );
}

#[test]
fn an_enter_after_an_oversized_message_is_not_an_enter_event() {
    let mut r = PasteReader::new();
    let mut input = b"[noriba msg from w@h id]".to_vec();
    input.resize(MAX_MESSAGE_BYTES + 1, b'a');
    assert_eq!(r.feed(&input), vec![InputEvent::Oversized]);
    assert!(r.feed(b"\r").is_empty());
}
