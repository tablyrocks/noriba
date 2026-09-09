use noriba_terminal::Terminal;

fn setup() -> Terminal {
    Terminal::new(80, 24)
}

fn pos(t: &Terminal) -> (u16, u16) {
    let c = t.cursor();
    (c.row, c.col)
}

#[test]
fn cha_moves_cursor_to_absolute_column_leaving_row_unchanged() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H"); // CUP to row 5 col 10 (1-based)
    t.feed(b"\x1b[20G"); // CHA to col 20
    assert_eq!(pos(&t), (4, 19)); // 0-based internal
}

#[test]
fn cha_default_param_moves_to_column_1() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[G");
    assert_eq!(pos(&t), (4, 0));
}

#[test]
fn cha_param_zero_treated_as_one() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[0G");
    assert_eq!(pos(&t), (4, 0));
}

#[test]
fn cha_clamps_to_last_column() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[999G");
    assert_eq!(pos(&t), (4, 79));
}

#[test]
fn hpa_behaves_identically_to_cha() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[20`"); // HPA to col 20
    assert_eq!(pos(&t), (4, 19));
}

#[test]
fn hpa_default_and_zero_move_to_column_1() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[`");
    assert_eq!(pos(&t), (4, 0));
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[0`");
    assert_eq!(pos(&t), (4, 0));
}

#[test]
fn hpa_clamps_to_last_column() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[999`");
    assert_eq!(pos(&t), (4, 79));
}

#[test]
fn vpa_moves_cursor_to_absolute_row_leaving_col_unchanged() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H"); // CUP row 5 col 10
    t.feed(b"\x1b[12d"); // VPA row 12
    assert_eq!(pos(&t), (11, 9));
}

#[test]
fn vpa_default_and_zero_move_to_row_1() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[d");
    assert_eq!(pos(&t), (0, 9));
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[0d");
    assert_eq!(pos(&t), (0, 9));
}

#[test]
fn vpa_clamps_to_live_bottom() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[999d");
    assert_eq!(pos(&t), (23, 9));
}

#[test]
fn cnl_moves_cursor_down_n_lines_to_column_0() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H"); // CUP row 5 col 10
    t.feed(b"\x1b[3E"); // CNL 3 lines down
    assert_eq!(pos(&t), (7, 0));
}

#[test]
fn cnl_default_moves_one_line_down() {
    let mut t = setup();
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[E");
    assert_eq!(pos(&t), (5, 0));
}

#[test]
fn cnl_clamps_to_live_bottom() {
    let mut t = setup();
    t.feed(b"\x1b[20;10H");
    t.feed(b"\x1b[999E");
    assert_eq!(pos(&t), (23, 0));
}

#[test]
fn cpl_moves_cursor_up_n_lines_to_column_0() {
    let mut t = setup();
    t.feed(b"\x1b[10;20H");
    t.feed(b"\x1b[3F");
    assert_eq!(pos(&t), (6, 0));
}

#[test]
fn cpl_default_moves_one_line_up() {
    let mut t = setup();
    t.feed(b"\x1b[10;20H");
    t.feed(b"\x1b[F");
    assert_eq!(pos(&t), (8, 0));
}

#[test]
fn cpl_clamps_to_live_top() {
    let mut t = setup();
    t.feed(b"\x1b[3;20H");
    t.feed(b"\x1b[999F");
    assert_eq!(pos(&t), (0, 0));
}

#[test]
fn absolute_csi_works_in_alt_screen() {
    let mut t = setup();
    t.feed(b"\x1b[?1049h"); // enter alt screen
    t.feed(b"\x1b[5;10H");
    t.feed(b"\x1b[15G");
    assert_eq!(pos(&t), (4, 14));
    t.feed(b"\x1b[10d");
    assert_eq!(pos(&t), (9, 14));
    t.feed(b"\x1b[2E");
    assert_eq!(pos(&t), (11, 0));
    t.feed(b"\x1b[?1049l"); // leave alt screen
}
