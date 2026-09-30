//! v0.4.14: random sequences of VT input, resizes, and selection moves must
//! never panic or break the buffer invariants. Deterministic (fixed seeds,
//! hand-rolled xorshift) so a failure reproduces from its seed + step.
use super::super::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const PIECES: &[&str] = &[
    "a",
    "Z",
    "0123456789",
    "あ",
    "漢字",
    "👨\u{200D}👩",
    "é",
    "\r",
    "\n",
    "\x08",
    "\t",
    "\x0b",
    "\x0c",
    "\x1b7",
    "\x1b8",
    "\x1bD",
    "\x1bM",
    "\x1bE",
    "\x1b(0q\x1b(B",
    "\x1b[?6h",
    "\x1b[?6l",
    "\x1b[?7h",
    "\x1b[?7l",
    "\x1b[?1049h",
    "\x1b[?1049l",
    "\x1b[r",
    "\x1b[m",
    "\x1b[1;31m",
];

const FINALS: &[u8] = b"ABCDEFGHJKXdfrLMSTP@bsu`";

fn random_param(rng: &mut XorShift) -> u32 {
    match rng.below(6) {
        0 => 0,
        1 => 65535,
        _ => rng.below(30) as u32,
    }
}

fn step(t: &mut Terminal, rng: &mut XorShift) -> String {
    match rng.below(10) {
        0..=3 => {
            let p = PIECES[rng.below(PIECES.len() as u64) as usize];
            t.feed(p.as_bytes());
            format!("feed {p:?}")
        }
        4..=6 => {
            let f = FINALS[rng.below(FINALS.len() as u64) as usize] as char;
            let seq = match rng.below(3) {
                0 => format!("\x1b[{f}"),
                1 => format!("\x1b[{}{f}", random_param(rng)),
                _ => format!("\x1b[{};{}{f}", random_param(rng), random_param(rng)),
            };
            t.feed(seq.as_bytes());
            format!("feed {seq:?}")
        }
        7 => {
            let cols = 1 + rng.below(12) as u16;
            let rows = 1 + rng.below(8) as u16;
            t.resize(cols, rows);
            format!("resize {cols}x{rows}")
        }
        8 => {
            let row = rng.below(t.viewport_rows() as u64 + 2) as u16;
            let col = rng.below(t.cols() as u64 + 2) as u16;
            if rng.below(2) == 0 {
                t.begin_selection(row, col, SelectionMode::Character);
                format!("begin_selection {row} {col}")
            } else {
                t.update_selection(row, col);
                format!("update_selection {row} {col}")
            }
        }
        _ => {
            let delta = rng.below(7) as i32 - 3;
            t.scroll_by(delta);
            format!("scroll_by {delta}")
        }
    }
}

fn check(t: &Terminal, ctx: &str) {
    let s = t.active_screen();
    let cols = t.cols();
    let rows = t.viewport_rows() as usize;
    let live_top = t.live_top();
    assert!(
        s.cursor_col < cols,
        "{ctx}: cursor_col {} >= cols {cols}",
        s.cursor_col
    );
    assert!(
        s.cursor_row >= live_top && s.cursor_row < live_top + rows,
        "{ctx}: cursor_row {} outside live screen {live_top}..{}",
        s.cursor_row,
        live_top + rows
    );
    assert!(
        s.buffer.len() >= rows,
        "{ctx}: buffer shorter than the screen"
    );
    assert!(
        s.scroll_top <= s.scroll_bottom && (s.scroll_bottom as usize) < rows,
        "{ctx}: bad region {}..={} for {rows} rows",
        s.scroll_top,
        s.scroll_bottom
    );
    assert!(
        s.buffer.iter().all(|r| r.cells.len() == cols as usize),
        "{ctx}: a row does not have {cols} cells"
    );
    if let Some(sel) = t.selection() {
        assert!(
            sel.anchor.row < s.buffer.len() && sel.active.row < s.buffer.len(),
            "{ctx}: selection row past the buffer"
        );
    }
}

#[test]
fn random_input_never_breaks_terminal_invariants() {
    for seed in 1..=24u64 {
        let mut t = Terminal::with_defaults(
            10,
            6,
            TerminalDefaults {
                scrollback_lines: 40,
                ..TerminalDefaults::default()
            },
        );
        let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut history: Vec<String> = Vec::new();
        for n in 0..2_000 {
            let outcome = catch_unwind(AssertUnwindSafe(|| step(&mut t, &mut rng)));
            match outcome {
                Ok(action) => history.push(action),
                Err(_) => panic!(
                    "seed {seed} step {n}: panicked; last actions: {:?}",
                    &history[history.len().saturating_sub(8)..]
                ),
            }
            let ctx = format!(
                "seed {seed} step {n} after {:?}",
                &history[history.len().saturating_sub(8)..]
            );
            check(&t, &ctx);
        }
    }
}
