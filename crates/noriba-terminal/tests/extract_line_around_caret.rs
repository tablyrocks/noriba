use noriba_terminal::Terminal;

#[test]
fn extract_line_around_caret_returns_current_row_context() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"hello world");
    // Cursor is at col 11 (after "hello world"). Ask for 5 chars back
    // and 3 chars forward.
    let ctx = t.extract_line_around_caret(5, 3);
    // Expected: "world" (5 chars back from col 11 = cols 6..11) + "" (nothing after cursor)
    assert!(ctx.contains("world"), "expected 'world' in {:?}", ctx);
}

#[test]
fn extract_line_around_caret_pads_with_spaces_when_before_end_of_line() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"abc");
    // Cursor at col 3. Ask for 3 back + 5 forward.
    let ctx = t.extract_line_around_caret(3, 5);
    // Before: "abc" (cols 0..3), after: 5 blank cells (cols 3..8)
    assert!(
        ctx.starts_with("abc"),
        "expected leading 'abc' in {:?}",
        ctx
    );
    assert_eq!(
        ctx.chars().count(),
        8,
        "expected 8 total chars in {:?}",
        ctx
    );
}

#[test]
fn extract_line_around_caret_clamps_at_left_edge() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"ab");
    // Cursor at col 2. Ask for 10 back + 0 forward.
    let ctx = t.extract_line_around_caret(10, 0);
    // Left clamp: only "ab" (2 chars).
    assert_eq!(ctx, "ab");
}

#[test]
fn extract_line_around_caret_clamps_at_right_edge() {
    let mut t = Terminal::new(10, 24); // 10-col grid
    t.feed(b"hi");
    // Cursor at col 2. Ask for 0 back + 100 forward.
    let ctx = t.extract_line_around_caret(0, 100);
    // Right clamp: 8 blank cells (col 2..10).
    assert_eq!(ctx.chars().count(), 8);
    assert!(ctx.chars().all(|c| c == ' '));
}

#[test]
fn extract_line_around_caret_includes_wide_chars_as_single_codepoint() {
    let mut t = Terminal::new(80, 24);
    t.feed("こんにちは".as_bytes());
    // Cursor at col 10 (5 wide chars × 2 cells). Ask for 6 back + 0 forward.
    let ctx = t.extract_line_around_caret(6, 0);
    // 6 cells back covers "にちは" (3 wide chars × 2 = 6 cells).
    // The continuation cells collapse — result should be exactly the 3 chars.
    assert_eq!(ctx, "にちは");
}

#[test]
fn extract_line_around_caret_left_clamp_handles_huge_before_chars() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"hello");
    // Cursor at col 5 (after "hello"). Ask for 65536 chars back (exact multiple of u16::MAX).
    // Without the fix, this would truncate 65536 as u16 = 0, yielding "hello" (wrong).
    // With the fix, it should clamp to col 0, yielding the full content "hello".
    let ctx = t.extract_line_around_caret(65536, 0);
    assert_eq!(
        ctx, "hello",
        "expected full line content with huge before_chars"
    );
}
