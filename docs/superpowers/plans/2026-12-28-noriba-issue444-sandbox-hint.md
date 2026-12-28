# noriba-cli Sandbox Hint Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When `noriba-cli` cannot reach noriba because of a permission error (or, in WSL, because the Windows exe cannot be started), one extra line says a sandbox may be the reason and names the user guide.

**Architecture:** One constant holds the hint line. `settle` in the CLI appends it to the "cannot communicate" verdict only for `RoundTripError::NotWritten` with `ErrorKind::PermissionDenied`. The WSL shell script stops `exec`-ing the exe, keeps its exit code, and on a non-zero exit probes `"$exe" --version`; when the probe cannot start either, it prints the same line.

**Tech Stack:** Rust 1.98.1 (edition 2024), POSIX sh. No new dependency (`tempfile` is already a dev-dependency of `noriba-gui`).

**Spec:** [`docs/superpowers/specs/2026-12-28-noriba-issue444-sandbox-hint-design.md`](../specs/2026-12-28-noriba-issue444-sandbox-hint-design.md)

**Security Review:** Required (Areas: the IPC client's error path in noriba-cli, the WSL shell script). Audit criteria, from spec §4:
1. The hint line is one compile-time string: no path, environment value or argument is put into it.
2. The hint names no way out of a sandbox and neither asks for nor forbids a retry; exit codes and the "never resend" rule are unchanged.
3. The only new process the script starts is the same `$exe` with the fixed argument `--version`, with stdin, stdout and stderr on `/dev/null`; the caller's arguments and stdin never reach it.
4. The #442 stdin handling, the `WSLENV` values, the choice of `$exe` and the `"$@"` pass-through are unchanged.
5. The hint appears only for a permission error and says "may".
6. The URL is exactly `https://github.com/tablyrocks/noriba/blob/main/docs/guide/en/sandbox.md`.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77). `tests/shell_integration_unix.rs` is already 1,128 lines, so the new script tests go in a new file.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- Never `#[allow(dead_code)]`: the constant is added in the task that first uses it.
- No change to noriba itself, the IPC protocol, or any exit code.
- Do not run binaries from `target/` directly and never touch installed files; use `cargo test`, and copies for the real-device checks.
- The macOS tests cannot run on the Windows host: they are type-checked with `cargo check-mac` and run on a Mac (Task 5, and Gate 1 of the next release).
- Commit messages end with `(#444)`.

## One difference from the spec
Spec §5.2 puts the constant in `send_result.rs`. The script test lives in the `noriba-gui` library, which cannot see a constant of the `noriba-cli` binary, so the constant goes to `noriba_viewer::protocol` (next to `NOT_RESPONDING`), which both already use.

---

## Task 1: The hint on a permission error (Rust)

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/send_result.rs`
- Test: `crates/noriba-gui/src/bin/noriba-cli/send_result/tests.rs`

**Interfaces:**
- Produces: `noriba_viewer::protocol::SANDBOX_HINT: &str` (the whole line, no trailing newline).

- [ ] **Step 1: Write the failing tests** in `send_result/tests.rs`:

```rust
fn cannot_communicate(e: &std::io::Error, hint: bool) -> Settled {
    let mut stderr = format!("noriba-cli: cannot communicate with noriba: {e}\n");
    if hint {
        stderr.push_str(SANDBOX_HINT);
        stderr.push('\n');
    }
    Settled::Done(Verdict { stdout: String::new(), stderr, code: 1 })
}

#[test]
fn a_permission_error_before_the_request_was_written_adds_the_sandbox_hint() {
    for is_msg_send in [false, true] {
        let e = io(std::io::ErrorKind::PermissionDenied);
        let want = cannot_communicate(&e, true);
        assert_eq!(settle(Err(RoundTripError::NotWritten(e)), is_msg_send), want);
    }
}

#[test]
fn the_os_errors_a_sandbox_returns_count_as_permission_errors() {
    // macOS answers EPERM (1) to a sandboxed connect, Windows ERROR_ACCESS_DENIED (5) to a sandboxed pipe open.
    let code = if cfg!(windows) { 5 } else { 1 };
    let e = std::io::Error::from_raw_os_error(code);
    let want = cannot_communicate(&e, true);
    assert_eq!(settle(Err(RoundTripError::NotWritten(e)), false), want);
}

#[test]
fn other_failures_get_no_sandbox_hint() {
    for kind in [
        std::io::ErrorKind::NotFound,
        std::io::ErrorKind::ConnectionRefused,
        std::io::ErrorKind::TimedOut,
    ] {
        let e = io(kind);
        let want = cannot_communicate(&e, false);
        assert_eq!(settle(Err(RoundTripError::NotWritten(e)), false), want, "{kind:?}");
    }
    // The request was written: noriba was reached, so a sandbox is not what stopped it.
    let e = io(std::io::ErrorKind::PermissionDenied);
    let want = cannot_communicate(&e, false);
    assert_eq!(settle(Err(RoundTripError::NoReply(e)), false), want);
}

#[test]
fn the_sandbox_hint_is_one_line_with_the_guide_address() {
    assert!(SANDBOX_HINT.starts_with("noriba-cli: hint: "));
    assert!(!SANDBOX_HINT.contains('\n'));
    assert!(SANDBOX_HINT.contains(" may "));
    assert!(SANDBOX_HINT.ends_with(
        "https://github.com/tablyrocks/noriba/blob/main/docs/guide/en/sandbox.md"
    ));
}
```

Import `SANDBOX_HINT` from `noriba_viewer::protocol` at the top of the test file (use the existing `io` helper of that file).

- [ ] **Step 2: Run to verify failure**: `cargo test -p noriba-gui --bin noriba-cli send_result` (does not compile: `SANDBOX_HINT` is missing).
- [ ] **Step 3: Implement.**
  - `protocol.rs`, next to `NOT_RESPONDING`:

```rust
/// The line `noriba-cli` (and its WSL script) adds when a permission error kept it from reaching noriba: a
/// sandbox around the calling agent may be the reason (#444). The address is permanent (invariants §17).
pub const SANDBOX_HINT: &str = "noriba-cli: hint: a sandbox may be keeping noriba-cli from reaching noriba. For the user: using noriba-cli from a sandboxed agent is explained at https://github.com/tablyrocks/noriba/blob/main/docs/guide/en/sandbox.md";
```

  - `send_result.rs`, the last arm of `settle` becomes two arms:

```rust
        // A permission error before the request was written is what an agent's sandbox looks like from here
        // (#444): say so, and name the guide. Nothing else changes.
        Err(RoundTripError::NotWritten(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            Settled::Done(Verdict {
                stdout: String::new(),
                stderr: format!("noriba-cli: cannot communicate with noriba: {e}\n{SANDBOX_HINT}\n"),
                code: 1,
            })
        }
        Err(RoundTripError::NotWritten(e) | RoundTripError::NoReply(e)) => Settled::Done(Verdict { /* as today */ }),
```

  Keep the arm order: the `NoReply ... if is_msg_send` arm stays before both.
- [ ] **Step 4: Verify**: `cargo test -p noriba-gui --bin noriba-cli send_result`, `cargo test -p noriba-viewer`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [ ] **Step 5: Commit and create the draft PR.**
  Commit: `feat(cli): say a sandbox may be the reason when a permission error keeps noriba-cli from noriba (#444)`
  Push: `git fetch origin && git push -u origin feature/issue-444-sandbox-hint`
  Draft PR: `gh pr create --draft --title "feat(cli): noriba-cli says a sandbox may be the reason when it cannot reach noriba (#444)"` with a body that starts with `Closes #444.`

---

## Task 2: The hint from the WSL script

**Files:**
- Modify: `crates/noriba-gui/src/shell_integration/bin/noriba-cli`
- Modify: `crates/noriba-gui/src/shell_integration/mod.rs` (tests only)
- Create: `crates/noriba-gui/tests/wsl_cli_script_hint_unix.rs`

**Interfaces:**
- Consumes: `noriba_viewer::protocol::SANDBOX_HINT`, `noriba_gui::shell_integration::WSL_NORIBA_CLI`.

- [ ] **Step 1: Write the failing tests.**
  - In `shell_integration/mod.rs` tests (run on both OSes, script text only):

```rust
    /// #444: the script keeps the exe's exit code, and on a failure probes whether a Windows program can start
    /// at all before it prints the sandbox hint, the same line the exe prints.
    #[test]
    fn the_wsl_noriba_cli_script_prints_the_sandbox_hint_only_after_a_failed_probe() {
        let s = WSL_NORIBA_CLI;
        assert!(!s.contains("exec "), "the script must outlive the exe: {s}");
        let code = pos(s, "code=$?");
        let probe = pos(s, "\"$exe\" --version >/dev/null 2>&1 </dev/null");
        let hint = pos(s, noriba_viewer::protocol::SANDBOX_HINT);
        assert!(code < probe && probe < hint, "{s}");
        assert!(s[..probe].rsplit('\n').next().unwrap().contains("[ \"$code\" -ne 0 ]"), "{s}");
        assert!(s.trim_end().ends_with("exit \"$code\""), "{s}");
    }
```

  Update the two existing tests: `..._prefers_noriba_cli_then_the_exe_on_path` drops `assert!(s.contains("exec "))`; `..._replaces_a_terminal_stdin` checks `"$exe" "$@" </dev/null` and `"$exe" "$@"\n` without the `exec ` prefix.
  - New file `tests/wsl_cli_script_hint_unix.rs` (`#![cfg(unix)]`), which runs the real script with `/bin/sh` and a fake exe written to a `tempfile::tempdir()`:

```rust
//! #444: the WSL `noriba-cli` script, run by a real sh with a stand-in for `noriba-cli.exe`.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

use noriba_gui::shell_integration::WSL_NORIBA_CLI;
use noriba_viewer::protocol::SANDBOX_HINT;

/// Write the script and a stand-in exe (an sh program with `body`) to `dir`, run `noriba-cli msg status`,
/// and return (exit code, stderr, the stand-in's call log).
fn run_script(dir: &Path, body: &str) -> (i32, String, String) {
    let script = dir.join("noriba-cli");
    fs::write(&script, WSL_NORIBA_CLI).unwrap();
    let exe = dir.join("fake-noriba-cli.exe");
    let log = dir.join("calls.log");
    fs::write(&exe, format!("#!/bin/sh\necho \"$*\" >> '{}'\n{body}\n", log.display())).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new("/bin/sh")
        .arg(&script)
        .args(["msg", "status"])
        .env("NORIBA_CLI", &exe)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        fs::read_to_string(&log).unwrap_or_default(),
    )
}

#[test]
fn an_exe_that_cannot_start_at_all_gets_the_hint_and_keeps_its_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let (code, stderr, calls) = run_script(dir.path(), "echo 'WSL ERROR: socket failed 1' >&2; exit 7");
    assert_eq!(code, 7);
    assert_eq!(stderr, format!("WSL ERROR: socket failed 1\n{SANDBOX_HINT}\n"));
    assert_eq!(calls, "msg status\n--version\n");
}

#[test]
fn an_exe_that_starts_and_fails_gets_no_hint() {
    let dir = tempfile::tempdir().unwrap();
    let body = "[ \"$1\" = --version ] && exit 0; echo 'noriba-cli: no passcode' >&2; exit 1";
    let (code, stderr, calls) = run_script(dir.path(), body);
    assert_eq!(code, 1);
    assert_eq!(stderr, "noriba-cli: no passcode\n");
    assert_eq!(calls, "msg status\n--version\n");
}

#[test]
fn a_successful_exe_is_not_probed() {
    let dir = tempfile::tempdir().unwrap();
    let (code, stderr, calls) = run_script(dir.path(), "exit 0");
    assert_eq!(code, 0);
    assert_eq!(stderr, "");
    assert_eq!(calls, "msg status\n");
}
```

- [ ] **Step 2: Run to verify failure**: `cargo test -p noriba-gui --lib shell_integration` (the new text test fails on `exec `). The new integration file is checked with `cargo check-mac` on Windows.
- [ ] **Step 3: Implement.** Replace the last block of the script (from `if [ -z "$keep_stdin" ]; then` to the end) with:

```sh
if [ -z "$keep_stdin" ]; then
    NORIBA_CLI_STDIN_TTY=1 WSLENV="${WSLENV:+$WSLENV:}WSL_DISTRO_NAME:NORIBA_CLI_STDIN_TTY" "$exe" "$@" </dev/null
else
    WSLENV="${WSLENV:+$WSLENV:}WSL_DISTRO_NAME" "$exe" "$@"
fi
code=$?
# #444: an agent's sandbox may refuse to start any Windows program; the exe then never runs and only WSL's own
# error is shown. So after a failure the exe is asked for its version (it reaches nothing), and when that
# cannot start either, the same hint the exe prints for a refused connection is printed here.
if [ "$code" -ne 0 ] && ! "$exe" --version >/dev/null 2>&1 </dev/null; then
    echo "<the SANDBOX_HINT line, character for character>" >&2
fi
exit "$code"
```

  The script is no longer replaced by the exe, so say that in a short comment above the block (why `exec` is gone).
- [ ] **Step 4: Verify**: `cargo test -p noriba-gui --lib shell_integration`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`, and `sh -n crates/noriba-gui/src/shell_integration/bin/noriba-cli` (Git Bash) for the syntax.
- [ ] **Step 5: Commit, push, and post the review verdict to the PR.**
  Commit: `feat(cli): the WSL noriba-cli script prints the sandbox hint when no Windows program can start (#444)`

---

## Task 3: Documentation, skills and rules

**Files:**
- Modify: `docs/guide/en/sandbox.md`, `docs/guide/ja/sandbox.md` (§9 and §7.5: a row for the hint line; the intro's "failed with a permission error" bullet mentions the hint)
- Modify: `docs/guide/en/viewer.md`, `docs/guide/ja/viewer.md`, `docs/guide/en/messaging.md`, `docs/guide/ja/messaging.md` (the `cannot communicate with noriba` row: a `hint:` line may follow, with a link to the sandbox guide)
- Modify: `skills/noriba-viewer/SKILL.md`, `skills/noriba-messaging/SKILL.md`, `skills/noriba-terminal/SKILL.md`, `skills/noriba-list/SKILL.md` (the same row: "If a `noriba-cli: hint:` line about a sandbox follows, tell the user and give them the address in it.")
- Modify: `.agents/rules/invariants.md` (§2 "WSL Binary Command": the script no longer `exec`s, keeps the exit code and probes `--version` after a failure; §17: one bullet "Sandbox Hint (#444)" with the condition, the constant and "names no way out, asks for no retry")

- [ ] **Step 1:** Make the edits. The skills must not tell the agent to retry outside the sandbox or to stop retrying (spec §3.3).
- [ ] **Step 2:** Check that every link added resolves (anchors of `sandbox.md`), and that the en / ja guides stay in step.
- [ ] **Step 3: Commit and push.** Commit: `docs: describe the noriba-cli sandbox hint in the guides, skills and invariants (#444)`

Note for the release: `skills/` changed, so the dotfiles copy is synced at release time.

---

## Task 4: QA manifest

**Files:**
- Modify: `docs/qa/viewer.toml` (after `VIEW-081`; `introduced = "v1.0.1"`, provisional)

- [ ] **Step 1:** Add four items:
  - `VIEW-082` auto, both OSes: a permission error before the request was written adds the hint line after the error line, exit 1 (`a_permission_error_before_the_request_was_written_adds_the_sandbox_hint`, `the_os_errors_a_sandbox_returns_count_as_permission_errors`, `the_sandbox_hint_is_one_line_with_the_guide_address`).
  - `VIEW-083` auto, both OSes: other failures and an unanswered request get no hint (`other_failures_get_no_sandbox_hint`).
  - `VIEW-084` auto: the WSL script keeps the exit code and prints the hint only when the exe fails and `--version` cannot start (`tests` = the lib text test; `tests_macos` = the lib text test + the three tests of `wsl_cli_script_hint_unix`).
  - `VIEW-085` manual, Windows, `reason = "external-app"`, `recheck = "when-touched"`, `paths` = the script: in a real WSL distribution, a sandboxed agent's `noriba-cli msg status` shows WSL's error followed by the hint line; with no sandbox it prints the status and no hint.
- [ ] **Step 2: Verify**: `cargo xtask qa lint`.
- [ ] **Step 3: Commit and push.** Commit: `chore(qa): add the sandbox hint items (#444)`

---

## Task 5: Look task (real devices)

Nothing in the GUI changes; what a user sees is command output. Use copies only (a built `noriba-cli` copied to a scratch folder that is first on `PATH`; in WSL the script copy plus `NORIBA_CLI` pointing at the exe copy), in a scratch folder outside the repository, with the user's agent settings files untouched.

- [ ] **macOS** (needs the user's go-ahead to use the Mac terminal): `codex exec --skip-git-repo-check "Run: noriba-cli msg status"` in its default sandbox. Expected: the `Operation not permitted (os error 1)` line followed by the hint line. Also run the three `wsl_cli_script_hint_unix` tests and the `shell_integration_unix` tests there.
- [ ] **WSL, sandboxed**: Claude Code with `sandbox.enabled` and `allowUnsandboxedCommands: false` in the scratch project's settings. Expected: WSL's `UtilBindVsockAnyPort` error, then the hint line; exit code non-zero.
- [ ] **WSL, no sandbox**: `noriba-cli terminal close deadbeef00; echo exit=$?` prints `terminal not found` and `exit=1` with no hint; `noriba-cli msg status` prints the status with no extra delay; Ctrl+C during `sleep 30 | noriba-cli msg send --role x -` leaves no `sh` or `noriba-cli.exe` behind.
- [ ] **Windows**: Antigravity CLI with `--sandbox`. Expected: the `os error 5` line followed by the hint line.
- [ ] Post the results as a PR comment.

---

## Finish

- [ ] `cargo test -p noriba-gui --bin noriba-cli`, `cargo test -p noriba-gui --lib shell_integration`, `cargo test -p noriba-viewer`, `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`, `cargo xtask qa lint`.
- [ ] Security review against the six criteria above; post the verdict to the PR.
- [ ] `noriba-doc-sync`, then mark the PR ready for review.
