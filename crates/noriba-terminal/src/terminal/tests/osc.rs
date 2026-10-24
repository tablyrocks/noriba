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

// ---------- OSC 8 hyperlinks ----------

fn link_of(t: &Terminal, col: u16, row: u16) -> Option<String> {
    t.cell(col, row).link.as_deref().map(str::to_string)
}

#[test]
fn osc8_links_the_cells_printed_until_it_is_closed() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]8;;https://a.example/x\x1b\\ab\x1b]8;;\x1b\\c");
    assert_eq!(link_of(&t, 0, 0).as_deref(), Some("https://a.example/x"));
    assert_eq!(link_of(&t, 1, 0), link_of(&t, 0, 0));
    assert_eq!(link_of(&t, 2, 0), None);
}

#[test]
fn osc8_uri_with_semicolons_is_rejoined() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]8;id=1;https://a.example/?q=1;2\x07X");
    assert_eq!(
        link_of(&t, 0, 0).as_deref(),
        Some("https://a.example/?q=1;2")
    );
}

#[test]
fn osc8_ignores_other_schemes_and_oversized_uris() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]8;;javascript:alert(1)\x07X");
    assert_eq!(link_of(&t, 0, 0), None);
    let mut t = Terminal::new(4, 1);
    let long = format!("\x1b]8;;https://{}\x07X", "a".repeat(4100));
    t.feed(long.as_bytes());
    assert_eq!(link_of(&t, 0, 0), None);
}

#[test]
fn osc8_file_uri_is_kept() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]8;;file:///C:/w/a.md\x07X");
    assert_eq!(link_of(&t, 0, 0).as_deref(), Some("file:///C:/w/a.md"));
}

#[test]
fn sgr_reset_does_not_end_a_link() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]8;;https://a.example/\x07\x1b[0mX");
    assert_eq!(link_of(&t, 0, 0).as_deref(), Some("https://a.example/"));
}

#[test]
fn erased_cells_have_no_link() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]8;;https://a.example/\x07ab\x1b[1K");
    assert_eq!(link_of(&t, 0, 0), None);
}

#[test]
fn wide_glyph_continuation_cell_carries_the_link() {
    let mut t = Terminal::new(4, 1);
    t.feed("\x1b]8;;https://a.example/\x07日".as_bytes());
    assert_eq!(link_of(&t, 0, 0).as_deref(), Some("https://a.example/"));
    assert_eq!(link_of(&t, 1, 0), link_of(&t, 0, 0));
}

#[test]
fn rep_and_cluster_print_inherit_the_link() {
    let mut t = Terminal::new(6, 1);
    t.feed("\x1b]8;;https://a.example/\x07a\x1b[2b👍🏽".as_bytes());
    for c in 0..4 {
        assert_eq!(
            link_of(&t, c, 0).as_deref(),
            Some("https://a.example/"),
            "col {c}"
        );
    }
}

#[test]
fn osc_longer_than_the_cap_is_dropped_and_parsing_recovers() {
    let mut t = Terminal::new(4, 1);
    let mut bytes = b"\x1b]0;".to_vec();
    bytes.extend(std::iter::repeat_n(b'a', 70_000));
    bytes.extend_from_slice(b"\x07\x1b]0;ok\x07");
    t.feed(&bytes);
    assert_eq!(t.title(), Some("ok"));
}

#[test]
fn ris_ends_an_open_osc8_link() {
    let mut t = Terminal::new(4, 1);
    t.feed(b"\x1b]8;;https://a.example/x\x1b\\a\x1bcb");
    // Whatever RIS leaves on screen, the cells printed after it carry no link.
    let printed_after = (0..4).find(|&c| t.cell(c, 0).ch == 'b').expect("b printed");
    assert_eq!(link_of(&t, printed_after, 0), None);
}

// ---------- OSC 7501 ----------

#[test]
fn osc_7501_query_bel_pushes_response_to_out_buffer() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7501;?\x07");
    assert_eq!(t.drain_out(), b"\x1b]7501;?\x07".to_vec());
}

#[test]
fn osc_7501_query_st_pushes_response_to_out_buffer() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7501;?\x1b\\");
    assert_eq!(t.drain_out(), b"\x1b]7501;?\x07".to_vec());
}

#[test]
fn osc_7501_query_with_whitespace_pushes_response_to_out_buffer() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7501; ? \x07");
    assert_eq!(t.drain_out(), b"\x1b]7501;?\x07".to_vec());
}

#[test]
fn osc_7501_non_query_does_not_push_response() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b]7501;state=working\x07");
    assert!(t.drain_out().is_empty());
}
