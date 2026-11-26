#![cfg(target_os = "windows")]

//! RIS (`ESC c`) through a real ConPTY (issue #5; bundled host since v0.5.23, issue #124).
//!
//! `reset` / `tput reset` send RIS. This pins that the bundled console host forwards the
//! client's `ESC c` to the terminal unchanged, and that a `Terminal` fed the captured bytes then
//! shows only what was written after it, with the mouse mode a client left on switched off.
//! The host also re-asks for focus reports right after forwarding RIS (`ESC[?1004h`), so the
//! reset terminal ends with focus reporting on (measured 2026-11-27, #5); a host that stops
//! doing so is a behaviour change worth noticing, which is why that assertion stays.

use noriba_pty::{NativePty, Pty, PtySpec};
use noriba_terminal::{MouseTrackingMode, Terminal};
use std::time::{Duration, Instant};

const COLS: u16 = 80;
const ROWS: u16 = 24;

/// Writes text with a mouse mode and a colour on, waits so ConPTY flushes, then RIS and more text.
/// No double quotes: the script travels as a single command-line argument.
const SCRIPT: &str = concat!(
    "$e=[char]27;",
    "[Console]::Out.Write('BEFORE'+$e+'[?1000h'+$e+'[31m'+'RED');",
    "[Console]::Out.Flush();Start-Sleep -Milliseconds 700;",
    "[Console]::Out.Write($e+'c'+'AFTER');",
    "[Console]::Out.Flush();Start-Sleep -Milliseconds 1500",
);

fn capture() -> Vec<u8> {
    let spec = PtySpec {
        exe: "powershell.exe".into(),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-Command".into(),
            SCRIPT.into(),
        ],
        cols: COLS,
        rows: ROWS,
        cwd: None,
        env: Vec::new(),
    };
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(spec).expect("spawn powershell");
    let mut bytes = Vec::new();
    let mut buf = [0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut dead_since: Option<Instant> = None;
    while Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(0) => std::thread::sleep(Duration::from_millis(20)),
            Ok(n) => bytes.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
        if !pty.is_alive() {
            // Keep reading briefly after the exit to drain what ConPTY still holds.
            let since = *dead_since.get_or_insert_with(Instant::now);
            if since.elapsed() > Duration::from_millis(500) {
                break;
            }
        }
    }
    bytes
}

/// Position of the last `ESC c` in `bytes`, asserting that `BEFORE` and `RED` were emitted ahead of
/// it. Without that, the "they are gone" assertions could pass vacuously (a host that coalesced the
/// first write into the reset would make the test prove nothing).
fn last_ris_after_the_premise(bytes: &[u8]) -> usize {
    let ris = bytes
        .windows(2)
        .rposition(|w| w == b"\x1bc")
        .unwrap_or_else(|| panic!("no RIS in the bytes: {}", bytes.escape_ascii()));
    let before = &bytes[..ris];
    for needle in [&b"BEFORE"[..], &b"RED"[..]] {
        assert!(
            before.windows(needle.len()).any(|w| w == needle),
            "the test's premise changed: {} did not arrive before the last RIS: {}",
            needle.escape_ascii(),
            bytes.escape_ascii()
        );
    }
    ris
}

#[test]
fn ris_from_a_client_reaches_the_terminal_and_resets_it() {
    let bytes = capture();
    last_ris_after_the_premise(&bytes);
    let mut term = Terminal::new(COLS, ROWS);
    term.feed(&bytes);
    let screen: String = term
        .live_rows()
        .map(|r| r.cells.iter().map(|c| c.ch).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(screen.contains("AFTER"), "{screen:?}");
    assert!(
        !screen.contains("BEFORE") && !screen.contains("RED"),
        "{screen:?}"
    );
    assert_eq!(term.mouse_tracking(), MouseTrackingMode::Off);
    // The host asks for focus reports again right after the reset.
    assert!(
        term.focus_reporting(),
        "focus reporting is off after RIS; bytes: {}",
        bytes.escape_ascii()
    );
}
