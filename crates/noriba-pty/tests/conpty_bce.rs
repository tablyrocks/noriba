#![cfg(target_os = "windows")]

//! BCE through a real ConPTY (v0.5.12, issue #6; bundled host since v0.5.23, issue #124).
//!
//! The inbox conhost rewrote a run of trailing coloured spaces into `ESC[K` (measured 2026-10-19)
//! and relied on the terminal filling the rest of the line with the current background; a
//! terminal without BCE showed the default background there, which is how Claude Code's diff
//! rows lost their colour. The bundled console host passes the coloured spaces through unchanged
//! (measured 2026-10-26); this test pins that, and that every painted cell keeps its background
//! either way (BCE itself is proven by the terminal's own `bce` tests).

use noriba_pty::{NativePty, Pty, PtySpec};
use noriba_terminal::{Color, Terminal};
use std::time::{Duration, Instant};

const COLS: u16 = 130;
const ROWS: u16 = 35;
const PAINTED_ROWS: u16 = 33;

/// Paints coloured spaces only (no erase sequences): every third row is a diff-like row (text
/// plus trailing spaces in one background), the others are 8-cell blocks of changing backgrounds.
/// Written in one go, then the process waits so ConPTY flushes before the child exits.
/// No double quotes: the script travels as a single command-line argument.
const SCRIPT: &str = concat!(
    "$e=[char]27;$cols=130;$sb=New-Object Text.StringBuilder;",
    "for($y=0;$y -lt 33;$y++){",
    "if($y%3 -eq 2){",
    "$bg=if($y%2 -eq 0){'48;2;40;90;40'}else{'48;2;100;30;30'};",
    "$text=''+$y+' diff line text';",
    "[void]$sb.Append($e+'['+$bg+'m'+$text+(' '*($cols-$text.Length))+$e+'[0m')",
    "}else{",
    "for($x=0;$x -lt $cols;$x++){",
    "$blk=[int][math]::Floor($x/8);$r=($blk*15)%256;$g=($y*7)%256;",
    "[void]$sb.Append($e+'[48;2;'+$r+';'+$g+';128m ')",
    "};",
    "[void]$sb.Append($e+'[0m')",
    "};",
    "if($y -lt 32){[void]$sb.Append([string][char]13+[char]10)}",
    "};",
    "[Console]::Out.Write($sb.ToString());[Console]::Out.Flush();",
    "Start-Sleep -Milliseconds 1500",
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

/// True when an `ESC[K` follows a truecolor background SGR (`ESC[48;2;`) with no reset
/// (`ESC[0m`, `ESC[m` or `ESC[49m`) in between, i.e. an EL that relies on the current background.
fn has_el_after_coloured_bg(bytes: &[u8]) -> bool {
    const BG: &[u8] = b"\x1b[48;2;";
    const EL: &[u8] = b"\x1b[K";
    const RESETS: [&[u8]; 3] = [b"\x1b[0m", b"\x1b[m", b"\x1b[49m"];
    let find = |needle: &[u8], from: usize| {
        bytes[from..]
            .windows(needle.len())
            .position(|w| w == needle)
            .map(|p| p + from)
    };
    let mut from = 0;
    while let Some(bg) = find(BG, from) {
        let start = bg + BG.len();
        let Some(el) = find(EL, start) else {
            return false;
        };
        let reset = RESETS
            .iter()
            .any(|r| bytes[start..el].windows(r.len()).any(|w| w == *r));
        if !reset {
            return true;
        }
        from = start;
    }
    false
}

#[test]
fn the_bundled_host_passes_coloured_spaces_through_and_bce_keeps_their_background() {
    let bytes = capture();
    assert!(
        !bytes.is_empty(),
        "nothing was captured from ConPTY (spawn failure or timeout)"
    );
    // The bundled host does not rewrite (measured 2026-10-26); a host that rewrites again is a
    // behaviour change worth noticing, so this guard fails rather than the BCE assertion.
    assert!(
        !has_el_after_coloured_bg(&bytes),
        "the console host rewrote trailing coloured spaces into EL; the test's premise changed"
    );
    let mut t = Terminal::new(COLS, ROWS);
    t.feed(&bytes);
    let default_cells: Vec<(u16, u16)> = (0..PAINTED_ROWS)
        .flat_map(|row| (0..COLS).map(move |col| (col, row)))
        .filter(|&(col, row)| t.cell(col, row).bg == Color::Default)
        .collect();
    assert!(
        default_cells.is_empty(),
        "{} painted cells have the default background, first: {:?}",
        default_cells.len(),
        &default_cells[..default_cells.len().min(8)]
    );
}
