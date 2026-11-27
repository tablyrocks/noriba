//! Integration test for XTVERSION (`\E[>0q`) — a query the shell uses
//! to discover the terminal's name/version so it can pick capability
//! profiles without waiting on a timeout. Ink (Claude Code's UI) sends
//! this at startup; a missing response cost ~500 ms per session before
//! this feature was added.

use noriba_terminal::{Terminal, TerminalDefaults};

fn xtversion_reply(t: &mut Terminal) -> Vec<u8> {
    t.feed(b"\x1b[>0q");
    t.drain_out()
}

#[test]
fn xtversion_without_an_app_version_answers_the_name_only() {
    let mut t = Terminal::new(80, 24);
    assert_eq!(xtversion_reply(&mut t), b"\x1bP>|noriba\x1b\\".to_vec());
}

#[test]
fn xtversion_reports_the_app_version_it_was_given() {
    // 9.8.7 is not this crate's own version (0.0.1): the reply must carry
    // what the application passed, never the terminal crate's version.
    let defaults = TerminalDefaults {
        app_version: Some("9.8.7"),
        ..TerminalDefaults::default()
    };
    let mut t = Terminal::with_defaults(80, 24, defaults);
    let reply = xtversion_reply(&mut t);
    assert_eq!(reply, b"\x1bP>|noriba 9.8.7\x1b\\".to_vec());
    assert!(
        !String::from_utf8_lossy(&reply).contains(env!("CARGO_PKG_VERSION")),
        "the terminal crate's own version leaked into the reply"
    );
}

#[test]
fn xtversion_query_without_matching_intermediate_is_ignored() {
    // Regression guard: `\E[0q` (no `>` intermediate) is NOT XTVERSION —
    // it's some other private/unknown CSI and must not produce a reply.
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[0q");
    let reply = t.drain_out();
    assert!(
        reply.is_empty(),
        "bare `\\E[0q` should not trigger XTVERSION; got {:?}",
        reply
    );
}
