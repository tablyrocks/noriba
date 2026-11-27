//! `terminal_defaults`: the defaults every terminal of this app starts from (#7).
use noriba_terminal::CursorStyle;

use crate::app::lifecycle::terminal_defaults;

#[test]
fn terminal_defaults_carry_this_crates_version_and_the_given_values() {
    let d = terminal_defaults(CursorStyle::Bar, false, 1234);
    assert_eq!(d.app_version, Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(d.cursor_style, CursorStyle::Bar);
    assert!(!d.cursor_blinking);
    assert_eq!(d.scrollback_lines, 1234);
}
