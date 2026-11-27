# XTVERSION App Version Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the XTVERSION reply (`ESC [ > 0 q`) carry the noriba release version instead of the `noriba-terminal` crate version (`0.0.1`).

**Architecture:** `TerminalDefaults` gains `app_version: Option<&'static str>`; `Terminal` stores it and `write_xtversion` answers `noriba <version>`, or `noriba` alone when none was passed. `noriba-gui` builds its `TerminalDefaults` in one small function that sets `app_version` to its own `CARGO_PKG_VERSION`. `noriba-terminal` stays pure Rust and never reads its own crate version for the reply.

**Tech Stack:** Rust 1.98.1, `noriba-terminal`, `noriba-gui`, `noriba-pty` (real-PTY integration tests on Windows and macOS).

**Spec:** [`docs/superpowers/specs/2026-11-27-noriba-issue7-xtversion-app-version-design.md`](../specs/2026-11-27-noriba-issue7-xtversion-app-version-design.md)

**Security Review:** Not Required. Points for the normal Gate 2 review, from spec §4:
1. The only string that reaches the reply is a build-time `&'static str` (`noriba-gui`'s `CARGO_PKG_VERSION`); nothing from PTY output or settings.
2. `TerminalDefaults::app_version`'s doc comment says to pass printable ASCII only; the terminal writes it as is.
3. The exact version becomes visible to programs inside the terminal, as in other terminals; accepted.

**Issue:** #7 — branch `feature/issue-7-xtversion-app-version` (board: In Progress).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending in `(#7)`, English comments. Preserve existing comments and doc comments unless a step rewrites one explicitly.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` clean.
- No `#[allow(dead_code)]`; keep the exhaustive pattern in `terminal/reset.rs` free of `..`.
- Reply format and query matching do not change: `ESC P > | noriba[ <version>] ESC \`, only for a CSI with the `>` intermediate and final `q`.
- Hermetic tests only. Real-shell tests run `powershell.exe -NoLogo -NoProfile -Command …` on Windows (like `conpty_sideload.rs`) and `/bin/sh -c …` on macOS (like `native_ris_unix.rs`).
- Each OS's real-PTY test must be executed on that OS before its review comment is posted. The Windows host cannot run the unix test: ask the Mac terminal through `noriba-messaging`.
- The same branch is worked on from several PCs: `git fetch origin` and integrate before every push; never force-push.
- Never stop or touch a process named exactly `noriba.exe`.

## Facts established while planning
- Measured 2026-11-27 under the bundled console host: a client's `ESC[>0q` reaches the terminal unchanged and the client reads the 18 reply bytes `1b 50 3e 7c 6e 6f 72 69 62 61 20 30 2e 30 2e 31 1b 5c` unchanged (spec §1.1).
- `TerminalDefaults` derives `Debug, Clone, Copy, PartialEq` (`terminal/types.rs:8`); `&'static str` keeps all four.
- Struct literals that list every field today: `terminal/tests/cursor.rs:138`, `reflow.rs:369`, `selection.rs:284` (three); `app/lifecycle/mod.rs:161` in `noriba-gui`. The others already end in `..TerminalDefaults::default()`.
- `Session::pump` feeds the terminal; replies leave through `Session::drain_terminal_out` (`session.rs:289`), which the app writes to the PTY. A `FakePty` is boxed into the session, so a session-level test asserts on `drain_terminal_out()`.
- `reset_to_initial_state` (`terminal/reset.rs`) destructures `Terminal` with no `..`: a new field does not compile until it is listed.
- `noriba-terminal`'s own version is `0.0.1`, so tests use `9.8.7` to prove the crate version does not leak into the reply.

---

## Phase 1: Terminal

### Task 1: `app_version` in `TerminalDefaults` and the XTVERSION reply

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/types.rs` (field + `Default`)
- Modify: `crates/noriba-terminal/src/terminal/mod.rs` (field + `with_defaults`)
- Modify: `crates/noriba-terminal/src/terminal/vt/csi.rs` (`write_xtversion` and its doc comment)
- Modify: `crates/noriba-terminal/src/terminal/reset.rs` (pattern: keep `app_version`)
- Modify: `crates/noriba-terminal/src/terminal/tests/{cursor,reflow,selection}.rs` (add `..TerminalDefaults::default()` to the three full literals)
- Modify: `crates/noriba-terminal/src/terminal/tests/reset.rs` (one test)
- Modify: `crates/noriba-terminal/tests/csi_xtversion.rs` (rewrite two tests)

**Interfaces:**
- Produces: `pub app_version: Option<&'static str>` on `TerminalDefaults` (default `None`). Private `app_version: Option<&'static str>` on `Terminal`.

- [x] **Step 1: Write the failing tests**

Replace the first two tests of `crates/noriba-terminal/tests/csi_xtversion.rs` (keep the header comment and the third test) with:

```rust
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
```

Append to `crates/noriba-terminal/src/terminal/tests/reset.rs`:

```rust
#[test]
fn ris_keeps_the_app_version_reported_by_xtversion() {
    let defaults = TerminalDefaults {
        app_version: Some("9.8.7"),
        ..TerminalDefaults::default()
    };
    let mut t = Terminal::with_defaults(10, 3, defaults);
    t.feed(RIS);
    t.feed(b"\x1b[>0q");
    assert_eq!(t.drain_out(), b"\x1bP>|noriba 9.8.7\x1b\\".to_vec());
}
```

- [x] **Step 2: Run the tests to verify failure**

Run: `cargo test -p noriba-terminal --test csi_xtversion` → compile error: no field `app_version` on `TerminalDefaults`. Record it.

- [x] **Step 3: Implement**

`terminal/types.rs`, in `TerminalDefaults` after `scrollback_lines`:

```rust
    /// Version of the application that owns the terminal, reported by
    /// XTVERSION (`ESC [ > 0 q`) as `noriba <version>`. `None` (the default)
    /// makes the reply carry the name only. Pass printable ASCII only: it
    /// is written into the reply as is.
    pub app_version: Option<&'static str>,
```

and `app_version: None,` in `Default`.

`terminal/mod.rs`: add the field to `Terminal` (near `out_buffer`, with a doc comment: "Application version reported by XTVERSION; see `TerminalDefaults::app_version`.") and `app_version: defaults.app_version,` in `with_defaults`.

The crate now stops compiling in `terminal/reset.rs` (`pattern does not mention field app_version`): that is the #5 guard. Add to the pattern, at the field's position in declaration order:

```rust
            // Belongs to the application, not to the program's state.
            app_version: _,
```

`terminal/vt/csi.rs`, replace `write_xtversion` and its doc comment:

```rust
    /// Emit the XTVERSION reply. Format: `\EP>|noriba <version>\E\\`
    /// (DCS `>|` payload terminated by ST). The version is the one the
    /// application passed in `TerminalDefaults::app_version`; without one
    /// the reply carries the name only. This crate's own version is never
    /// used: it does not follow the noriba release (#7).
    fn write_xtversion(&mut self) {
        let reply = match self.app_version {
            Some(version) => format!("\x1bP>|noriba {version}\x1b\\"),
            None => "\x1bP>|noriba\x1b\\".to_string(),
        };
        self.push_response(reply.as_bytes());
    }
```

Fix the three full struct literals in `terminal/tests/cursor.rs`, `reflow.rs`, `selection.rs` by appending `..TerminalDefaults::default()` (run `cargo test -p noriba-terminal --no-run` and follow the compiler for any other site).

- [x] **Step 4: Run tests and cross-target checks**

Run: `cargo test -p noriba-terminal` → all pass (including `vt_golden`, whose recordings hold output only).
Prove the new assertions bite: temporarily make `write_xtversion` use `env!("CARGO_PKG_VERSION")` again, see `xtversion_reports_the_app_version_it_was_given` fail, restore.
Run: `cargo check-win`, `cargo check-mac` (these compile `noriba-gui`, whose literal at `app/lifecycle/mod.rs:161` now misses a field: add `app_version: None,` there for this commit only, with no comment; Task 2 replaces the whole literal), `cargo fmt --all --check` → clean.

- [x] **Step 5: Commit and create the draft PR**

```bash
git add crates/noriba-terminal crates/noriba-gui/src/app/lifecycle/mod.rs
git commit -m "fix(terminal): report the application's version in XTVERSION (#7)"
git fetch origin && git push -u origin feature/issue-7-xtversion-app-version
gh pr create --draft --title "Terminal: report the noriba release version in XTVERSION" --body-file <scratchpad>/pr-body.md
```

PR body (English) starts with `Closes #7.`, then a short summary and the spec / plan links.

---

## Phase 2: GUI

### Task 2: `noriba-gui` passes its version to every terminal

**Files:**
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs` (new function, used by `App::new`)
- Modify: the test module that already covers `crates/noriba-gui/src/session.rs` (`session/tests`), plus a unit test next to the new function

**Interfaces:**
- Consumes: `TerminalDefaults::app_version` (Task 1).
- Produces: `pub(crate) fn terminal_defaults(cursor_style: CursorStyle, cursor_blinking: bool, scrollback_lines: usize) -> TerminalDefaults`, reachable from the session tests.

- [x] **Step 1: Write the failing tests**

Unit test beside the function (follow the file's existing test layout; if `app/lifecycle/mod.rs` has no test module, put it in the nearest existing one under `app/tests/` and say so in the report):

```rust
#[test]
fn terminal_defaults_carry_this_crates_version_and_the_given_values() {
    let d = terminal_defaults(CursorStyle::Bar, false, 1234);
    assert_eq!(d.app_version, Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(d.cursor_style, CursorStyle::Bar);
    assert!(!d.cursor_blinking);
    assert_eq!(d.scrollback_lines, 1234);
}
```

Session-level test (in the session tests; adapt names to the helpers already there):

```rust
#[test]
fn a_session_answers_xtversion_with_the_noriba_release_version() {
    let mut fake = FakePty::new();
    fake.push_incoming(b"\x1b[>0q");
    let defaults = crate::app::lifecycle::terminal_defaults(CursorStyle::Block, true, 100);
    let mut session = Session::with_defaults(Box::new(fake), 80, 24, defaults);
    session.pump();
    let expected = format!("\x1bP>|noriba {}\x1b\\", env!("CARGO_PKG_VERSION"));
    assert_eq!(session.drain_terminal_out(), expected.into_bytes());
}
```

`env!("CARGO_PKG_VERSION")` here is `noriba-gui`'s version (the test lives in `noriba-gui`), which is the point.

- [x] **Step 2: Run the tests to verify failure**

Run: `cargo test -p noriba-gui --lib terminal_defaults` → compile error: function not found.

- [x] **Step 3: Implement**

In `app/lifecycle/mod.rs`:

```rust
/// The defaults every terminal of this app starts from. `app_version` is
/// this crate's version, so XTVERSION reports the noriba release (#7).
pub(crate) fn terminal_defaults(
    cursor_style: CursorStyle,
    cursor_blinking: bool,
    scrollback_lines: usize,
) -> TerminalDefaults {
    TerminalDefaults {
        cursor_style,
        cursor_blinking,
        scrollback_lines,
        app_version: Some(env!("CARGO_PKG_VERSION")),
    }
}
```

Replace the literal in `App::new` (the one Task 1 patched with `app_version: None`) with `let defaults = terminal_defaults(cursor_style, cursor_blinking, config.scrollback.lines);`. Adjust module visibility only as far as the session test needs.

Check every other producer of a production `TerminalDefaults` (`grep -rn "TerminalDefaults" crates/noriba-gui/src`): each must come from this function or from `App.terminal_defaults`. `Session::new` (which uses `TerminalDefaults::default()`) is for tests only; say in the report who calls it.

- [x] **Step 4: Run tests and cross-target checks**

Run: `cargo test -p noriba-gui --lib session` and the new unit test → pass.
Prove the session test bites: temporarily set `app_version: None` in `terminal_defaults`, see both tests fail, restore.
Run: `cargo test -p noriba-terminal`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` → clean.

- [x] **Step 5: Commit, push and post review comment**

```bash
git add crates/noriba-gui
git commit -m "fix(gui): pass the noriba version to every terminal for XTVERSION (#7)"
git fetch origin && git push origin feature/issue-7-xtversion-app-version
gh pr comment <PR> --body-file <scratchpad>/task2-review.md
```

---

## Phase 3: Platform proof, QA and rules

### Task 3: XTVERSION through a real PTY on both OSes

**Files:**
- Create: `crates/noriba-pty/tests/conpty_xtversion.rs` (Windows)
- Create: `crates/noriba-pty/tests/native_xtversion_unix.rs` (macOS)

**Interfaces:**
- Consumes: `TerminalDefaults::app_version` (Task 1), `noriba_pty::conpty::ensure_for_tests`, `NativePty`.

Both tests run the loop a real terminal runs: read the PTY, `feed` a `Terminal` built with `app_version: Some("9.8.7")`, write `drain_out()` back to the PTY, until the client prints its end marker or a deadline passes. The expected reply is 18 bytes: `1b 50 3e 7c 6e 6f 72 69 62 61 20 39 2e 38 2e 37 1b 5c`.

- [x] **Step 1: Write the Windows test**

`#![cfg(target_os = "windows")]`, modelled on `a_client_under_the_bundled_host_receives_the_terminal_osc_7501_reply` in `conpty_sideload.rs` (same `Add-Type` reader with `SetConsoleMode(stdin, 0x0200)` and `ReadFile`). The client writes `READY`, then `ESC[>0q`, reads until it has 18 bytes, printing each as `{0:x2} `, then `DONE`. Test `xtversion_from_a_client_is_answered_with_the_given_version`:

- assert the raw output contains `b"\x1b[>0q"` (the query reached the terminal);
- assert the text after `READY` contains `1b 50 3e 7c 6e 6f 72 69 62 61 20 39 2e 38 2e 37 1b 5c`;
- on failure print `output.escape_ascii()`.

Header comment: what is pinned and "measured 2026-11-27 (#7)". 15 s deadline.

- [x] **Step 2: Write the macOS test**

`#![cfg(unix)]`, modelled on `native_ris_unix.rs`. Client:

```rust
const SCRIPT: &str = r"stty raw -echo; printf 'READY\033[>0q'; printf 'HEX:'; dd bs=1 count=18 2>/dev/null | od -An -tx1 | tr -d ' \n'; printf ':DONE'";
```

run as `/bin/sh -c SCRIPT`, 80 × 24, `env: Vec::new()`. Test `xtversion_from_a_client_is_answered_with_the_given_version`: run the read / feed / write-back loop until the output contains `:DONE` (10 s deadline; on timeout fail with the escaped output), then:

- assert the raw output contains `b"\x1b[>0q"`;
- assert the text between `HEX:` and `:DONE` equals `1b503e7c6e6f7269626120392e382e371b5c`.

Do not copy `collect_until_exit` from `native_smoke_unix.rs` (see #5): this test stops on the `:DONE` marker, which the client prints only after it has read all 18 bytes. Header comment in English: what is pinned, that it runs with the macOS test suite, and that `cargo check-mac` compiles it on a Windows host.

- [x] **Step 3: Run on Windows**

Run: `cargo test -p noriba-pty --test conpty_xtversion` → passes 3 runs in a row. Prove it bites: temporarily build the `Terminal` in the test with `Terminal::new` (no version), see the hex assertion fail, restore.
Run: `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check` → clean.

- [x] **Step 4: Commit and push, then run on macOS**

```bash
git add crates/noriba-pty/tests/conpty_xtversion.rs crates/noriba-pty/tests/native_xtversion_unix.rs
git commit -m "test(pty): pin XTVERSION through a real PTY on Windows and macOS (#7)"
git fetch origin && git push origin feature/issue-7-xtversion-app-version
```

On the Mac (through `noriba-messaging`; ask for the full output back, tree must be clean, no commits):

```bash
git fetch origin && git switch feature/issue-7-xtversion-app-version && git pull --ff-only
cargo test -p noriba-terminal 2>&1 | grep -E "^test result|FAILED|panicked"
cargo test -p noriba-pty --test native_xtversion_unix -- --nocapture   # three times
```

If it fails or times out, do not weaken it: record the escaped output, work out whether the script or the terminal is wrong, and report before changing the test.

- [x] **Step 5: Post review comment**

`gh pr comment <PR> --body-file <scratchpad>/task3-review.md`, stating which OS ran which test and the pass counts.

### Task 4: Invariants and QA manifest

**Files:**
- Modify: `.agents/rules/invariants.md` (§1)
- Modify: `docs/qa/terminal-vt.toml` (three items, next free ids after `VT-029`)

**Interfaces:**
- Consumes: test names from Tasks 1–3.

- [x] **Step 1: Update the invariants**

In `## 1. Terminal / VT`: add "the application version" to the "Kept" list of the RIS bullet, and append:

```markdown
- **XTVERSION Version**: The XTVERSION reply (`ESC [ > 0 q`) is `noriba <version>` with the version the application passed in `TerminalDefaults::app_version` (`noriba-gui` builds it in `terminal_defaults`, from its own `CARGO_PKG_VERSION`), or `noriba` alone without one (#7). `noriba-terminal` never puts its own crate version in the reply: it does not follow the noriba release.
```

- [x] **Step 2: Add the QA items**

Append three items to `docs/qa/terminal-vt.toml` in the existing format (`kind = "auto"`, `introduced` = the next release, default `v0.11.0`), built from the real test names (`cargo test -p <crate> -- --list`):

- both OSes: "XTVERSION (ESC [ > 0 q) is answered with noriba and the version the application passed when it created the terminal, with the name only when none was passed; a terminal started by noriba reports the noriba release version, and the version survives RIS" — the two `csi_xtversion` tests, the unchanged ignore test, `ris_keeps_the_app_version_reported_by_xtversion`, and the two `noriba-gui` tests of Task 2.
- `os = ["windows"]`: "Windows: an XTVERSION query from a client under the bundled console host reaches the terminal and the client receives the reply unchanged" — the `conpty_xtversion` test.
- `os = ["macos"]`: "macOS: an XTVERSION query from a client on a real PTY reaches the terminal and the client receives the reply unchanged" — the `native_xtversion_unix` test.

Rule of Proof (`.agents/rules/process.md`): for each title clause name the proving test in the report; narrow any clause that is not proven. Reference Integrity: an item for one OS must not point into a file gated for the other.

- [x] **Step 3: Validate**

Run: `cargo xtask qa lint` → no errors.
Run: `cargo test --workspace --no-fail-fast` → aggregate the `test result:` lines; no failures other than the known `browser_windows` `downloads::*` flake (compare with a second run of that binary before calling a failure real).

- [x] **Step 4: Commit, push and post review comment**

```bash
git add .agents/rules/invariants.md docs/qa/terminal-vt.toml
git commit -m "docs: record the XTVERSION version invariant and QA items (#7)"
git fetch origin && git push origin feature/issue-7-xtversion-app-version
gh pr comment <PR> --body-file <scratchpad>/task4-review.md
```

---

## Review Focus (Whole-Branch Review)

- Spec §4 points 1–3 (only a build-time `&'static str` reaches the reply; the doc comment states the ASCII requirement).
- No `env!("CARGO_PKG_VERSION")` remains in `crates/noriba-terminal/src` for the reply (`grep -rn "CARGO_PKG_VERSION" crates/noriba-terminal`); the only remaining use is the negative assertion in `tests/csi_xtversion.rs`.
- Every production `TerminalDefaults` in `noriba-gui` comes from `terminal_defaults` (`grep -rn "TerminalDefaults" crates/noriba-gui/src`); the settings path (`app/modal_ops.rs`) changes the cursor fields only, so the version survives a settings change.
- `terminal/reset.rs`: the pattern still has no `..`; `app_version` is kept with a reason comment.
- Cross-file ripple and integration tests: `crates/noriba-terminal/tests/*.rs` (`vt_golden`, `vt_osc`, `vt_osc_7501`, `vt_string_payloads`), `crates/noriba-pty/examples/vt_record.rs`, `crates/noriba-gallery` (uses `Terminal::new`), `crates/noriba-gui/tests/shortcut_integration.rs` stay green.
- Both real-PTY tests were executed on their own OS (the Task 3 PR comment names the runs).
- Out of scope per spec: bumping the other crates' versions, replies to other queries, extra fields in the reply, a setting for the reply.

---

## Changes made during review

The steps above are the plan as approved; they were not rewritten. Where the result differs, the code, `docs/qa/terminal-vt.toml` and `.agents/rules/invariants.md` are authoritative.

- `e6eaa9c3`: the tests of Task 1 landed with raw ESC bytes (0x1B) where the plan has `\x1b` escapes (an editing tool had converted them); they were rewritten as escapes and every changed file is checked at byte level since.
- Task 2: the unit test of `terminal_defaults` lives in `crates/noriba-gui/src/app/tests/terminal_defaults.rs` (there is no test module in `app/lifecycle/mod.rs`), and `mod lifecycle` in `app/mod.rs` became `pub(crate)` so the session test can reach the function.
- Task 4: the `VT-030` clause "a terminal started by noriba reports the noriba release version" was narrowed to "a session built from the application's terminal defaults reports the application's own version" (Rule of Proof: the test builds a `Session`, it does not start the GUI). The items are `VT-030`, `VT-031`, `VT-032`.
- `8207dc39`, `34b997e4`: the invariant says the reply "carries" `noriba <version>`, and the RIS bullet's list wording was fixed.
- Not done, by decision: a `debug_assert!` on the version being printable ASCII, and two optional notes on the real-PTY tests (so the unix file executed on the Mac is the file in the branch).
