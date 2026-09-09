//! Integration test for XTVERSION (`\E[>0q`) — a query the shell uses
//! to discover the terminal's name/version so it can pick capability
//! profiles without waiting on a timeout. Ink (Claude Code's UI) sends
//! this at startup; a missing response cost ~500 ms per session before
//! this feature was added.

use noriba_terminal::Terminal;

#[test]
fn xtversion_query_produces_dcs_reply_with_noriba_name() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[>0q");
    let reply = t.drain_out();
    let reply_str = std::str::from_utf8(&reply).expect("reply is UTF-8");
    // Reply must be a DCS string in the form `\EP>|noriba <version>\E\\`
    assert!(
        reply_str.starts_with("\x1bP>|noriba "),
        "reply should start with DCS `>|noriba `; got {:?}",
        reply_str
    );
    assert!(
        reply_str.ends_with("\x1b\\"),
        "reply should end with ST (`\\E\\`); got {:?}",
        reply_str
    );
}

#[test]
fn xtversion_reply_carries_cargo_package_version() {
    let mut t = Terminal::new(80, 24);
    t.feed(b"\x1b[>0q");
    let reply = t.drain_out();
    let reply_str = std::str::from_utf8(&reply).unwrap();
    // The version segment must equal Cargo's own package version so a
    // tagging bump automatically flows through the wire format.
    assert!(
        reply_str.contains(env!("CARGO_PKG_VERSION")),
        "reply should embed CARGO_PKG_VERSION `{}`; got {:?}",
        env!("CARGO_PKG_VERSION"),
        reply_str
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
