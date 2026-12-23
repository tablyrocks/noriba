# Panic Payload Redaction Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A panic message built at run time never reaches the log, the crash report or the fatal-error dialog; a compile-time message still does.

**Architecture:** The panic hook builds one `PanicSummary` (location + a `&'static str` message) from `PanicHookInfo` and gives only that value to the log line, the report and the dialog. The message comes from `recordable_message`, which keeps a `&'static str` payload, replaces a `String` payload with a fixed text and names any other payload as non-string. Only `summarize` and the standard hook (stderr) receive `PanicHookInfo`.

**Tech Stack:** Rust 1.98.1 (edition 2024), `std::panic`, `tracing` / `tracing-subscriber` (already dependencies of `noriba-gui`). No new dependency.

**Spec:** [`docs/superpowers/specs/2026-12-23-noriba-issue337-panic-payload-design.md`](../specs/2026-12-23-noriba-issue337-panic-payload-design.md)

**Security Review:** Required (Areas: crash diagnostics). Audit criteria, from spec §4:
1. The log line, the report and the dialog are built from one value; only `summarize` and the standard hook take `PanicHookInfo`.
2. Nothing of a `String` payload (not its length, not a prefix) is in any text made after withholding.
3. The log line does not use `%info`.
4. The marker string of the test is absent from the whole report JSON and from the dialog body.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77). `panic_hook.rs` is 414 lines now.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- Never `#[allow(dead_code)]`: a function is added in the task that first uses it.
- The report schema (`noriba-config`, `TriggerKind::RustPanic`) does not change.
- stderr keeps the full message (`default_hook(info)` stays as it is).
- Do not run binaries from `target/` directly; use `cargo test` / `cargo run`.
- The macOS tests cannot run on the Windows host: they are type-checked with `cargo check-mac` and run at Gate 1 of the next release.

## Look task
None. The dialog layout and wording do not change, and `--panic-test` panics with a literal, so its dialog reads as before. What the dialog shows for a run-time message is proved through the presenter seam in Task 3. The real dialogs stay covered by the manual items CRASH-016 / CRASH-017.

---

## Task 1: The recordable message

**Files:**
- Modify: `crates/noriba-gui/src/crash/panic_hook.rs`

**Interfaces:**
- Produces: `pub const WITHHELD_MESSAGE: &str`, `fn recordable_message(payload: &(dyn std::any::Any + Send)) -> &'static str` (replaces `extract_payload`).

- [ ] **Step 1: Write the failing tests** (in `mod tests` of `panic_hook.rs`)

```rust
const MARKER: &str = "MARKER-337-do-not-record";

fn payload_of(f: impl FnOnce() + std::panic::UnwindSafe) -> Box<dyn std::any::Any + Send> {
    std::panic::catch_unwind(f).expect_err("the closure panics")
}

#[test]
fn a_static_payload_is_recorded_and_a_string_payload_is_withheld() {
    let fixed: Box<dyn std::any::Any + Send> = Box::new("fixed text");
    assert_eq!(recordable_message(fixed.as_ref()), "fixed text");

    let built: Box<dyn std::any::Any + Send> = Box::new(format!("key={MARKER}"));
    let recorded = recordable_message(built.as_ref());
    assert_eq!(recorded, WITHHELD_MESSAGE);
    assert!(!recorded.contains(MARKER));

    let other: Box<dyn std::any::Any + Send> = Box::new(7u32);
    assert_eq!(recordable_message(other.as_ref()), "<non-string panic payload>");
}

#[test]
fn real_panics_with_a_literal_are_recorded_and_those_with_run_time_values_are_withheld() {
    let marker = String::from(MARKER);

    let literal = payload_of(|| panic!("a literal message"));
    assert_eq!(recordable_message(literal.as_ref()), "a literal message");

    let m = marker.clone();
    let formatted = payload_of(move || panic!("value: {m}"));
    assert_eq!(recordable_message(formatted.as_ref()), WITHHELD_MESSAGE);

    let m = marker.clone();
    let unwrapped = payload_of(move || {
        let r: Result<(), String> = Err(m);
        r.unwrap();
    });
    assert_eq!(recordable_message(unwrapped.as_ref()), WITHHELD_MESSAGE);

    let m = marker.clone();
    let compared = payload_of(move || assert_eq!(m, "other"));
    assert_eq!(recordable_message(compared.as_ref()), WITHHELD_MESSAGE);
}
```

- [ ] **Step 2: Run and watch them fail**

Run: `cargo test -p noriba-gui --lib crash::panic_hook::tests`
Expected: a compile error naming `recordable_message` and `WITHHELD_MESSAGE` (not found).

- [ ] **Step 3: Implement**

Replace `extract_payload` with:

```rust
/// Text recorded in place of a panic message that was built at run time (#337).
pub const WITHHELD_MESSAGE: &str = "<panic message withheld: it was built at run time>";

/// The part of a panic payload that may be recorded (#337): a `&'static str`
/// is a compile-time text and is kept; a `String` was built at run time and can
/// hold a secret, so it is withheld; anything else is named as a non-string payload.
fn recordable_message(payload: &(dyn std::any::Any + Send)) -> &'static str {
    if let Some(text) = payload.downcast_ref::<&'static str>() {
        text
    } else if payload.is::<String>() {
        WITHHELD_MESSAGE
    } else {
        "<non-string panic payload>"
    }
}
```

Point the three callers of `extract_payload(info)` at `recordable_message(info.payload())` (the report takes `.to_string()`; the two dialog calls take the `&str`).

- [ ] **Step 4: Run the tests and the checks**

Run: `cargo test -p noriba-gui --lib crash::panic_hook::tests`
Expected: all pass (the two new tests and the six existing ones).
Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`
Expected: exit 0, no warnings.

- [ ] **Step 5: Commit and create the draft PR**

Commit: `fix(crash): record only a static panic message in the report and the dialog (#337)`
Push: `git fetch && git push -u origin feature/issue-337-panic-payload`
Draft PR: `gh pr create --draft`, body starting with `Closes #337.`

---

## Task 2: One summary for the log, the report and the dialog

**Files:**
- Modify: `crates/noriba-gui/src/crash/panic_hook.rs`

**Interfaces:**
- Consumes: `recordable_message`, `WITHHELD_MESSAGE` (Task 1).
- Produces: `struct PanicSummary { location: Option<PanicLocation>, message: &'static str }`, `fn summarize(info: &PanicHookInfo) -> PanicSummary`, `fn location_text(location: Option<&PanicLocation>) -> String`, `fn log_panic(summary: &PanicSummary)`.

- [ ] **Step 1: Write the failing test**

```rust
#[derive(Clone, Default)]
struct LogBuffer(std::sync::Arc<Mutex<Vec<u8>>>);

impl std::io::Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_log_line_carries_the_location_and_the_recordable_message_only() {
    let buffer = LogBuffer::default();
    let writer = buffer.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let summary = PanicSummary {
        location: Some(PanicLocation {
            file: "src/app/mod.rs".into(),
            line: 10,
            column: 5,
        }),
        message: WITHHELD_MESSAGE,
    };
    tracing::subscriber::with_default(subscriber, || log_panic(&summary));
    let line = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    assert!(line.contains("noriba panicked"), "{line}");
    assert!(line.contains("src/app/mod.rs:10:5"), "{line}");
    assert!(line.contains(WITHHELD_MESSAGE), "{line}");

    assert_eq!(location_text(None), "<unknown location>");
}
```

- [ ] **Step 2: Run and watch it fail**

Run: `cargo test -p noriba-gui --lib crash::panic_hook::tests::the_log_line`
Expected: a compile error naming `PanicSummary`, `log_panic` and `location_text`.

- [ ] **Step 3: Implement**

```rust
/// What the hook records about a panic (#337): where it happened and the
/// recordable part of its message. The log line, the report and the dialog are
/// built from this value only; `PanicHookInfo` goes to `summarize` and to the
/// standard hook (stderr) and nowhere else.
struct PanicSummary {
    location: Option<PanicLocation>,
    message: &'static str,
}

fn summarize(info: &std::panic::PanicHookInfo) -> PanicSummary {
    PanicSummary {
        location: info.location().map(location_to_panic_location),
        message: recordable_message(info.payload()),
    }
}

/// `file:line:column` of the panic, or `<unknown location>`.
fn location_text(location: Option<&PanicLocation>) -> String {
    location
        .map(|l| format!("{}:{}:{}", l.file, l.line, l.column))
        .unwrap_or_else(|| "<unknown location>".to_string())
}

fn log_panic(summary: &PanicSummary) {
    tracing::error!(
        location = %location_text(summary.location.as_ref()),
        message = summary.message,
        "noriba panicked"
    );
}
```

Rewire the hook closure:
- first line after the claim: `let summary = summarize(info);`
- step 1: `log_panic(&summary);` (the `tracing::error!(panic = %info, ...)` line goes away)
- step 2: `TriggerKind::RustPanic { message: summary.message.to_string(), location: summary.location.clone(), backtrace: ... }`
- step 3: `default_hook(info);` unchanged
- step 4: the dialog takes `&summary`: `show_message_box_with_report_path(&summary, get_last_report_path())` on Windows; on macOS `fatal_error_message(&location_text(summary.location.as_ref()), summary.message, ...)`.
- `show_message_box_with_report_path` takes `summary: &PanicSummary` in place of `info`; `panic_location(info)` is removed (its job is `location_text`).

`PanicLocation` is `Clone`, so the report takes `summary.location.clone()`.

- [ ] **Step 4: Run the tests and the checks**

Run: `cargo test -p noriba-gui --lib crash::`
Expected: all pass.
Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`, `cargo clippy -p noriba-gui --all-targets -- -D warnings`
Expected: exit 0, no warnings. Then confirm by search that `info` appears in the hook closure only in `claim`-free lines `summarize(info)` and `default_hook(info)`: `grep -n "info" crates/noriba-gui/src/crash/panic_hook.rs`.

- [ ] **Step 5: Commit and push**

Commit: `fix(crash): build the panic log line, report and dialog from one summary without the run-time message (#337)`

---

## Task 3: The marker does not reach the report or the dialog

**Files:**
- Modify: `crates/noriba-gui/tests/crash_panic_dialog_windows.rs`
- Modify: `crates/noriba-gui/tests/crash_panic_dialog_macos.rs`

**Interfaces:**
- Consumes: `noriba_gui::crash::panic_hook::WITHHELD_MESSAGE` (Task 1), the hook (Task 2).

- [ ] **Step 1: Write the tests (Windows)**

In `crash_panic_dialog_windows.rs`:
- The existing child panics with `panic!("{PANIC_MESSAGE}")`, which is a formatted message. Change it to a literal so CRASH-002 keeps proving that a compile-time message is shown: `panic!("v0.4.17 CRASH-002 panic")`, with a comment that it must stay equal to `PANIC_MESSAGE`.
- Add an environment variable `NORIBA_CRASH_PANIC_MARKER`. When it is set, the child panics with `panic!("the passcode is {marker}")`, the marker read from the variable.
- Move the spawn-and-wait part of the existing test into a helper `run_child(dir, marker: Option<&str>) -> (ExitStatus, reports dir, dialog path)`, used by both tests.
- New test `a_panic_message_built_at_run_time_reaches_neither_the_report_nor_the_dialog`: run the child with the marker `MARKER-337-do-not-record`; assert exit code 1, exactly one report, the raw text of the report file (`std::fs::read_to_string(&pairs[0].json_path)`) does not contain the marker, the parsed trigger is `RustPanic` with `message == WITHHELD_MESSAGE`, the dialog body does not contain the marker and contains `Details: <panic message withheld: it was built at run time>`.

On macOS (`crash_panic_dialog_macos.rs`): the same marker variable in the child, and a new test `macos_panic_message_built_at_run_time_reaches_neither_the_report_nor_the_alert` with the same assertions. The existing child already panics with a literal and stays as it is.

- [ ] **Step 2: Prove the new test can fail**

The hook is already fixed by Tasks 1 and 2, so the new test passes at once. To see it fail for the right reason, change `recordable_message` locally so a `String` payload is recorded (leak it), run the Windows test, read the failure (the marker is found in the report), and undo the change. Do not commit the change. `git diff crates/noriba-gui/src` must be empty afterwards.

Run: `cargo test -p noriba-gui --test crash_panic_dialog_windows`
Expected with the local change: the new test FAILS on the marker in the report. Expected after undoing it: 3 passed (the child entry and the two tests).

- [ ] **Step 3: Checks**

Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`
Expected: exit 0, no warnings (this is the only check of the macOS test on this host).

- [ ] **Step 4: Commit, push and post the state to the PR**

Commit: `test(crash): prove a run-time panic message reaches neither the report nor the dialog (#337)`

---

## Task 4: QA manifest, invariants, threat model and ADR

**Files:**
- Modify: `docs/qa/crash-diagnostics.toml`
- Modify: `.agents/rules/invariants.md` (§15)
- Modify: `docs/security/threat-model.md` (the "Crash reports" bullet)
- Create: `docs/adr/0050-panic-hook-records-only-static-messages.md`
- Modify: `docs/adr/README.md` (index row), `docs/adr/0014-local-in-process-crash-diagnostics.md` (a "later changes" note)

- [ ] **Step 1: QA items** (`introduced = "v0.15.0"`, provisional like the other unreleased items)

- `CRASH-019`, os windows + macos, auto: "A panic message that is a compile-time text is recorded; one built at run time (a formatted panic, an unwrap of an Err, assert_eq) is replaced by a fixed text; a non-string payload is named as such". Tests: the two unit tests of Task 1.
- `CRASH-020`, os windows + macos, auto: "The panic log line carries the location and the recordable message". Test: the unit test of Task 2.
- `CRASH-021`, os windows, auto: "Windows: a panic message built at run time is in neither the report file nor the fatal-error dialog; both show the fixed text". Test: the new Windows test.
- `CRASH-022`, os macos, auto: the same for macOS with the new macOS test.
- CRASH-003's title says "the panic message"; change it to "the panic message (a literal)".

Run: `cargo xtask qa lint`
Expected: ok, 932 items.

- [ ] **Step 2: Invariants §15**

Add to "Crash Reporting & Handlers": the panic hook records a panic's location, backtrace and message only through `PanicSummary`; the message is `recordable_message` (`&'static str` kept, `String` withheld as `WITHHELD_MESSAGE`); never pass `PanicHookInfo` or a payload `String` to the log, the report or the dialog; stderr (the standard hook) is the only place with the full message (#337, ADR 0050).

- [ ] **Step 3: Threat model**

In the "Crash reports" bullet, add one sentence: a panic message built at run time is not written to the report, the log or the dialog; and name what is not covered (the minidump holds thread stacks; the panic location holds the build-time source path).

- [ ] **Step 4: ADR 0050** (English, the format of `docs/adr/README.md`)

Decision, the measured table of payload types, alternatives not chosen (no message at all; an opt-in setting for the full message; truncation; pattern-based scrubbing), known limits (`panic_any` with a leaked string, the minidump, the build-time path, stderr, `Option::expect("literal")` is withheld), the split of item 3 of the Issue. Write "the maintainer chose" for the choices of 2026-12-23. Add the index row and the note on ADR 0014.

- [ ] **Step 5: Commit and push**

Commit: `docs: record the panic message rule in the QA manifest, the invariants, the threat model and ADR 0050 (#337)`

---

## Task 5: Whole-branch checks and review

- [ ] **Step 1: Checks**

Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`, `cargo clippy --workspace --all-targets -- -D warnings`
Run: `cargo test -p noriba-gui --lib crash::` and `cargo test -p noriba-gui --test crash_panic_dialog_windows --test crash_writer --test crash_cli --test crash_action_history_report --test startup_detect --test crash_seh_windows`
Run: `cargo xtask qa lint`
Expected: all exit 0; no failed test.

- [ ] **Step 2: One fresh review of the whole branch**, with the four audit criteria of the Security Review above and the Review Focus below. Post the verdict to the PR.

- [ ] **Step 3: Mark the PR ready** after the fixes.

## Review Focus

- Any other place that formats a panic payload into a log or a file outside the hook: search the workspace for `payload()`, `downcast_ref::<String>`, `PanicHookInfo`, and for `join()` errors logged with `{:?}`.
- Integration tests that match a panic message in a report or a dialog: `crates/noriba-gui/tests/crash_*.rs`, `startup_detect.rs`, and the macOS signal test that reads stderr (`crash_signal_unix.rs`), which must still see the full message on stderr.
- `crash/cli.rs` and `crash/startup_detect.rs` print the stored `message`: they need no change, but confirm they only ever read the report.
- The hook's order of steps and the `CRASH_ONCE` / `claim_crash_in_progress` handling are unchanged.
