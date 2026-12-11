# SDD Rehearsal (`noriba-cli demo sdd`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship `noriba-cli demo sdd`, which rehearses the SDD terminal flow (open, send, reply, fix loop, close) against the running noriba with a controller tab and deterministic fake agents, as a `--check` (exit code + JSON) and as a paced demo.

**Architecture:** Everything lives in the `noriba-cli` bin under a new `demo/` module, except the sender-header parser, which goes to the pure `noriba-messaging` crate. The entry command opens a controller tab (`--role demo-controller --close-on-exit`) running `noriba-cli demo controller`; the controller opens fake agent tabs running `noriba-cli demo agent`, exchanges SDD status messages with them, closes them and writes `result.json` into a private run directory that the entry command waits for. Every noriba operation inside the demo is a child process of the CLI's own executable (`<exe> terminal open ...`, `<exe> msg send ...`), so the demo depends only on CLI-visible behaviour (exit codes and stdout), never on IPC types.

**Tech Stack:** Rust 1.98.1, `noriba-gui` bin `noriba-cli`, `noriba-messaging`, `serde_json`, `uuid`, `windows` 0.62.2 (`Win32_System_Console`, already enabled), `libc` (unix, already a dependency). No new dependencies.

**Spec:** [`docs/superpowers/specs/2026-12-11-noriba-issue370-sdd-rehearsal-design.md`](../specs/2026-12-11-noriba-issue370-sdd-rehearsal-design.md)

**Issue:** #370 (branch `feature/issue-370-sdd-rehearsal`)

**Security Review:** Required (Areas: PTY/Shell — tab commands built from `current_exe()` and fixed arguments, paths with spaces / quotes; local files — run directory created with an unguessable name and `create_new`, no symlink following, only embedded text written; messaging — delivered text parsed by the fake agents and the controller, replies only to the controller / only accepted from opened TIDs, control characters stripped before display). Audit criteria: spec §4.

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending with `(#370)`; English comments; preserve every existing comment.
- Source file size limit: ~1,000 lines (#77). `args.rs` (606) and `main.rs` (491) get only a few dispatch lines.
- `cargo check-win`, `cargo check-mac`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` pass with zero warnings after every task.
- Hermetic tests: no real noriba, no network, temp dirs only. Logic that drives noriba is tested through the `CliRunner` trait with a scripted fake.
- **No dependency on other Issues** (spec header): treat any non-zero `noriba-cli` exit code as failure and never resend; read only the `ID` column of `msg list` (the first whitespace field that parses as a UUID); pass noriba's error text through unchanged.
- Files are LF. Do not write files with Python `write_text` / heredocs that produce CRLF.

## Refinements to the spec recorded here

| # | Spec | Plan | Why |
|---|---|---|---|
| R1 | §5.4: the agent replies by calling the IPC directly, no child process | Controller and agent run every noriba operation as a child process of `current_exe()` and judge it by exit code / stdout (`CliRunner`) | The IPC response shape and the `msg send` exit-code rules are internal and changing (#357 adds `targets` and exit 3). The child process uses whatever rules the shipped CLI has, which is exactly the spec's "CLI-visible behaviour only" principle; it also makes the logic testable with a fake runner |
| R2 | §5.2: Ctrl+C on the entry command closes the tabs and exits 130 | The entry command installs a console control handler (Windows `SetConsoleCtrlHandler`, unix `sigaction(SIGINT)`) that sets an `AtomicBool` checked by its wait loop | Without a handler the default action kills the process before cleanup |
| R3 | §5.6: separate bracketed-paste and line fallbacks | One reader: bytes inside `ESC[200~`…`ESC[201~` are taken verbatim; outside a paste, `\r` ends the message; the message counts only if it starts with the header prefix | noriba keeps `\n` in a delivered text and sends Enter as a separate `\r` (`app/input/dnd.rs` `paste_into`, `deliveries.rs`), so one rule covers both bracketed and plain delivery |

---

## Phase 1: Foundations and the T1 check

### Task 1: `paste_reader` — the delivered-message state machine

**Files:**
- Create: `crates/noriba-gui/src/bin/noriba-cli/demo/mod.rs`
- Create: `crates/noriba-gui/src/bin/noriba-cli/demo/paste_reader.rs` (+ `#[cfg(test)] mod tests` in `demo/paste_reader/tests.rs`)
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs` (`mod demo;` only)

**Interfaces:**
- Produces:
  ```rust
  pub(crate) const MAX_MESSAGE_BYTES: usize = 256 * 1024;
  #[derive(Debug, PartialEq, Eq)]
  pub(crate) enum InputEvent {
      /// A delivered message: the text from the header line on, `\r` excluded.
      Message(String),
      /// Ctrl+C (0x03) outside a paste.
      Interrupt,
      /// A message larger than MAX_MESSAGE_BYTES was dropped.
      Oversized,
  }
  pub(crate) struct PasteReader { /* in_paste, buf, marker matcher, overflowed */ }
  impl PasteReader {
      pub(crate) fn new() -> Self;
      pub(crate) fn feed(&mut self, bytes: &[u8]) -> Vec<InputEvent>;
  }
  ```
- Rules: markers `ESC[200~` / `ESC[201~` may be split across `feed` calls; inside a paste every byte (including `\r`, `\n`, 0x03) is content; outside, `\r` ends the current text, which becomes `Message` only if it starts with `[noriba msg from ` (`SENDER_HEADER_PREFIX`), else it is dropped; 0x03 outside a paste yields `Interrupt` and clears the buffer; invalid UTF-8 is replaced lossily; on overflow the text is dropped until the next `\r` and `Oversized` is emitted once; a paste start outside a paste begins a fresh message, clearing buffered text and the overflow state (quality review F1: a stray key or an Enter-less delivery must not corrupt the next message); Ctrl+C abandons an overflowed message.

- [x] **Step 1: Write failing tests** in `demo/paste_reader/tests.rs`:
  - `a_bracketed_delivery_then_enter_is_one_message` (`b"\x1b[200~[noriba msg from w@h id]\nhi\x1b[201~\r"` -> `[Message("[noriba msg from w@h id]\nhi")]`)
  - `markers_split_across_reads_are_still_recognized` (feed byte by byte)
  - `two_deliveries_in_one_read_are_two_messages`
  - `a_carriage_return_inside_the_paste_is_content`
  - `a_plain_delivery_without_markers_ends_at_the_carriage_return` (R3)
  - `text_without_the_header_is_ignored`
  - `ctrl_c_outside_a_paste_interrupts_and_inside_is_content`
  - `an_oversized_message_is_dropped_once_and_the_next_one_arrives`
  - `no_enter_yet_means_no_message` (paste closed, no `\r`)
- [x] **Step 2: Run** `cargo test -p noriba-gui --bin noriba-cli demo::paste_reader` — expect compile failure / failures.
- [x] **Step 3: Implement** `PasteReader` (byte-level matcher with a small pending-marker buffer).
- [x] **Step 4: Run tests**, `cargo check-win`, `cargo check-mac`, clippy, fmt.
- [x] **Step 5: Commit and create the draft PR**
  Commit: `feat(cli): add the delivered-message reader for the SDD rehearsal (#370)`
  Push: `git fetch && git push -u origin feature/issue-370-sdd-rehearsal`
  Draft PR: `gh pr create --draft --title "Tooling: noriba-cli demo sdd, an SDD terminal-flow rehearsal and demo" --body "Closes #370. ..."` (body: spec and plan links, Security Review: Required with the areas above, a task checklist).

### Task 2: raw console input and the T1 check on real noriba

**Files:**
- Create: `demo/raw_input.rs` (common API), `demo/raw_input/windows.rs`, `demo/raw_input/unix.rs`
- Create: `demo/inbox.rs` (reader thread: stdin bytes -> `PasteReader` -> `mpsc::Receiver<InputEvent>`)
- Create: `demo/probe.rs` (temporary receive-only loop, removed in Task 8)
- Modify: `args.rs` (one arm `[Some("demo"), Some("probe")]` behind `#[cfg(debug_assertions)]`), `main.rs` (dispatch `Cli::DemoProbe` right after the `NORIBA_TERMINAL_ID` / `NORIBA_IPC` check, before an `IpcRequest` is built)

**Interfaces:**
- Produces:
  ```rust
  /// Restores the console / termios state and turns bracketed paste off on drop.
  pub(crate) struct RawInputGuard { /* saved modes */ }
  pub(crate) fn enter_raw_input() -> std::io::Result<RawInputGuard>; // also writes ESC[?2004h
  pub(crate) fn spawn_inbox() -> std::sync::mpsc::Receiver<InputEvent>;
  ```
- Windows: input mode `(old & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT)) | ENABLE_VIRTUAL_TERMINAL_INPUT`; output mode `| ENABLE_VIRTUAL_TERMINAL_PROCESSING`.
- unix: clear `ICANON | ECHO | ISIG | IEXTEN` in `c_lflag`, clear `ICRNL | IXON` in `c_iflag` (so `\r` stays `\r`), `VMIN = 1`, `VTIME = 0`.

- [x] **Step 1: Write failing tests**: `inbox` over an in-memory reader (`spawn_inbox_from(reader)`) yields the events of Task 1; `RawInputGuard` construction is not unit tested (OS state).
- [x] **Step 2: Run** — expect failures.
- [x] **Step 3: Implement** raw input, inbox and the debug-only `noriba-cli demo probe`, which enters raw input, prints `probe: waiting`, and prints each `InputEvent` as one line (control characters escaped) until `Interrupt`.
- [x] **Step 4: T1 — verify on real noriba (Windows and macOS)**, in a project with a passcode:
  1. `TID=$(noriba-cli terminal open --role probe -- <debug noriba-cli> demo probe)`
  2. `noriba-cli msg send "$TID" "hello"` and a two-line message from a file.
  3. Expect: the send is not lost (held until the probe printed and went quiet), each message is printed once with its header and its inner newline, no stray echo.
  4. Repeat from a WSL tab (Windows) and a path containing a space.
  Record the outcome in this plan under "T1 result". If `ESC[200~` does not reach the child, R3's plain path must still pass; if `\r` arrives as `\n`, fix the mode flags before going on.
- [x] **Step 5: Commit, push, post the T1 result and review verdict to the PR**
  Commit: `feat(cli): read delivered messages in raw console mode (#370)`

**T1 result (Windows, 2026-12-11):** passed. A probe opened with `terminal open --role probe -- pwsh -NoProfile -Command "$env:NORIBA_DEMO_PROBE_LOG='<log>'; & '<exe>' demo probe"` received `hello` and a two-line message once each, header intact, inner `\n` kept; the bracketed-paste markers and the separate `\r` reach the child through ConPTY. A `--no-enter` delivery followed by a normal one yields only the second (Task 1 paste-start rule, confirmed live). Re-run by the controller on `b30fe178` and `dcf0445d`. A probe inside a `--shell wsl` tab is not a design case (tabs always open with `--shell powershell`, spec §5.2); the WSL invoking side and the macOS termios path are checked in Task 14.

**Windows stdin facts learned in review (apply in Tasks 8, 11, 13):** std strips a trailing Ctrl+Z from every console read, and a lost console reads as `Ok(0)`, never as an error; so `spawn_inbox` retries an empty read only while `GetConsoleMode` on stdin still succeeds (`ZeroRead::RetryWhile`). Read stdin through one inbox per process only (the reader thread holds std's stdin lock). Never redirect the demo's stdout (`ESC[?2004h` must reach the terminal). Exit paths that skip `Drop` (Ctrl+Break, closing the window, SIGTERM / SIGHUP) leave the console raw: install handlers where a command returns to an interactive shell (R2).

### Task 3: `parse_sender_header` in `noriba-messaging`

**Files:**
- Create: `crates/noriba-messaging/src/header.rs`
- Modify: `crates/noriba-messaging/src/lib.rs` (`pub mod header;`)
- Modify: `crates/noriba-gui/src/messaging/sender_header.rs` (round-trip test only)

**Interfaces:**
- Produces:
  ```rust
  pub const SENDER_HEADER_PREFIX: &str = "[noriba msg from ";
  #[derive(Debug, PartialEq, Eq)]
  pub struct SenderHeader { pub role: Option<String>, pub host: Option<String>, pub id: Option<String> }
  /// Parses `[noriba msg from <role>@<host> <id>]`; `-` becomes None. None when the line is not a header.
  pub fn parse_sender_header(line: &str) -> Option<SenderHeader>;
  ```
- `noriba-gui`'s `SENDER_HEADER_PREFIX` stays where it is (public API); its test asserts it equals the new constant.

- [x] **Step 1: Failing tests** in `header.rs`: joined sender, dashes become `None`, a line without the prefix or without `]` is `None`, a role containing `@` is rejected (`validate_role` forbids it). In `sender_header.rs`: `parse_sender_header(&format_sender_header(h, Some(ID), Some(r)))` round-trips for the existing test inputs, and the two prefix constants are equal.
- [x] **Step 2: Run** `cargo test -p noriba-messaging header` and `cargo test -p noriba-gui sender_header` — expect failures.
- [x] **Step 3: Implement** (strip prefix, strip trailing `]`, `rsplit_once(' ')` for the id, `split_once('@')` for role / host).
- [x] **Step 4: Run tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(messaging): parse the sender header line (#370)`

### Task 4: `demo/message.rs` — the `demo:` line and the status lines

**Files:**
- Create: `demo/message.rs` (+ tests)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub(crate) enum DemoRequest { Task { task: String }, Fix { task: String, round: u32 }, Review { task: String, round: u32 } }
  pub(crate) fn render_request(req: &DemoRequest) -> String;          // human lines + trailing `demo: kind=... task=... [round=...]`
  pub(crate) fn parse_request(body: &str) -> Option<DemoRequest>;     // reads the last line starting with `demo: `
  pub(crate) fn ready_status(task: &str, attempt: u32) -> String;     // `Status: READY_FOR_REVIEW - demo-1 (attempt 1)`
  pub(crate) fn review_status(task: &str, round: u32) -> String;      // round 1 CHANGES_REQUESTED (Spec, Round 1), else PASS - demo-1 (Spec)
  /// Splits a delivered message into its header and body.
  pub(crate) fn split_delivery(text: &str) -> Option<(noriba_messaging::header::SenderHeader, &str)>;
  /// Display-safe text: control characters other than `\n` removed, at most `max_lines` lines.
  pub(crate) fn display_safe(text: &str, max_lines: usize) -> String;
  ```

- [x] **Step 1: Failing tests**: render/parse round trip for the three kinds; unknown kind / missing fields / non-numeric round -> `None`; the status strings match spec §5.5 exactly; `split_delivery` on a Task 1 message; `display_safe` drops `ESC`, `BEL`, C1 and caps lines.
- [x] **Step 2: Run** — failures. **Step 3: Implement.** **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): add the SDD rehearsal message formats (#370)`

### Task 5: `CliRunner` — noriba operations as child processes (R1)

**Files:**
- Create: `demo/cli_ops.rs` (+ tests)

**Interfaces:**
- Produces:
  ```rust
  pub(crate) struct CliOutput { pub code: i32, pub stdout: String, pub stderr: String }
  pub(crate) trait CliRunner { fn run(&self, args: &[String], stdin: Option<&str>) -> CliOutput; }
  pub(crate) struct ProcessRunner { exe: std::path::PathBuf }          // current_exe(), env inherited
  pub(crate) struct OpenSpec { pub role: String, pub background: bool, pub command: Vec<String> }
  pub(crate) fn native_shell() -> &'static str;                         // "powershell" on Windows, "login" elsewhere
  pub(crate) fn open_terminal(r: &dyn CliRunner, spec: &OpenSpec) -> Result<String, String>;   // TID; uses --close-on-exit --shell native_shell()
  pub(crate) fn close_terminal(r: &dyn CliRunner, tid: &str) -> CloseOutcome;                 // Closed | AlreadyGone | Failed(String)
  pub(crate) fn send(r: &dyn CliRunner, tid: &str, text: &str) -> Result<(), String>;        // text on stdin with `-`; Err on ANY non-zero code
  pub(crate) fn listed_ids(r: &dyn CliRunner) -> Result<Vec<String>, String>;                 // first field that parses as a UUID, per line
  pub(crate) fn messaging_ready(r: &dyn CliRunner) -> Result<(), String>;                     // `msg status`: Err(stderr verbatim) on non-zero
  ```
- `send` passes the text on stdin (`msg send <TID> -`) so no length or quoting limit applies; it never retries.
- `CloseOutcome::AlreadyGone` when stderr contains `terminal not found` (the only error text the demo interprets, spec §5.3 step 12 and SDD skill).

- [x] **Step 1: Failing tests** with a `FakeRunner` (queue of expected args -> scripted `CliOutput`): exact argv of `open_terminal` (`terminal open --role demo-worker --close-on-exit --shell <native> [--background] -- <cmd...>`), trailing newline trimmed from the TID, a non-zero code returns stderr; `send` fails on codes 1, 2, 3 and 7 and is called once; `listed_ids` ignores the header, the dashes, a `*`-marked HOST and footer lines; `close_terminal` maps `terminal not found`.
- [x] **Step 2: Run** — failures. **Step 3: Implement** (`ProcessRunner` uses `std::process::Command`, stdin piped only when given). **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): run noriba operations of the rehearsal through the CLI itself (#370)`

## Phase 2: Commands, agent and controller

### Task 6: the `demo` group in the command table

**Files:**
- Create: `usage/demo.rs`
- Modify: `usage/mod.rs` (`Group::Demo`, `hidden: bool` on `CommandSpec`, `table()` chain, renderers skip hidden rows), `usage/{view,msg,terminal,list}.rs` (`hidden: false` on every row), `usage/tests.rs` (`GROUPS` gains `Demo`)

**Interfaces:**
- Produces: rows `demo sdd` (visible; flags `--check`, `--json`, `--timeout <SECS>`; exit `0 rehearsal passed, 1 a step failed or timed out, 2 usage error or messaging unavailable, 130 interrupted`), `demo controller` and `demo agent` (hidden; flags as spec §5.1).

- [x] **Step 1: Failing tests**: `--help` lists `demo sdd` and its summary; neither `--help` nor `demo --help` mentions `controller` or `agent`; `render_command` of a hidden row still renders (for `demo agent --help`); every existing help test passes for the new group.
- [x] **Step 2: Run** `cargo test -p noriba-gui --bin noriba-cli usage` — failures. **Step 3: Implement.** **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): add the demo command group with hidden internal rows (#370)`

### Task 7: parse `demo sdd / controller / agent` and dispatch

**Files:**
- Create: `args/demo.rs` (+ tests in `args/demo_tests.rs`)
- Modify: `args.rs` (`Cli::DemoSdd { check, json, timeout_secs }`, `Cli::DemoController { run_dir, origin, check }`, `Cli::DemoAgent { kind, run_dir, controller, check }`, `[Some("demo"), ..]` arms, remove the Task 2 probe arm), `main.rs` (after the env check: `Cli::Demo*` -> `return demo::run(cli, &terminal)`), `demo/mod.rs` (`pub(crate) fn run(cli: Cli, terminal: &str) -> ExitCode`, stubs returning 1)

**Interfaces:**
- Produces: `pub(crate) enum AgentKind { Worker, Reviewer }`; `--timeout` accepts 10..=600 (default 120); `--run-dir`, `--origin`, `--controller`, `--kind` required on the hidden commands (usage error 2 otherwise); `--json` is a declared flag of `demo sdd` (so the tokenizer's "not implemented yet" path is not hit).

- [x] **Step 1: Failing tests**: each form parses; missing required flags, `--timeout 5`, `--timeout 601`, `--kind boss` are usage errors; bare `demo` lists its visible children; `demo --help` is the group help.
- [x] **Step 2: Run** — failures. **Step 3: Implement.** **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): parse the demo commands (#370)`

### Task 8: the fake agent

**Files:**
- Create: `demo/agent.rs` (+ tests), `demo/show.rs` (colours, spinner, step lines; display only)
- Delete: `demo/probe.rs`

**Interfaces:**
- Consumes: `InputEvent` stream (Task 2), `split_delivery` / `parse_request` / statuses (Task 4), `CliRunner::send` / `listed_ids` (Task 5).
- Produces:
  ```rust
  pub(crate) struct AgentConfig { pub kind: AgentKind, pub controller: String, pub paced: bool, pub idle_limit: Duration }
  /// Pure decision for one delivered message.
  pub(crate) enum AgentAction { Reply(String), Ignore(&'static str) }
  pub(crate) struct AgentState { attempts: u32 }
  impl AgentState { pub(crate) fn on_message(&mut self, cfg: &AgentConfig, text: &str) -> AgentAction; }
  pub(crate) fn run_agent(cfg: AgentConfig, inbox: Receiver<InputEvent>, runner: &dyn CliRunner, out: &mut dyn Write) -> ExitCode;
  ```
- Rules (spec §5.4): reply only when the header id equals `cfg.controller` (else `Ignore("not from the controller")`); worker counts `Task`/`Fix` requests into `attempt`; reviewer answers by round; unparsable body -> `Ignore("no demo line")`; a failed send is shown and never retried; exits on `Interrupt`, after `idle_limit` (120 s) without a message, or when `listed_ids` no longer contains the controller (checked every 5 s).

- [x] **Step 1: Failing tests** on `AgentState::on_message` (worker attempt 1 then 2, reviewer round 1 / 2, foreign sender ignored, missing demo line ignored) and on `run_agent` with a channel inbox and `FakeRunner` (one reply per accepted message, exit on idle limit with a short `idle_limit`, exit when the controller disappears).
- [x] **Step 2: Run** — failures. **Step 3: Implement** (`run` for `Cli::DemoAgent` enters raw input, prints `[demo-worker] waiting for a message...`, then `run_agent`). **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): add the fake SDD agent (#370)`

### Task 9: the scenario state machine

**Files:**
- Create: `demo/scenario.rs` (+ `demo/scenario/tests.rs`)

**Interfaces:**
- Produces:
  ```rust
  pub(crate) enum StepName { OpenWorker, SendTask, WorkerReady1, OpenReviewer1, Review1, CloseReviewer1, SendFix, WorkerReady2, OpenReviewer2, Review2, CloseAll, CloseAgain }
  pub(crate) struct StepResult { pub name: StepName, pub ok: bool, pub ms: u64, pub detail: String }
  /// The effects the scenario needs; the controller implements it over CliRunner + inbox, tests over fakes.
  pub(crate) trait Stage {
      fn open(&mut self, role: &str) -> Result<String, String>;
      fn send(&mut self, tid: &str, req: &DemoRequest) -> Result<(), String>;
      fn await_reply(&mut self, from: &str, timeout: Duration) -> Result<String, String>; // body of the next message whose header id == from
      fn close(&mut self, tid: &str) -> CloseOutcome;
      fn wait_unlisted(&mut self, tids: &[&str], timeout: Duration) -> Result<(), String>;
      fn before_step(&mut self, step: StepName); // demo pacing / sidebar update; no-op in check mode
  }
  pub(crate) struct Outcome { pub steps: Vec<StepResult>, pub open_tids: Vec<String> }
  pub(crate) fn run_scenario(stage: &mut dyn Stage) -> Outcome;
  ```
- Rules: the 12 steps and success conditions of spec §5.3; reply timeout 30 s, unlist timeout 5 s; a reply from a TID the scenario did not open is ignored by `await_reply` (spec §4); stop at the first failed step; `open_tids` lists every TID still open (for cleanup by the caller); step 9 fails if the new reviewer TID equals reviewer 1's; step 12 passes only on `CloseOutcome::AlreadyGone`.

- [x] **Step 1: Failing tests** with a scripted `FakeStage`: the happy path yields 12 ok steps and no open TIDs; a wrong status at step 3 stops with `open_tids == [worker]`; a timeout at step 5 leaves `[worker, reviewer1]`; a send failure (any non-zero code) is not retried; step 12 with `Closed` fails; `before_step` is called once per step in order.
- [x] **Step 2: Run** — failures. **Step 3: Implement.** **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): add the SDD rehearsal scenario (#370)`

### Task 10: result JSON and the summary

**Files:**
- Create: `demo/report.rs` (+ tests)

**Interfaces:**
- Produces (as built, after review): `RunResult::new(mode: Mode, steps: &[StepResult], elapsed: Duration, error: Option<&str>, run_dir: Option<&Path>) -> RunResult` (the one place that decides `ok` = non-empty, all ok, no error; keeps `run_dir` only when not ok), `pub(crate) fn result_json(&RunResult) -> serde_json::Value` (schema of spec §5.7, `schema: 1`, `noriba_cli: env!("CARGO_PKG_VERSION")`, `os: std::env::consts::OS`, `ok` written as it is), `pub(crate) fn summary(&RunResult) -> String` (one line per step, `ok` / `FAILED`, an `error` line, then `PASS` / `FAIL` following `ok`; every string through `display_safe`), `pub(crate) fn parse_result(text: &str) -> Result<RunResult, String>` (for the entry command; hand-written, refuses schema != 1 and missing or mistyped fields).

- [x] **Step 1: Failing tests**: field names and types, `ok == steps.all(ok) && error.is_none()`, `run_dir` only when given, summary lines, `parse_result` round trip and refusal of `schema != 1`.
- [x] **Step 2: Run** — failures. **Step 3: Implement.** **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): add the rehearsal result report (#370)`

### Task 11: the controller

**Files:**
- Create: `demo/controller.rs` (+ tests), `demo/run_dir.rs` (+ tests)

**Interfaces:**
- Consumes: Tasks 2, 5, 8 (`show`), 9, 10.
- Produces:
  ```rust
  pub(crate) struct RunDir { path: PathBuf }
  impl RunDir {
      pub(crate) fn create(base: &Path) -> io::Result<RunDir>;          // noriba-demo-<uuid v4>, create_dir (fails if it exists)
      pub(crate) fn open_existing(path: &Path) -> io::Result<RunDir>;   // refuses a symlink (symlink_metadata)
      pub(crate) fn register(&self, tid: &str, role: &str) -> io::Result<()>;   // terminals.txt
      pub(crate) fn unregister(&self, tid: &str) -> io::Result<()>;
      pub(crate) fn registered(&self) -> io::Result<Vec<String>>;
      pub(crate) fn log(&self, line: &str) -> io::Result<()>;            // controller.log
      pub(crate) fn write_result(&self, json: &serde_json::Value) -> io::Result<()>;  // result.json.tmp then rename
      pub(crate) fn remove(self) -> io::Result<()>;
  }
  pub(crate) fn run_controller(dir: RunDir, origin: &str, check: bool, runner: &dyn CliRunner, inbox: Receiver<InputEvent>, out: &mut dyn Write) -> ExitCode;
  ```
- `CliStage` implements `Stage`: `open` builds the agent command `[<exe>, "demo", "agent", "--kind", k, "--run-dir", dir, "--controller", <own TID from NORIBA_TERMINAL_ID>, ("--check")]`, opens it (`background = check`) and registers it; `close` unregisters on `Closed` / `AlreadyGone`; messages from unknown senders are logged and dropped.
- After the scenario: close every `open_tids` entry, write `result.json` (atomic rename), and in demo mode print the summary and wait for Enter (or `Interrupt`) before exiting; exit 0 / 1.

- [x] **Step 1: Failing tests**: `RunDir` (create twice with the same name fails, `open_existing` refuses a symlink on unix, register / unregister / registered, atomic result); `run_controller` with `FakeRunner` + channel inbox driving the happy path and a failing path (result written, every opened TID closed, registry empty).
- [x] **Step 2: Run** — failures. **Step 3: Implement.** **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): add the rehearsal controller (#370)`

### Task 12: demo presentation (sidebar list, viewer, pacing)

**Files:**
- Modify: `demo/show.rs`, `demo/controller.rs` (`before_step` in demo mode)
- Create: `demo/assets/intro.md` (embedded with `include_str!`; English; CLI-visible behaviour only, no transport or crypto claims — spec §5.8)

**Interfaces:**
- Produces: `pub(crate) fn progress_rows(current: usize, results: &[StepResult]) -> String` (`list set` stdin: one `[x] ` / `[>] ` / `[ ] ` / `[!] ` row per step, no TAB, so `--display-only` rows have no target), `pub(crate) fn section_for(step: StepName) -> Option<&'static str>` (the heading `view find` jumps to).
- Demo `before_step`: `list set --title "noriba SDD demo" --display-only` with `progress_rows`, `view find "<heading>"` when `section_for` is `Some`, then sleep 1.5 s. At start: write `intro.md` into the run dir and `view open` it. Failures of these display calls are logged and never fail the scenario.

- [x] **Step 1: Failing tests**: `progress_rows` markers for before / current / passed / failed; every `section_for` heading exists in `intro.md`; the asset contains none of `mDNS`, `TCP`, `CPace`, `encrypt` (spec §5.8).
- [x] **Step 2: Run** — failures. **Step 3: Implement.** **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): show the rehearsal progress in the sidebar list and the viewer (#370)`

### Task 13: the entry command `demo sdd`

**Files:**
- Create: `demo/entry.rs` (+ tests), `demo/interrupt.rs` (R2; `windows.rs` / `unix.rs` inside)
- Modify: `crates/noriba-gui/tests/noriba_cli.rs` (or a new `tests/noriba_cli_demo.rs` if the file would pass ~1,000 lines)

**Interfaces:**
- Consumes: Tasks 5, 10, 11.
- Produces: `pub(crate) fn run_entry(check: bool, json: bool, timeout: Duration, origin: &str, runner: &dyn CliRunner, out, err) -> ExitCode`; `pub(crate) fn install_interrupt_flag() -> &'static AtomicBool`.
- Flow (spec §5.2): `messaging_ready` (on Err: print noriba's text verbatim, then `noriba-cli: demo sdd needs messaging for this project (set a passcode in the project settings)`, exit 2) -> `RunDir::create(std::env::temp_dir())` -> open the controller (`--role demo-controller`, background = check, command `[<exe>, "demo", "controller", "--run-dir", dir, "--origin", origin, ("--check")]`), register its TID -> poll `result.json` every 200 ms, echoing new `controller.log` lines in demo mode -> on result: print summary (or JSON with `--json`), remove the run dir on success, keep it and name it on failure, exit 0 / 1 -> on timeout or interrupt: close every registered TID in reverse (`AlreadyGone` is fine), exit 1 / 130.

- [x] **Step 1: Failing tests**
  - Unit (`FakeRunner`, temp base dir, a fake controller thread that writes `result.json`): success path removes the run dir and exits 0; failure keeps it and exits 1; timeout closes `[agent, controller]` in reverse and exits 1; the interrupt flag closes and exits 130; messaging not ready exits 2 with the verbatim text first.
  - Integration (`tests/noriba_cli.rs` style, real binary + in-process `IpcServer`): `demo sdd --check` answered `msg status` with an error -> exit 2, stderr contains that error and the hint, no `TerminalOpen` request arrives; answered ok -> the next request is `TerminalOpen` with `role == Some("demo-controller")`, `close_on_exit`, `background`, `shell == Some(native)`, and `command[1..4] == ["demo", "controller", "--run-dir"]` (then answer an error to end the run, exit 1).
- [x] **Step 2: Run** — failures. **Step 3: Implement.** **Step 4: Tests and checks.**
- [x] **Step 5: Commit, push, post review.** Commit: `feat(cli): add noriba-cli demo sdd (#370)`

## Phase 3: Verification on real noriba, docs, QA

### Task 14: end-to-end on Windows and macOS

- [x] (Windows done 2026-12-12; the macOS run was skipped by the user's decision, no Mac at hand) Run every manual case of spec §6 on Windows (this PC) and macOS (the Mac over the messaging bus or by hand): `--check --json` (exit 0, 12 ok steps, no tab left, the invoking terminal's `msg status` unchanged), demo mode (tabs, sidebar, viewer, coloured agents, Enter closes), no passcode (2, no tab), Ctrl+C (all closed, 130), from WSL (0), install path with a space (0). Also run the rehearsal 10 times in a row with `--check` and record the elapsed times (flakiness budget: 10/10 pass).
- [x] Fix what fails with a failing test first (superpowers:systematic-debugging).
- [x] Post the results table to the PR. Commit fixes as `fix(cli): ... (#370)`.

### Task 15: QA manifest, docs, skill and ADR

**Files:**
- Modify: `docs/qa/messaging.toml` (auto items for Tasks 1, 3–13 with `noriba-gui[bin:noriba-cli]::demo::...`, `noriba-messaging[lib]::header::tests::...`, `noriba-gui[test:noriba_cli]::...`; manual items for the six cases of spec §6, `reason = "other"`, `recheck = "when-touched"`, paths of spec §6)
- Modify: `docs/guide/en/messaging.md`, `docs/guide/ja/messaging.md` ("Rehearse the workflow" / 「ワークフローのリハーサル」), `README.md`, `README.ja.md` (one paragraph in Terminal messaging)
- Modify: `skills/noriba-subagent-driven-development/SKILL.md` (Phase 0: run `noriba-cli demo sdd --check` before the first task; on failure stop and tell the human partner), then `cargo xtask sync-skills` if the skill copies need it
- Create: `docs/adr/<next free number>-noriba-cli-ships-an-sdd-rehearsal.md` (number re-checked against main right before writing and before marking the PR ready), add it to `docs/adr/README.md`
- Modify: `.agents/rules/invariants.md` only if a new invariant appears (expected: one line under CLI terminal lifecycle — "the rehearsal never changes the invoking terminal's join, list or viewer state")

- [x] `cargo xtask qa lint` passes; `cargo xtask qa run --gates lint,build,test,link` passes (test gate: one pre-existing host failure, noriba-render glyph_cache RENDER-024, fails the same on main).
- [x] Commit: `docs: document noriba-cli demo sdd, add its QA items and ADR (#370)`; push; post review.

### Task 16: whole-branch review and hand-off

- [ ] Whole-branch review against the spec (Security Review criteria of spec §4 included), verdict posted to the PR.
- [ ] `noriba-doc-sync`, then mark the PR ready and wait for the human merge (never merge).
