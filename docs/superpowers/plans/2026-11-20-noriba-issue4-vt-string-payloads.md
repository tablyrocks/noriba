# DCS / SOS / PM / APC String Consumption Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the VT parser swallow 7-bit DCS / SOS / PM / APC strings up to ST so their payload (e.g. Claude Code's Kitty graphics query `Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA`) is never printed.

**Architecture:** Add two parser states (`IgnoreString`, `IgnoreStringEsc`) to `crates/noriba-terminal/src/parser.rs`, entered from `escape()` on `P` / `X` / `^` / `_`. They buffer nothing and emit no event; ST ends the string, CAN / SUB abort it, and any other ESC ends it and re-dispatches the byte through `escape()`. BEL does not terminate. `ParserEvent` and `Terminal` are unchanged.

**Tech Stack:** Rust 1.98.1, `noriba-terminal` (pure Rust), `tracing`.

**Spec:** [`docs/superpowers/specs/2026-11-20-noriba-issue4-vt-string-payloads-design.md`](../specs/2026-11-20-noriba-issue4-vt-string-payloads-design.md)

**Security Review:** Required (Areas: VT parser on untrusted PTY output). Audit criteria carried from spec §4:
1. No allocation proportional to string length (no buffer; only a kind byte and a saturating `usize` counter).
2. String content never reaches the screen, cursor, bell count, title, notifications, OSC 7501 / OSC 133 state or PTY replies.
3. A string cannot hide output forever: ST, CAN / SUB and any non-ST ESC end it.
4. OSC cap (`OSC_BUFFER_CAP`) and CSI / OSC / ESC parse results are unchanged (existing parser tests stay green unmodified).

**Issue:** #4 — branch `feature/issue-4-vt-string-payloads` (board: In Progress).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending in `(#4)`, English comments. Preserve all existing comments and doc comments.
- Source file size limit: ~1,000 lines (#77). `parser.rs` is 615 lines; expected ~800 after this plan.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` clean.
- Do not change OSC states, `ParserEvent`, `Terminal::feed`, or `terminal/vt/esc.rs`.
- Hermetic tests only (no PTY, no real shell).

---

## Phase 1: Parser

### Task 1: Ignored string states in the VT parser

**Files:**
- Modify: `crates/noriba-terminal/src/parser.rs` (states, fields, `escape()`, `advance()`, two new handlers, unit tests in `mod tests`)

**Interfaces:**
- Produces: private `State::IgnoreString`, `State::IgnoreStringEsc`; private fields `string_kind: u8`, `string_len: usize` on `Parser`. Public API (`Parser::new`, `advance`, `is_ground`, `ParserEvent`) unchanged.

- [x] **Step 1: Write failing unit tests**

Append to `mod tests` in `parser.rs` (after `osc_longer_than_the_cap_is_dropped_and_parsing_recovers`):

```rust
    /// Claude Code's Kitty graphics support query, sent at start-up (#4).
    const KITTY_QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

    #[test]
    fn apc_kitty_graphics_query_is_consumed_without_events() {
        let mut bytes = KITTY_QUERY.to_vec();
        bytes.push(b'X');
        assert_eq!(events(&bytes), vec![ParserEvent::Print(b'X')]);
    }

    #[test]
    fn dcs_sos_pm_payloads_are_consumed_up_to_st() {
        for intro in [b'P', b'X', b'^'] {
            let mut bytes = vec![0x1b, intro];
            bytes.extend_from_slice(b"+q544e\x1b\\X");
            assert_eq!(
                events(&bytes),
                vec![ParserEvent::Print(b'X')],
                "ESC {:?}",
                intro as char
            );
        }
    }

    #[test]
    fn controls_and_high_bytes_inside_a_string_are_dropped() {
        // BEL does not end the string; 0x9c (8-bit ST) is not interpreted.
        let evs = events(b"\x1b_a\x07\r\n\x08\x7f\xc3\xa9\x9cb\x1b\\X");
        assert_eq!(evs, vec![ParserEvent::Print(b'X')]);
    }

    #[test]
    fn can_and_sub_abort_an_ignored_string() {
        assert_eq!(
            events(b"\x1bPabc\x18X"),
            vec![ParserEvent::Print(b'X')]
        );
        assert_eq!(
            events(b"\x1b_abc\x1aY"),
            vec![ParserEvent::Print(b'Y')]
        );
    }

    #[test]
    fn esc_other_than_st_ends_the_string_and_starts_a_new_sequence() {
        assert_eq!(
            events(b"\x1b_Gabc\x1b[31mX"),
            vec![
                ParserEvent::Csi {
                    params: vec![31],
                    intermediates: vec![],
                    final_byte: b'm'
                },
                ParserEvent::Print(b'X'),
            ]
        );
        assert_eq!(
            events(b"\x1bPq\x1b]0;t\x07"),
            vec![ParserEvent::Osc {
                params: vec![b"0".to_vec(), b"t".to_vec()]
            }]
        );
    }

    #[test]
    fn double_esc_inside_a_string_restarts_the_escape() {
        // The second ESC restarts the escape; `\` then ends a plain ESC sequence.
        assert_eq!(
            events(b"\x1b_a\x1b\x1b\\X"),
            vec![
                ParserEvent::Esc {
                    intermediates: vec![],
                    final_byte: b'\\'
                },
                ParserEvent::Print(b'X'),
            ]
        );
    }

    #[test]
    fn string_introducer_after_an_intermediate_stays_an_esc_final() {
        assert_eq!(
            events(b"\x1b(_X"),
            vec![
                ParserEvent::Esc {
                    intermediates: vec![b'('],
                    final_byte: b'_'
                },
                ParserEvent::Print(b'X'),
            ]
        );
    }

    #[test]
    fn is_ground_is_false_inside_an_ignored_string() {
        let mut p = Parser::new();
        for &b in &KITTY_QUERY[..KITTY_QUERY.len() - 1] {
            p.advance(b);
            assert!(!p.is_ground());
        }
        p.advance(b'\\');
        assert!(p.is_ground());
    }

    #[test]
    fn large_ignored_string_is_consumed_and_parsing_recovers() {
        let mut bytes = b"\x1b_Ga=T,f=100;".to_vec();
        bytes.extend(std::iter::repeat_n(b'A', 3 * OSC_BUFFER_CAP));
        bytes.extend_from_slice(b"\x1b\\X");
        assert_eq!(events(&bytes), vec![ParserEvent::Print(b'X')]);
    }
```

- [x] **Step 2: Run tests to verify failure**

Run: `cargo test -p noriba-terminal --lib parser::tests`
Expected: FAIL in `apc_kitty_graphics_query_is_consumed_without_events`, `dcs_sos_pm_payloads_are_consumed_up_to_st`, `controls_and_high_bytes_inside_a_string_are_dropped`, `can_and_sub_abort_an_ignored_string`, `esc_other_than_st_ends_the_string_and_starts_a_new_sequence`, `double_esc_inside_a_string_restarts_the_escape`, `is_ground_is_false_inside_an_ignored_string`, `large_ignored_string_is_consumed_and_parsing_recovers` (payload bytes come out as `Print`). `string_introducer_after_an_intermediate_stays_an_esc_final` passes already (guard). All pre-existing parser tests pass.

- [x] **Step 3: Implement**

In `parser.rs`:

1. Add to `enum State` after `OscStringEsc`:
```rust
    /// Body of a DCS / SOS / PM / APC string (`ESC P` / `X` / `^` / `_`):
    /// every byte is dropped until ST; nothing is buffered (#4).
    IgnoreString,
    /// Saw ESC inside an ignored string; `\` completes ST, any other byte
    /// ends the string and starts a new escape sequence.
    IgnoreStringEsc,
```
2. Add fields to `struct Parser` (and initialise in `new()` as `string_kind: 0, string_len: 0`):
```rust
    /// Introducer of the ignored string (`P`, `X`, `^` or `_`), for logs only.
    string_kind: u8,
    /// Bytes dropped from the current ignored string, for logs only.
    string_len: usize,
```
3. In `advance()` add arms:
```rust
            State::IgnoreString => self.ignore_string(byte),
            State::IgnoreStringEsc => self.ignore_string_esc(byte),
```
4. In `escape()` add an arm before `_ =>`:
```rust
            b'P' | b'X' | b'^' | b'_' => {
                // DCS / SOS / PM / APC: consumed up to ST, never printed (#4).
                self.state = State::IgnoreString;
                self.string_kind = byte;
                self.string_len = 0;
                None
            }
```
5. Add the handlers after `emit_osc`:
```rust
    /// Drop one byte of a DCS / SOS / PM / APC string. Only ST, CAN / SUB
    /// or another ESC end it; BEL does not (unlike OSC), as in VT500 / xterm.
    fn ignore_string(&mut self, byte: u8) -> Option<ParserEvent> {
        match byte {
            0x1b => {
                self.state = State::IgnoreStringEsc;
                None
            }
            0x18 | 0x1a => {
                self.log_ignored_string("aborted by CAN / SUB");
                self.state = State::Ground;
                None
            }
            _ => {
                self.string_len = self.string_len.saturating_add(1);
                None
            }
        }
    }

    /// ESC inside an ignored string: `\` is ST; anything else ends the
    /// string and is handled as the byte after a fresh ESC.
    fn ignore_string_esc(&mut self, byte: u8) -> Option<ParserEvent> {
        if byte == b'\\' {
            self.log_ignored_string("ended by ST");
            self.state = State::Ground;
            return None;
        }
        self.log_ignored_string("ended by ESC");
        self.state = State::Escape;
        self.escape(byte)
    }

    /// Trace an ignored string's kind and length; the payload is never logged.
    fn log_ignored_string(&self, how: &'static str) {
        tracing::trace!(
            kind = format_args!("{:?}", self.string_kind as char),
            len = self.string_len,
            "ignored string {how}"
        );
    }
```

- [x] **Step 4: Run tests and cross-target checks**

Run: `cargo test -p noriba-terminal --lib parser::tests` → all PASS (new and existing).
Run: `cargo test -p noriba-terminal` → all PASS.
Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac` → clean, zero warnings.
Run: `wc -l crates/noriba-terminal/src/parser.rs` → under 1,000.

- [x] **Step 5: Commit, push and create Draft PR**

```bash
git add crates/noriba-terminal/src/parser.rs
git commit -m "fix(terminal): consume DCS / SOS / PM / APC strings up to ST instead of printing them (#4)"
git fetch origin && git push -u origin feature/issue-4-vt-string-payloads
gh pr create --draft --title "Terminal: consume DCS / SOS / PM / APC strings instead of printing them" --body-file <scratchpad>/pr-body.md
```
PR body (English) starts with `Closes #4.`, then a short summary (Claude Code's Kitty graphics query no longer leaves `Gi=31,...;AAAA` in the input; ST / CAN / SUB / other ESC end the string, BEL does not; nothing is buffered), links to the spec and plan, and a task checklist (Task 1–3).

---

## Phase 2: Terminal-level guards, rules and QA

### Task 2: Terminal integration tests

**Files:**
- Create: `crates/noriba-terminal/tests/vt_string_payloads.rs`

**Interfaces:**
- Consumes: Task 1 parser behaviour; public `Terminal::{new, process, cell, cols, cursor, drain_out, take_bell_events}`, `Cursor`.

- [x] **Step 1: Write the integration tests**

```rust
//! DCS / SOS / PM / APC strings are consumed by the VT parser and never
//! reach the screen (#4). Claude Code sends a Kitty graphics support query
//! (APC) at start-up whose payload used to be printed into its input area.
use noriba_terminal::{Cursor, Terminal};

const CLAUDE_CODE_KITTY_QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

/// Text of live-viewport row `row`, trailing blanks trimmed.
fn row_text(t: &Terminal, row: u16) -> String {
    let s: String = (0..t.cols()).map(|c| t.cell(c, row).ch).collect();
    s.trim_end().to_string()
}

#[test]
fn claude_code_kitty_graphics_query_leaves_no_text() {
    let mut t = Terminal::new(80, 24);
    t.process(CLAUDE_CODE_KITTY_QUERY);
    assert_eq!(row_text(&t, 0), "");
    assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
    assert!(t.drain_out().is_empty(), "no reply to the query");
}

#[test]
fn query_split_across_reads_leaves_no_text() {
    for split in 1..CLAUDE_CODE_KITTY_QUERY.len() {
        let mut t = Terminal::new(80, 24);
        let (a, b) = CLAUDE_CODE_KITTY_QUERY.split_at(split);
        t.process(a);
        t.process(b);
        assert_eq!(row_text(&t, 0), "", "split at {split}");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 0 }, "split at {split}");
    }
}

#[test]
fn bel_inside_a_dcs_string_does_not_ring() {
    let mut t = Terminal::new(80, 24);
    t.process(b"\x1bPq\x07\x07\x1b\\");
    assert_eq!(t.take_bell_events(), 0);
    t.process(b"\x07");
    assert_eq!(t.take_bell_events(), 1, "a plain BEL still rings");
}

#[test]
fn text_around_a_string_is_printed() {
    let mut t = Terminal::new(80, 24);
    t.process(b"ab\x1b_Gx\x1b\\cd");
    assert_eq!(row_text(&t, 0), "abcd");
    assert_eq!(t.cursor(), Cursor { col: 4, row: 0 });
}
```

- [x] **Step 2: Verify the tests bite**

Temporarily restore the pre-fix parser and confirm the new tests fail, then restore the fix:
```bash
git show main:crates/noriba-terminal/src/parser.rs > crates/noriba-terminal/src/parser.rs
cargo test -p noriba-terminal --test vt_string_payloads   # expect FAIL in all four tests
git checkout -- crates/noriba-terminal/src/parser.rs
```
Confirm `git status --short` shows only the new test file afterwards.

- [x] **Step 3: Run tests**

Run: `cargo test -p noriba-terminal --test vt_string_payloads` → 4 PASS.
Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac` → clean.

- [x] **Step 4: Commit, push and post review comment**

```bash
git add crates/noriba-terminal/tests/vt_string_payloads.rs
git commit -m "test(terminal): guard Claude Code's Kitty graphics query and other string payloads at the Terminal level (#4)"
git fetch origin && git push origin feature/issue-4-vt-string-payloads
gh pr comment <PR> --body-file <scratchpad>/task2-review.md
```

### Task 3: Invariant rule and QA manifest

**Files:**
- Modify: `.agents/rules/invariants.md` (section "1. Terminal / VT")
- Modify: `docs/qa/terminal-vt.toml` (append `VT-026`)

**Interfaces:**
- Consumes: test names from Tasks 1–2.

- [x] **Step 1: Add the invariant**

Append to the bullet list of `## 1. Terminal / VT (`noriba-terminal`)` in `.agents/rules/invariants.md`, after the "WCAG Contrast & Selection Colors" bullet:

```markdown
- **String Sequences (DCS / SOS / PM / APC)**: `ESC P` / `ESC X` / `ESC ^` / `ESC _` strings are consumed by the parser up to ST without buffering, printing or emitting events (#4). Only ST, CAN / SUB, or another ESC (which then starts a new sequence) end them; BEL does not. Replies to DCS / APC queries need a new Issue.
```

- [x] **Step 2: Add the QA item**

Append to `docs/qa/terminal-vt.toml`:

```toml
[[item]]
id = "VT-026"
title = "DCS / SOS / PM / APC strings (e.g. Claude Code's Kitty graphics query at start-up) are consumed up to ST without printing, ringing the bell or moving the cursor, even when split across reads; CAN / SUB and any other ESC end them, BEL does not"
introduced = "v0.8.1"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-terminal[test:vt_string_payloads]::claude_code_kitty_graphics_query_leaves_no_text",
  "noriba-terminal[test:vt_string_payloads]::query_split_across_reads_leaves_no_text",
  "noriba-terminal[test:vt_string_payloads]::bel_inside_a_dcs_string_does_not_ring",
  "noriba-terminal[test:vt_string_payloads]::text_around_a_string_is_printed",
  "noriba-terminal[lib]::parser::tests::dcs_sos_pm_payloads_are_consumed_up_to_st",
  "noriba-terminal[lib]::parser::tests::controls_and_high_bytes_inside_a_string_are_dropped",
  "noriba-terminal[lib]::parser::tests::can_and_sub_abort_an_ignored_string",
  "noriba-terminal[lib]::parser::tests::esc_other_than_st_ends_the_string_and_starts_a_new_sequence",
  "noriba-terminal[lib]::parser::tests::large_ignored_string_is_consumed_and_parsing_recovers",
]
```

- [x] **Step 3: Validate**

Run: `cargo xtask qa lint` → no errors (every test reference resolves).
Run: `cargo test --workspace` → no failures (aggregate `test result:` lines).

- [x] **Step 4: Commit, push and post review comment**

```bash
git add .agents/rules/invariants.md docs/qa/terminal-vt.toml
git commit -m "docs: record the string sequence invariant and QA item VT-026 (#4)"
git fetch origin && git push origin feature/issue-4-vt-string-payloads
gh pr comment <PR> --body-file <scratchpad>/task3-review.md
```

---

## Review Focus (Whole-Branch Review)

- Security audit criteria 1–4 above (no buffer, no side effects, strings always end, OSC / CSI / ESC unchanged).
- `ignore_string_esc` re-dispatch: `self.escape(byte)` must handle every byte (`[`, `]`, another string introducer, ESC, CAN / SUB, C0, non-ASCII) exactly as a byte following a fresh ESC.
- `Terminal::feed` fast path relies on `is_ground()` being false inside strings (test `is_ground_is_false_inside_an_ignored_string`).
- Cross-file ripple: `grep -rn "State::" crates/noriba-terminal/src/parser.rs` for exhaustive matches; no other crate parses VT (`Parser::new()` is only called from `Terminal::new`); existing integration tests (`vt_golden`, `vt_osc`, `vt_osc_7501`, `csi_xtversion`) stay green unmodified.
- Out of scope per spec: replies, 8-bit C1, OSC behaviour, `vte`, DA1.
