//! Integration tests for DECCKM (`\E[?1h` / `\E[?1l`) cursor keys
//! application-mode state tracking on Terminal.
//!
//! The actual arrow-key encoding lives in `noriba-input::encode` (which
//! reads the terminal's `cursor_key_app_mode()` accessor); these tests
//! verify only that the terminal's state flag flips correctly in
//! response to the DEC private-mode CSI.

use noriba_terminal::Terminal;

#[test]
fn decckm_defaults_to_normal_mode() {
    let t = Terminal::new(80, 24);
    assert!(!t.cursor_key_app_mode());
}

#[test]
fn decckm_set_enables_application_mode() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1h");
    assert!(t.cursor_key_app_mode());
}

#[test]
fn decckm_reset_returns_to_normal_mode() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1h");
    assert!(t.cursor_key_app_mode());
    t.feed(b"\x1b[?1l");
    assert!(!t.cursor_key_app_mode());
}

#[test]
fn decckm_idempotent_repeat_sets() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1h");
    t.feed(b"\x1b[?1h");
    assert!(t.cursor_key_app_mode(), "double set still enabled");
}

#[test]
fn decckm_state_survives_alt_screen_toggle() {
    // Alt screen enter/leave preserves SGR + cursor but is orthogonal to
    // DECCKM (which is a terminal-wide mode). Verify the flag persists
    // across `?1049h` / `?1049l`.
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[?1h");
    t.feed(b"\x1b[?1049h");
    assert!(
        t.cursor_key_app_mode(),
        "app mode survives alt-screen enter"
    );
    t.feed(b"\x1b[?1049l");
    assert!(
        t.cursor_key_app_mode(),
        "app mode survives alt-screen leave"
    );
}
