use super::super::input::dnd::normalise_paste_newlines;

#[test]
fn normalise_paste_newlines_collapses_crlf_to_lf() {
    assert_eq!(normalise_paste_newlines("a\r\nb\r\nc"), "a\nb\nc");
}

#[test]
fn normalise_paste_newlines_collapses_lone_cr_to_lf() {
    assert_eq!(normalise_paste_newlines("a\rb\rc"), "a\nb\nc");
}

#[test]
fn normalise_paste_newlines_leaves_lf_alone() {
    assert_eq!(normalise_paste_newlines("a\nb\nc"), "a\nb\nc");
}
