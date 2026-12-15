# noriba-cli terminal peek Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `noriba-cli terminal peek <TID> [--lines <N>]` prints the live screen of another local terminal of the caller's project as plain text, and `terminal open --no-screen` without `--role` becomes a usage error.

**Architecture:** `noriba-terminal` gets a pure `Terminal::live_text_tail` (new file `terminal/peek.rs`) on top of `live_rows()` and `ops::extract_row_slice`. `noriba-viewer::protocol::IpcRequest` gains `TerminalPeek` at the end (ADR 0025). `noriba-gui` answers it in a new `app/terminal_peek.rs` with a `&self` handler that scopes to the caller's project (`tid_and_project_of` + `resolve_target_terminal`), refuses a no-screen join, and strips control and hidden format characters (`noriba_viewer::link::is_hidden_format_char`). The CLI parses the command from the shared table (#221) and prints `data` as is.

**Tech Stack:** Rust 1.98.1; crates `noriba-terminal`, `noriba-viewer`, `noriba-gui` (lib + `noriba-cli` bin).

**Spec:** [`docs/superpowers/specs/2026-12-15-noriba-issue383-terminal-peek-design.md`](../specs/2026-12-15-noriba-issue383-terminal-peek-design.md)

**Issue:** #383 — branch `feature/issue-383-terminal-peek`

**Security Review:** Required (Areas: local IPC (Named Pipe / UDS), reading terminal screen content, the `--no-screen` promise). Audit criteria (spec §4), checked at Gate 2:
1. `TerminalPeek` is handled only on the local IPC path (`serve_pending_request` → `dispatch_ipc_request` / `answer_ipc_request`); no messaging / mirror code reaches it.
2. Another project's terminal, a remote ID and an unknown ID get the identical string `terminal not found: <TID>`.
3. The no-screen check reads both the host join table and the saved join (`TerminalSpec.messaging`); `terminal open --no-screen` without `--role` is a usage error.
4. No path logs the screen text.
5. The output holds no C0 / DEL / C1 / `is_hidden_format_char` character.
6. `answer_terminal_peek` calls nothing that changes App state.

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending with `(#383)`; English comments.
- Source file size limit: ~1,000 lines (#77). `app/lifecycle/test_support.rs` is at 960: add nothing there (tests in `app/tests/` reach `app.sessions` directly as a child module of `app`).
- Both `cargo check-win` and `cargo check-mac` pass with zero warnings; `cargo fmt --all --check` is clean.
- Hermetic tests: `App::new_test_app()` / `App::create_test()` with `FakePty`; no real profile, no network.
- Never log screen text.
- Worktrees (if any) use their own `CARGO_TARGET_DIR`.

---

## Phase 1: Core

### Task 1: `Terminal::live_text_tail` in noriba-terminal

**Files:**
- Create: `crates/noriba-terminal/src/terminal/peek.rs`
- Modify: `crates/noriba-terminal/src/terminal/mod.rs` (add `mod peek; // #383` next to the other `mod` lines)
- Create: `crates/noriba-terminal/src/terminal/tests/peek.rs`
- Modify: `crates/noriba-terminal/src/terminal/tests/mod.rs` (add `mod peek; // #383` in alphabetical order)

**Interfaces:**
- Produces: `pub fn live_text_tail(&self, lines: u16) -> Vec<String>` on `Terminal`.

- [ ] **Step 1: Write failing unit tests** in `terminal/tests/peek.rs`:

```rust
//! #383: `Terminal::live_text_tail`, the live screen as text for `terminal peek`.
use super::super::*;

fn term(cols: u16, rows: u16, bytes: &str) -> Terminal {
    let mut t = Terminal::new(cols, rows);
    t.feed(bytes.as_bytes());
    t
}

#[test]
fn rows_lose_trailing_spaces_but_keep_other_blanks() {
    let t = term(20, 4, "ab   \r\n\u{3000}x\u{3000}");
    assert_eq!(t.live_text_tail(4), vec!["ab", "\u{3000}x\u{3000}"]);
}

#[test]
fn a_wide_glyph_and_a_cluster_print_once() {
    let t = term(20, 4, "こんにちは\r\ne\u{301}!");
    assert_eq!(t.live_text_tail(4), vec!["こんにちは", "e\u{301}!"]);
}

#[test]
fn blank_rows_at_the_bottom_are_dropped_before_counting() {
    let t = term(10, 6, "a\r\n\r\nb\r\n");
    assert_eq!(t.live_text_tail(6), vec!["a", "", "b"]);
    assert_eq!(t.live_text_tail(2), vec!["", "b"]);
    assert_eq!(t.live_text_tail(1), vec!["b"]);
}

#[test]
fn an_empty_screen_gives_nothing() {
    let t = Terminal::new(10, 4);
    assert!(t.live_text_tail(4).is_empty());
}

#[test]
fn more_lines_than_the_screen_gives_the_whole_screen() {
    let t = term(10, 3, "1\r\n2\r\n3");
    assert_eq!(t.live_text_tail(u16::MAX), vec!["1", "2", "3"]);
}

#[test]
fn the_user_scroll_position_does_not_matter() {
    let mut t = Terminal::new(10, 4);
    for i in 0..30 {
        t.feed(format!("line{i}\r\n").as_bytes());
    }
    let live = t.live_text_tail(4);
    t.scroll_by(5);
    assert!(!t.is_live());
    assert_eq!(t.live_text_tail(4), live);
    assert_eq!(live.last().map(String::as_str), Some("line29"));
}

#[test]
fn the_alternate_screen_is_read_while_it_is_on() {
    let mut t = term(10, 4, "main");
    t.feed(b"\x1b[?1049h\x1b[Halt");
    assert_eq!(t.live_text_tail(4), vec!["alt"]);
    t.feed(b"\x1b[?1049l");
    assert_eq!(t.live_text_tail(4), vec!["main"]);
}

#[test]
fn a_soft_wrapped_line_stays_one_string_per_screen_row() {
    let t = term(10, 4, "abcdefghijKLM");
    assert_eq!(t.live_text_tail(4), vec!["abcdefghij", "KLM"]);
}
```

- [ ] **Step 2: Run to verify failure**: `cargo test -p noriba-terminal peek` → compile error (`no method named live_text_tail`).

- [ ] **Step 3: Implement** `terminal/peek.rs`:

```rust
//! #383: the live screen as text, for `noriba-cli terminal peek`.

use super::Terminal;
use super::ops::extract_row_slice;

impl Terminal {
    /// The last `lines` rows of the live screen as text, one String per row,
    /// counted after the blank rows at the bottom are dropped. Reads the live
    /// rows (not the user's scroll position); a wide glyph and a grapheme
    /// cluster print once; trailing spaces are trimmed. Characters are
    /// returned as stored: the caller strips what it must not print.
    pub fn live_text_tail(&self, lines: u16) -> Vec<String> {
        let mut rows: Vec<String> = self
            .live_rows()
            .map(|row| {
                let last = row.cells.len().saturating_sub(1).min(u16::MAX as usize) as u16;
                extract_row_slice(row, 0, last)
                    .trim_end_matches(' ')
                    .to_string()
            })
            .collect();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        let keep = (lines as usize).min(rows.len());
        rows.split_off(rows.len() - keep)
    }
}
```

- [ ] **Step 4: Run** `cargo test -p noriba-terminal peek` (all pass), then `cargo test -p noriba-terminal`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.

- [ ] **Step 5: Commit, push and create the draft PR**
  Commit: `feat(terminal): add Terminal::live_text_tail for terminal peek (#383)`
  Push: `git fetch origin && git push -u origin feature/issue-383-terminal-peek`
  Draft PR: `gh pr create --draft --title "Terminal: noriba-cli terminal peek prints the screen of another terminal in the same project" --body-file -` with a body starting `Closes #383.`, a short summary, the spec / plan links and the Security Review line.

---

### Task 2: `IpcRequest::TerminalPeek` and the GUI answer

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs` (new variant after `ListClear`)
- Modify: `crates/noriba-viewer/src/protocol/tests.rs` (round trip; the exhaustive `effect` match gets `| IpcRequest::TerminalPeek { .. }` under `NoCredential`)
- Create: `crates/noriba-gui/src/app/terminal_peek.rs`
- Modify: `crates/noriba-gui/src/app/mod.rs` (`mod terminal_peek;` after `mod terminal_ops;`)
- Modify: `crates/noriba-gui/src/app/terminal_ipc.rs` (`fn resolve_target_terminal` → `pub(super) fn`)
- Modify: `crates/noriba-gui/src/app/messaging.rs` (`dispatch_ipc_request` routes; `answer_messaging_request` gets an `unreachable!` arm)
- Modify: `crates/noriba-gui/src/app/viewer.rs` (`answer_ipc_request` routes)
- Create: `crates/noriba-gui/src/app/tests/terminal_peek.rs`; Modify: `crates/noriba-gui/src/app/tests/mod.rs` (`mod terminal_peek;`)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs` only if the exhaustive `request` match fails to compile: it does not, since the CLI has no `Cli::TerminalPeek` yet (Task 4).

**Interfaces:**
- Consumes: `Terminal::live_text_tail` (Task 1).
- Produces:

```rust
// noriba-viewer protocol.rs, appended after ListClear (ADR 0025)
/// #383: print the live screen of a terminal of the caller's project.
TerminalPeek {
    terminal: String,
    target_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lines: Option<u16>,
},
```

```rust
// noriba-gui app/terminal_peek.rs
impl App {
    pub(super) fn answer_terminal_peek(&self, terminal: &str, target_id: &str, lines: Option<u16>) -> IpcResponse;
}
pub(super) fn clean_row(row: &str) -> String;
```

- [ ] **Step 1: Write failing tests**
  - `protocol/tests.rs`:

```rust
/// #383: `terminal peek` goes out as op "terminalpeek"; `lines` is left out when absent.
#[test]
fn terminal_peek_round_trips() {
    let req = IpcRequest::TerminalPeek {
        terminal: "t".into(),
        target_id: "abcdef12".into(),
        lines: Some(5),
    };
    let line = encode_request(&req).unwrap();
    assert!(line.contains("\"op\":\"terminalpeek\""), "{line}");
    assert_eq!(decode_request(line.trim_end()).unwrap(), req);
    let bare = IpcRequest::TerminalPeek {
        terminal: "t".into(),
        target_id: "abcdef12".into(),
        lines: None,
    };
    let line = encode_request(&bare).unwrap();
    assert!(!line.contains("lines"), "{line}");
    assert_eq!(decode_request(line.trim_end()).unwrap(), bare);
}
```

  - `app/tests/terminal_peek.rs` (the basic read; refusals come in Task 3):

```rust
//! #383: `terminal peek` reads the live screen of a terminal in the caller's project.
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

use crate::app::App;
use crate::state::ids::TerminalId;

fn peek(app: &mut App, caller: TerminalId, target: &str, lines: Option<u16>) -> IpcResponse {
    app.handle_ipc_request(IpcRequest::TerminalPeek {
        terminal: caller.to_string(),
        target_id: target.into(),
        lines,
    })
}

/// A caller and a target with a fake session each, in the seeded project.
fn two_terminals() -> (App, TerminalId, TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let (caller, _) = app.test_seed_fake_session();
    let (target, _) = app.test_seed_fake_session();
    (app, caller, target)
}

#[test]
fn peek_prints_the_live_screen_of_another_terminal() {
    let (mut app, caller, target) = two_terminals();
    app.test_push_session_bytes(target, b"hello\r\nworld   \r\n");
    let r = peek(&mut app, caller, &target.to_string(), None);
    assert!(r.ok, "{r:?}");
    assert_eq!(r.data.as_deref(), Some("hello\nworld\n"));
}

#[test]
fn peek_takes_an_eight_char_prefix_and_counts_lines_from_the_last_text() {
    let (mut app, caller, target) = two_terminals();
    app.test_push_session_bytes(target, b"a\r\nb\r\nc\r\n");
    let prefix = &target.to_string()[..8];
    let r = peek(&mut app, caller, prefix, Some(2));
    assert_eq!(r.data.as_deref(), Some("b\nc\n"), "{r:?}");
}

#[test]
fn an_empty_screen_answers_ok_with_empty_data() {
    let (mut app, caller, target) = two_terminals();
    let r = peek(&mut app, caller, &target.to_string(), None);
    assert!(r.ok, "{r:?}");
    assert_eq!(r.data.as_deref(), Some(""));
}

#[test]
fn the_caller_may_peek_itself() {
    let (mut app, caller, _) = two_terminals();
    app.test_push_session_bytes(caller, b"me");
    let r = peek(&mut app, caller, &caller.to_string(), None);
    assert_eq!(r.data.as_deref(), Some("me\n"), "{r:?}");
}
```

- [ ] **Step 2: Run to verify failure**: `cargo test -p noriba-viewer terminal_peek` and `cargo test -p noriba-gui --lib terminal_peek` → compile errors (no variant).

- [ ] **Step 3: Implement**
  1. Add the variant to `protocol.rs`; add it to the `effect` match in `protocol/tests.rs` (`NoCredential`). `reply_secs` needs nothing (`_ => REPLY_SECS`).
  2. `terminal_ipc.rs`: `pub(super) fn resolve_target_terminal`.
  3. Create `app/terminal_peek.rs`:

```rust
//! #383: `noriba-cli terminal peek`, the live screen of a terminal in the
//! caller's project, as plain text. Reads only: changes no App state and
//! never logs the screen.

use noriba_viewer::link::is_hidden_format_char;
use noriba_viewer::protocol::IpcResponse;

use super::App;
use super::messaging::tid_and_project_of;
use super::terminal_ipc::resolve_target_terminal;
use crate::state::ids::TerminalId;

impl App {
    /// Answer `TerminalPeek`. A terminal outside the caller's project, a
    /// remote one and an unknown one all get `terminal not found: <TID>`.
    pub(super) fn answer_terminal_peek(
        &self,
        terminal: &str,
        target_id: &str,
        lines: Option<u16>,
    ) -> IpcResponse {
        let Some((_caller, pid)) = tid_and_project_of(terminal, &self.state) else {
            return IpcResponse::err("unknown terminal");
        };
        if lines == Some(0) {
            return IpcResponse::err("invalid line count");
        }
        let Some(project) = self.state.projects.iter().find(|p| p.id == pid) else {
            return IpcResponse::err("project not found");
        };
        let tid = match resolve_target_terminal(target_id, project) {
            Ok(tid) => tid,
            Err(e) => return IpcResponse::err(e),
        };
        if self.state.is_remote(tid) {
            return IpcResponse::err(format!("terminal not found: {target_id}"));
        }
        if self.screen_is_private(tid) {
            return IpcResponse::err(format!("terminal does not share its screen: {target_id}"));
        }
        let Some(session) = self.sessions.get(&tid) else {
            return IpcResponse::err(format!("terminal has no screen: {target_id}"));
        };
        let term = session.terminal();
        let n = lines.unwrap_or(u16::MAX).min(term.viewport_rows());
        let mut out = String::new();
        for row in term.live_text_tail(n) {
            out.push_str(&clean_row(&row));
            out.push('\n');
        }
        IpcResponse::ok_with_data(out)
    }

    /// Whether `tid` joined with `--no-screen`, by the live join table of any
    /// host or by the saved join (a project without a host has only the latter).
    fn screen_is_private(&self, tid: TerminalId) -> bool {
        let joined = self
            .messaging
            .values()
            .any(|host| host.terminals.get(&tid).is_some_and(|i| !i.share_screen));
        let saved = self
            .state
            .find_terminal(tid)
            .and_then(|t| t.messaging.as_ref())
            .is_some_and(|j| !j.share_screen);
        joined || saved
    }
}

/// A row as peek prints it: no control character (C0, DEL, C1: a C1 can
/// reach a cell as UTF-8) and no bidi or invisible format character (#42),
/// then no trailing spaces.
pub(super) fn clean_row(row: &str) -> String {
    let kept: String = row
        .chars()
        .filter(|c| !c.is_control() && !is_hidden_format_char(*c))
        .collect();
    kept.trim_end_matches(' ').to_string()
}
```

  (Adjust the field paths `host.terminals` / `i.share_screen` / `t.messaging` to the actual visibility if needed; `App::join_flags` in `app/deliveries.rs` reads the same table.)

  4. `app/mod.rs`: `mod terminal_peek;` after `mod terminal_ops;`.
  5. `messaging.rs` `dispatch_ipc_request`, next to the `TerminalOpen | TerminalClose` arm:

```rust
IpcRequest::TerminalPeek {
    terminal,
    target_id,
    lines,
} => IpcStep::Reply(self.answer_terminal_peek(&terminal, &target_id, lines)),
```

  6. `viewer.rs` `answer_ipc_request`: the same arm returning `self.answer_terminal_peek(&terminal, &target_id, lines)`.
  7. `messaging.rs` `answer_messaging_request`: `IpcRequest::TerminalPeek { .. } => unreachable!("terminal peek is answered by answer_terminal_peek"),`.

- [ ] **Step 4: Run** `cargo test -p noriba-viewer`, `cargo test -p noriba-gui --lib terminal_peek`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.

- [ ] **Step 5: Commit, push and post the review verdict to the PR**
  Commit: `feat(gui): answer TerminalPeek with the live screen of a terminal in the caller's project (#383)`
  Push: `git fetch origin && git push origin feature/issue-383-terminal-peek`
  Review: `gh pr comment <PR> --body-file -`

---

### Task 3: Scope, no-screen, sanitizing and no-trace tests

**Files:**
- Modify: `crates/noriba-gui/src/app/tests/terminal_peek.rs`
- Modify: `crates/noriba-gui/src/app/terminal_peek.rs` (only if a test exposes a gap)

**Interfaces:**
- Consumes: `answer_terminal_peek`, `clean_row` (Task 2).

- [ ] **Step 1: Add the tests** (most should pass against Task 2's code; any failure is a real gap to fix in Step 3). Helpers: copy `set_passcode` / `join_full` from `app/tests/messaging_hosts.rs` (passcode set with `ProjectPasscode::set_in_store`, join through `IpcRequest::MsgJoin { share_screen, .. }`).

```rust
#[test]
fn another_projects_terminal_and_an_unknown_id_get_the_same_answer() {
    let (mut app, caller, _) = two_terminals();
    let other = app.state_mut().add_project("Other".into());
    app.state_mut().set_active_project(other);
    let (foreign, _) = app.test_seed_fake_session();
    let unknown = TerminalId::new();
    let a = peek(&mut app, caller, &foreign.to_string(), None);
    let b = peek(&mut app, caller, &unknown.to_string(), None);
    assert!(!a.ok && !b.ok);
    assert_eq!(a.error, Some(format!("terminal not found: {foreign}")));
    assert_eq!(b.error, Some(format!("terminal not found: {unknown}")));
}

#[test]
fn a_short_prefix_and_an_unknown_caller_are_refused() { /* "abc" → terminal not found: abc; caller TerminalId::new() → unknown terminal */ }

#[test]
fn an_ambiguous_prefix_is_refused() { /* plant aaaaaaaa-1111-… and aaaaaaaa-2222-… as in terminal_ipc.rs tests → error contains "ambiguous terminal prefix 'aaaaaaaa'" */ }

#[test]
fn a_no_screen_join_is_refused_and_a_shared_join_is_read() {
    // set_passcode on the seeded project; join target with share_screen false → 
    // "terminal does not share its screen: <TID>"; a second target joined with share_screen true → ok.
}

#[test]
fn a_saved_no_screen_join_is_refused_without_a_host() {
    // no passcode (no host); set state.find_terminal_mut(target).messaging =
    // Some(PersistedMessagingJoin { role: "dev".into(), desc: None, auto_enter: true, raw: false, share_screen: false })
    // → refused.
}

#[test]
fn a_dead_terminal_shows_its_last_screen() {
    // push "boom" into target; app.simulate_session_exit(target, Some(1), false); app.render().unwrap();
    // → ok "boom\n" (a failed exit keeps the tab, spec 5.4-6).
}

#[test]
fn control_and_hidden_format_characters_are_not_printed() {
    let (mut app, caller, target) = two_terminals();
    // C1 CSI as UTF-8 (U+009B), a bidi override and a zero-width space.
    app.test_push_session_bytes(target, "a\u{9b}b\u{202e}c\u{200b}d".as_bytes());
    let r = peek(&mut app, caller, &target.to_string(), None);
    assert_eq!(r.data.as_deref(), Some("abcd\n"), "{r:?}");
}

#[test]
fn clean_row_trims_what_stripping_left_at_the_end() {
    assert_eq!(super::super::terminal_peek::clean_row("ab \u{200b} "), "ab");
}

#[test]
fn zero_lines_is_refused() { /* Some(0) → "invalid line count" */ }

#[test]
fn peek_reads_the_live_rows_while_the_user_is_scrolled_back() {
    // push 60 numbered lines; app.sessions.get_mut(&target).unwrap().terminal_mut().scroll_by(10);
    // assert session.is_scrolled(); peek Some(1) → last numbered line.
}

#[test]
fn peek_leaves_no_trace() {
    let (mut app, caller, target) = two_terminals();
    app.test_push_session_bytes(target, b"x");
    app.test_set_waiting(target, Some("Allow?"));
    // scroll the target back a little first (after pushing enough lines) so the offset is non-zero
    let active = app.state().active_terminal;
    let attention = app.state().attention.get(&target).cloned();
    let dirty = app.test_is_dirty(); // use the existing dirty accessor; if there is none, compare workspace save counters
    let scrolled = app.sessions[&target].is_scrolled();
    let _ = peek(&mut app, caller, &target.to_string(), None);
    assert_eq!(app.state().active_terminal, active);
    assert_eq!(app.state().attention.get(&target).cloned(), attention);
    assert_eq!(app.sessions[&target].is_scrolled(), scrolled);
    assert_eq!(app.test_is_dirty(), dirty);
}
```

  Fill the bodies marked `/* … */` in the same style. For `peek_leaves_no_trace`, find the existing accessor for the dirty / save state with `rg "fn test_\w*dirty|fn is_dirty" crates/noriba-gui/src`; if none exists, assert on the focus and attention only and note it in the PR comment (do not add to `test_support.rs`, which is at 960 lines).

- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib terminal_peek` and note which fail.
- [ ] **Step 3: Fix** only real gaps in `app/terminal_peek.rs`.
- [ ] **Step 4: Run** `cargo test -p noriba-gui --lib`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `test(gui): pin terminal peek's project scope, no-screen refusal, stripping and no-trace (#383)`

---

## Phase 2: CLI

### Task 4: Parse `terminal peek` and reject `--no-screen` without `--role`

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/usage/terminal.rs` (new `peek` row; `--no-screen` help text on `open`)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args.rs` (`Cli::TerminalPeek`, `parse_terminal` `"peek"`, the `open` check)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args/help_tests.rs` (`run_flag`: `(Group::Terminal, "peek")` pushes `"abcdef12"`, joined to the existing `close` arm)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs` (`terminal_sub`: `Cli::TerminalPeek { .. } => Some("peek")`; `request`: `Cli::TerminalPeek { target_id, lines } => IpcRequest::TerminalPeek { terminal, target_id, lines }`)

**Interfaces:**
- Produces: `Cli::TerminalPeek { target_id: String, lines: Option<u16> }`.

- [ ] **Step 1: Write failing tests** in `args/tests.rs`:

```rust
/// #383: `terminal peek <ID> [--lines <N>]`; `term` is an alias.
#[test]
fn terminal_peek_parses_its_id_and_lines() {
    assert_eq!(
        ok(&["terminal", "peek", "abcdef12"]),
        Cli::TerminalPeek { target_id: "abcdef12".into(), lines: None }
    );
    assert_eq!(
        ok(&["term", "peek", "abcdef12", "--lines", "5"]),
        Cli::TerminalPeek { target_id: "abcdef12".into(), lines: Some(5) }
    );
    // Above the screen height is clamped by noriba; above u16 here.
    assert_eq!(
        ok(&["terminal", "peek", "abcdef12", "--lines", "99999999"]),
        Cli::TerminalPeek { target_id: "abcdef12".into(), lines: Some(u16::MAX) }
    );
}

#[test]
fn terminal_peek_rejects_bad_lines_and_a_missing_id() {
    for line in [
        &["terminal", "peek"][..],
        &["terminal", "peek", "a", "b"],
        &["terminal", "peek", "abcdef12", "--lines", "0"],
        &["terminal", "peek", "abcdef12", "--lines", "-1"],
        &["terminal", "peek", "abcdef12", "--lines", "x"],
        &["terminal", "peek", "abcdef12", "--lines"],
    ] {
        assert!(parse(line).is_err(), "{line:?}");
    }
}

/// #383: `--no-screen` is a join flag; without `--role` it would promise nothing.
#[test]
fn terminal_open_no_screen_needs_a_role() {
    let e = parse(&["terminal", "open", "--no-screen"]).unwrap_err();
    assert!(e.0.contains("--no-screen needs --role"), "{e:?}");
    assert!(parse(&["terminal", "open", "--role", "w", "--no-screen"]).is_ok());
}
```

  (Check the `UsageError` field access used by neighbouring tests and match it.)

- [ ] **Step 2: Run** `cargo test -p noriba-gui --bin noriba-cli` → compile error / failures.

- [ ] **Step 3: Implement**
  1. `usage/terminal.rs`, new row after `close`:

```rust
CommandSpec {
    group: Group::Terminal,
    name: "peek",
    summary: "print the screen of a terminal of this project",
    synopsis: &["noriba-cli terminal peek <ID> [--lines <N>]"],
    args: &[ArgSpec {
        name: "<ID>",
        help: "terminal ID or a unique prefix (8+ chars)",
    }],
    flags: &[FlagSpec {
        name: "--lines",
        aliases: &[],
        value: Some("<N>"),
        help: "print the last N rows (default and maximum: the screen height)",
    }],
    notes: &[],
    usage_notes: &[
        "Prints the live screen as plain text, one row per line, after",
        "dropping the blank rows at the bottom. Only terminals of this",
        "project on this PC; a terminal joined with --no-screen is refused.",
    ],
    examples: &["noriba-cli terminal peek 4c5ce1f8 --lines 20"],
    exit: "0 printed, 1 refused or no answer, 2 usage error",
    hidden: false,
},
```

  and on `open`, `--no-screen` help: `"with --role, keep the tab's screen private (state only)"`.
  2. `args.rs`: the variant (doc comment `/// #383: \`terminal peek\`.`), and in `parse_terminal`:

```rust
"peek" => {
    let t = tokenize(spec(Group::Terminal, sub), rest)?;
    let [target_id] = t.positionals.as_slice() else {
        return Err(stop_err("terminal peek: expected <ID>"));
    };
    let lines = match t.value("--lines") {
        None => None,
        Some(v) => match v.parse::<u64>() {
            Ok(n) if n > 0 => Some(n.min(u64::from(u16::MAX)) as u16),
            _ => return Err(stop_err("terminal peek: --lines needs a positive number")),
        },
    };
    Ok(Cli::TerminalPeek {
        target_id: target_id.clone(),
        lines,
    })
}
```

  and in `"open"`, after `role` is read: `if t.switch("--no-screen") && role.is_none() { return Err(stop_err("terminal open: --no-screen needs --role")); }` (read the switch once into a local and reuse it for `share_screen`).
  3. `help_tests.rs` `run_flag`: `(Group::Msg, "send") | (Group::Terminal, "close") | (Group::Terminal, "peek") => line.push("abcdef12"),`.
  4. `main.rs`: the `terminal_sub` arm and the `request` arm.

- [ ] **Step 4: Run** `cargo test -p noriba-gui --bin noriba-cli`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `feat(cli): add terminal peek and require --role for terminal open --no-screen (#383)`

---

### Task 5: Print the peek reply as is

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs` (a pure `peek_output` and its use; tests in the existing `mod tests`)

**Interfaces:**
- Produces: `fn peek_output(data: Option<&str>) -> &str`.

- [ ] **Step 1: Write failing tests** in `main.rs` `mod tests`:

```rust
/// #383: the screen text already ends each row with `\n`; an empty screen prints nothing.
#[test]
fn peek_output_is_the_data_as_is() {
    assert_eq!(super::peek_output(Some("a\nb\n")), "a\nb\n");
    assert_eq!(super::peek_output(Some("")), "");
    assert_eq!(super::peek_output(None), "");
}
```

- [ ] **Step 2: Run** `cargo test -p noriba-gui --bin noriba-cli peek_output` → fails to compile.
- [ ] **Step 3: Implement**

```rust
/// #383: `terminal peek` prints its rows as noriba sent them (each already
/// ends with `\n`), unlike the other commands' one-line `data`.
fn peek_output(data: Option<&str>) -> &str {
    data.unwrap_or("")
}
```

  Set `let is_terminal_peek = matches!(cli, Cli::TerminalPeek { .. });` next to `is_terminal_open`, and in the `Ok(r) if r.ok` arm, before `match r.data`: `if is_terminal_peek { out(peek_output(r.data.as_deref())); return ExitCode::SUCCESS; }`. A refusal keeps the shared `Ok(r)` path (exit 1, with the `terminal peek` "update noriba" text for an older noriba).
- [ ] **Step 4: Run** `cargo test -p noriba-gui --bin noriba-cli`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `feat(cli): print the terminal peek reply as is (#383)`

---

### Task 6: Integration test through `handle_ipc_request`

**Files:**
- Modify: `crates/noriba-gui/tests/noriba_cli_terminal.rs` (304 lines)

**Interfaces:**
- Consumes: Tasks 2–3.

- [ ] **Step 1: Add a test** in the file's style (`App::create_test()`; open a terminal with `TerminalOpen`, feed it with `test_push_session_bytes`, then `handle_ipc_request(TerminalPeek)` → its text; `TerminalPeek` for an ID of another project → `terminal not found: <ID>`). Note in its doc comment that exit codes are covered by the CLI unit tests (this test runs no CLI process).
- [ ] **Step 2–4: Run** `cargo test -p noriba-gui --test noriba_cli_terminal`, `cargo check-win`, `cargo check-mac`.
- [ ] **Step 5: Commit, push, PR comment**
  Commit: `test(gui): cover terminal peek through handle_ipc_request (#383)`

---

## Phase 3: Decision record

### Task 7: ADR 0041

**Files:**
- Create: `docs/adr/0041-terminal-peek-reads-local-screens-over-ipc.md` (English, format of `docs/adr/README.md`, 30–60 lines)
- Modify: `docs/adr/README.md` (index row)
- Modify: `docs/adr/0017-noriba-cli-drives-gui-over-local-ipc.md` ("The interface kept growing": add `terminal peek` (#383, ADR 0041))

- [ ] **Step 1: Write the ADR**: Context (silent stopped agents, spec §1), Decision (local IPC only, caller's project only as a courtesy boundary per ADR 0017, live rows as text, `--no-screen` refused and now needs `--role`, characters stripped, nothing logged), Alternatives considered (read over mirror / messaging incl. other PCs; scrollback; ignoring `--no-screen`; recording a no-screen mark without `--role`; text built in the CLI from rows; reusing `snapshot_of`), Consequences, References (spec, #383, #382, ADR 0017 / 0025).
- [ ] **Step 2: Index** it in `docs/adr/README.md` (date 2026-12-15, Accepted).
- [ ] **Step 3: Commit, push, PR comment**
  Commit: `docs: add ADR 0041 for terminal peek (#383)`

---

## After the tasks

- Whole-branch review (`noriba-subagent-driven-development`), with the Security Review audit criteria above.
- `noriba-qa-manifest`: entries in `docs/qa/session-lifecycle.toml` after the `terminal open` / `close` ones (spec §6).
- `noriba-doc-sync`: README.md / README.ja.md CLI list, `docs/guide/{en,ja}` (pages that describe `terminal open` and `--no-screen`), `.agents/rules/invariants.md` §17, `docs/architecture.md` IPC map, `skills/noriba-terminal/SKILL.md` (`--no-screen` now needs `--role`; new `peek`), `skills/README.md`. The SDD watchdog's use of peek stays in #382.

## Review Focus

- Spec §4 audit criteria 1–6 (security).
- Integration tests touched by the change: `tests/noriba_cli_terminal.rs`, `tests/messaging_mirror.rs` (no-screen behaviour unchanged), `args/help_tests.rs` `table_and_parser_agree`, `protocol/tests.rs` `no_ipc_request_changes_a_projects_passcode_or_name`. Grep for other exhaustive `IpcRequest` / `Cli` matches: `rg "IpcRequest::ListClear" crates` and `rg "Cli::TerminalClose" crates`.
- Nothing that used `terminal open --no-screen` without `--role` remains in skills or docs (`rg -- "--no-screen" skills docs README*`).
