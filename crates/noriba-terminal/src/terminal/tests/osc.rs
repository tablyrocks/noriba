use super::super::*;

// ---------- OSC / BEL ----------

#[test]
fn osc_0_sets_the_window_title() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]0;my title\x07");
    assert_eq!(t.title(), Some("my title"));
}

#[test]
fn osc_2_also_sets_the_window_title() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]2;another\x07");
    assert_eq!(t.title(), Some("another"));
}

#[test]
fn take_title_update_returns_new_title_once() {
    let mut t = Terminal::new(4, 1);
    assert_eq!(t.take_title_update(), None);
    t.feed(b"\x1b]0;first\x07");
    assert_eq!(t.take_title_update().as_deref(), Some("first"));
    assert_eq!(t.take_title_update(), None);
    // Emitting the exact same title string triggers an update again
    t.feed(b"\x1b]0;first\x07");
    assert_eq!(t.take_title_update().as_deref(), Some("first"));
    assert_eq!(t.take_title_update(), None);
}

#[test]
fn unrelated_osc_does_not_touch_the_title() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]52;c;SGVsbG8=\x07");
    assert!(t.title().is_none());
}

#[test]
fn later_osc_replaces_the_title() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]0;first\x07");
    t.feed(b"\x1b]0;second\x07");
    assert_eq!(t.title(), Some("second"));
}

#[test]
fn bel_increments_the_take_bell_events_counter() {
    let mut t = Terminal::new(4, 1);
    assert_eq!(t.take_bell_events(), 0);
    t.feed(b"\x07\x07\x07");
    assert_eq!(t.take_bell_events(), 3);
    assert_eq!(t.take_bell_events(), 0);
}

#[test]
fn private_mode_does_not_move_the_cursor() {
    let mut t = Terminal::new(5, 3);
    t.set_cursor(Cursor { col: 2, row: 1 });
    t.feed(b"\x1b[?25h");
    assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
}

#[test]
fn cwd_is_none_before_shell_emits_osc_7() {
    let t = Terminal::new(80, 24);
    assert_eq!(t.cwd(), None);
}

#[test]
fn osc_7_bel_terminated_sets_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
}

#[test]
fn osc_7_st_terminated_sets_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/home/yoichiro\x1b\\");
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
}

#[test]
fn osc_7_strips_windows_style_host_prefix() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://DANDYC:\\Users\\yoichiro\x1b\\");
    assert_eq!(t.cwd(), Some("C:\\Users\\yoichiro"));
}

#[test]
fn osc_7_percent_decodes_payload() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/home/yo%20ichiro\x07");
    assert_eq!(t.cwd(), Some("/home/yo ichiro"));
}

#[test]
fn osc_7_without_file_scheme_is_ignored() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;not-a-url\x07");
    assert_eq!(t.cwd(), None);
}

#[test]
fn osc_7_empty_payload_is_ignored() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;\x07");
    assert_eq!(t.cwd(), None);
}

#[test]
fn later_osc_7_replaces_the_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/first\x07");
    t.feed(b"\x1b]7;file://host/second\x07");
    assert_eq!(t.cwd(), Some("/second"));
}

#[test]
fn malformed_osc_7_after_valid_preserves_prior_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
    // Malformed follow-up (no file:// scheme) must not clobber the valid cwd.
    t.feed(b"\x1b]7;not-a-url\x07");
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
    // Empty payload also non-destructive.
    t.feed(b"\x1b]7;\x07");
    assert_eq!(t.cwd(), Some("/home/yoichiro"));
}

#[test]
fn osc_7_percent_decodes_multibyte_utf8() {
    let mut t = Terminal::new(80, 24);
    // "/home/やま" — 2 Japanese chars, 6 UTF-8 bytes, encoded as 6 %HH pairs.
    t.feed(b"\x1b]7;file://host/home/%E3%82%84%E3%81%BE\x07");
    assert_eq!(t.cwd(), Some("/home/やま"));
}

#[test]
fn osc_0_does_not_touch_cwd() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]0;my title\x07");
    assert_eq!(t.cwd(), None);
}

/// v0.5.0-mac.5a spec §1-6: the zsh / bash hooks percent-encode every
/// byte outside [A-Za-z0-9/._~-]; a path mixing spaces, '%', ';', ':' and
/// Japanese must decode back to the original UTF-8 (an unencoded ';'
/// would have split the OSC parameters).
#[test]
fn osc_7_decodes_hook_encoded_space_percent_semicolon_and_japanese() {
    let mut t = Terminal::new(80, 24);
    t.feed(
        b"\x1b]7;file://my-mac.local/Users/yo/dir%20with%20space/%E6%97%A5%E6%9C%AC/100%25/a%3Bb%3Ac\x1b\\",
    );
    assert_eq!(t.cwd(), Some("/Users/yo/dir with space/日本/100%/a;b:c"));
}

/// A raw (unencoded) '%' from a third-party emitter is kept as-is.
#[test]
fn osc_7_keeps_a_bare_percent_that_is_not_an_escape() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7;file://host/tmp/100%\x1b\\");
    assert_eq!(t.cwd(), Some("/tmp/100%"));
}
