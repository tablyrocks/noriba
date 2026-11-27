//! XTVERSION (`ESC [ > 0 q`) through a real unix PTY (issue #7).
//!
//! A client on a real PTY writes the query; the terminal answers with the version the application
//! passed in `TerminalDefaults::app_version`; the client reads the reply from its stdin and prints
//! it as hex. This pins that the query survives the PTY and that the reply reaches the client byte
//! for byte (`ESC P > | noriba 9.8.7 ESC \`, 18 bytes).
//!
//! The loop is the one a real terminal runs (read, `feed`, write `drain_out()` back) and it stops
//! on the `:DONE` marker, which the client prints only after it has read all 18 bytes.
//!
//! Runs with the macOS test suite (`cargo test -p noriba-pty`, Gate 1); `cargo check-mac` compiles
//! it on a Windows host.
#![cfg(unix)]

use std::time::{Duration, Instant};

use noriba_pty::{NativePty, Pty, PtySpec};
use noriba_terminal::{Terminal, TerminalDefaults};

const COLS: u16 = 80;
const ROWS: u16 = 24;

/// Raw mode without echo so the reply reaches `dd` unchanged, then the query, then the 18 reply
/// bytes as hex between `HEX:` and `:DONE`.
const SCRIPT: &str = r"stty raw -echo; printf 'READY\033[>0q'; printf 'HEX:'; dd bs=1 count=18 2>/dev/null | od -An -tx1 | tr -d ' \n'; printf ':DONE'";

#[test]
fn xtversion_from_a_client_is_answered_with_the_given_version() {
    let mut pty = NativePty::spawn(PtySpec {
        exe: "/bin/sh".into(),
        args: vec!["-c".into(), SCRIPT.into()],
        cols: COLS,
        rows: ROWS,
        cwd: None,
        env: Vec::new(),
    })
    .expect("spawn /bin/sh");
    let mut term = Terminal::with_defaults(
        COLS,
        ROWS,
        TerminalDefaults {
            app_version: Some("9.8.7"),
            ..TerminalDefaults::default()
        },
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut output = Vec::new();
    let mut buf = [0u8; 4096];
    let mut done = false;
    while Instant::now() < deadline {
        if let Ok(n) = pty.read(&mut buf)
            && n > 0
        {
            output.extend_from_slice(&buf[..n]);
            term.feed(&buf[..n]);
        }
        let reply = term.drain_out();
        if !reply.is_empty() {
            pty.write(&reply).unwrap();
        }
        if output.windows(5).any(|w| w == b":DONE") {
            done = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        done,
        "the client never printed :DONE within 10 s; output: {}",
        output.escape_ascii()
    );
    assert!(
        output.windows(5).any(|w| w == b"\x1b[>0q"),
        "the XTVERSION query did not reach the terminal; output: {}",
        output.escape_ascii()
    );
    let text = String::from_utf8_lossy(&output);
    let hex = text
        .split_once("HEX:")
        .and_then(|(_, rest)| rest.split_once(":DONE"))
        .map(|(hex, _)| hex)
        .unwrap_or_else(|| panic!("no HEX:...:DONE in the output: {}", output.escape_ascii()));
    assert_eq!(
        hex,
        "1b503e7c6e6f7269626120392e382e371b5c",
        "output: {}",
        output.escape_ascii()
    );
}
