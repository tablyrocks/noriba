//! RIS (`ESC c`) through a real unix PTY (issue #5).
//!
//! `reset` / `tput reset` end in RIS. These pin that RIS written by a client on a real PTY
//! reaches a `Terminal` and resets it (screen, colour, mouse and paste modes), and that the
//! command Issue #5 names, `tput reset` with the system's own terminfo, clears a leftover mouse
//! mode and the screen. The `tput` test asserts on terminal state only: the extra tab-stop and
//! DECSTR sequences it emits differ between ncurses versions.
//!
//! Compiled for macOS by `cargo check-mac`; executed on a Mac by the release owner.
#![cfg(unix)]

use std::time::{Duration, Instant};

use noriba_pty::{NativePty, Pty, PtyError, PtySpec};
use noriba_terminal::{Color, MouseTrackingMode, Terminal};

const COLS: u16 = 80;
const ROWS: u16 = 24;

/// Read everything `pty` prints until its child exits (or 10 s pass),
/// then drain whatever arrived between the last read and the exit flip.
fn collect_until_exit(pty: &mut NativePty) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while pty.is_alive() && Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    loop {
        match pty.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
    }
    assert!(!pty.is_alive(), "child should have exited within 10s");
    out
}

/// Runs `script` under `/bin/sh -c`, feeds everything it printed to a fresh terminal and returns
/// the raw bytes, the terminal and the joined live rows.
fn run(script: &str, env: Vec<(String, String)>) -> (Vec<u8>, Terminal, String) {
    let spec = PtySpec {
        exe: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
        cols: COLS,
        rows: ROWS,
        cwd: None,
        env,
    };
    let mut pty = NativePty::spawn(spec).expect("spawn /bin/sh");
    let bytes = collect_until_exit(&mut pty);
    let mut term = Terminal::new(COLS, ROWS);
    term.feed(&bytes);
    let screen: String = term
        .live_rows()
        .map(|r| r.cells.iter().map(|c| c.ch).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    (bytes, term, screen)
}

#[test]
fn ris_from_a_client_reaches_the_terminal_and_resets_it() {
    let (bytes, term, screen) = run(
        r"printf 'BEFORE\033[?1000h\033[?2004h\033[31mRED'; sleep 0.3; printf '\033cAFTER'",
        Vec::new(),
    );
    assert!(
        bytes.windows(2).any(|w| w == b"\x1bc"),
        "RIS did not reach the terminal: {}",
        bytes.escape_ascii()
    );
    assert!(screen.contains("AFTER"), "{screen:?}");
    assert!(
        !screen.contains("BEFORE") && !screen.contains("RED"),
        "{screen:?}"
    );
    assert_eq!(term.mouse_tracking(), MouseTrackingMode::Off);
    assert!(!term.bracketed_paste_active());
    let a = term.cell(0, 0);
    assert_eq!(a.ch, 'A', "bytes: {}", bytes.escape_ascii());
    assert_eq!(a.fg, Color::Default);
}

#[test]
fn tput_reset_clears_a_leftover_mouse_mode_and_the_screen() {
    let (bytes, term, screen) = run(
        r"printf 'BEFORE\033[?1000h\033[31mRED'; sleep 0.3; tput reset; printf 'AFTER'",
        vec![("TERM".into(), "xterm-256color".into())],
    );
    assert!(
        screen.contains("AFTER"),
        "{screen:?}; bytes: {}",
        bytes.escape_ascii()
    );
    assert!(
        !screen.contains("BEFORE") && !screen.contains("RED"),
        "{screen:?}; bytes: {}",
        bytes.escape_ascii()
    );
    assert_eq!(
        term.mouse_tracking(),
        MouseTrackingMode::Off,
        "bytes: {}",
        bytes.escape_ascii()
    );
}
