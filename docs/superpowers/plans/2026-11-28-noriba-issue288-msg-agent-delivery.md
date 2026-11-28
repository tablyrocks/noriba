# Reliable Message Delivery to Codex and Antigravity Terminals Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A message delivered with auto-enter is submitted in Codex and Antigravity (`agy`) terminals too, a message sent right after `terminal open` is not lost, and the SDD skill launches both engines with commands that work.

**Architecture:** Deliveries (messaging and the remote reply) go through a per-terminal queue in `App` instead of one PTY write. The queue is a pure state machine that takes the time as an argument: it writes the paste, then the Enter as its own write `ENTER_DELAY` (300 ms) later, keeps deliveries of one terminal in order, and holds everything for a terminal opened by `terminal open` with a command until that terminal is ready (`?2004h` on and 1 s without output) or 30 s have passed. A new non-ambient `DeadlineKind::Delivery` wakes Phase A for the next step, also while the window is hidden.

**Tech Stack:** Rust 1.98.1, `noriba-gui` (shared `app/` code only; no platform-layer, wire-format or CLI change), Markdown skill files.

**Spec:** [`docs/superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md)

**Security Review:** Required (Areas: PTY input injection, terminal messaging delivery, remote terminal input). Audit criteria, from spec §4:
1. Enter is written only for a delivery that may execute (`auto_enter && !no_enter`, or a remote reply), always after `ESC[201~`, and the same flag governs the paste and its Enter.
2. Held text is sanitized for the bracketed-paste state at the moment it is written, not at the moment it was queued.
3. No orphan Enter: the Enter of a written paste is still written when a precondition is lost (leave, sharing off, auto-enter off, host gone); only the terminal dying, exiting or closing, or a failed paste, drops the Enter.
4. A queue belongs to one terminal id; nothing moves to another terminal; a lost precondition (leave, sharing off, auto-enter off, host gone) drops the deliveries not yet pasted, of both sources as applicable (messages and remote replies).
5. The queue is bounded (`MAX_QUEUED_DELIVERIES`, `MAX_QUEUED_BYTES`); what does not fit is dropped and logged without the text.
6. Order: the next paste of a terminal is never written before the previous delivery's Enter.
7. A delivery released by the 30 s timeout is written exactly as today's immediate write (no new path).
8. Remote reply rules are unchanged: GUI only, `clean_reply_text`, no text in logs (invariants §13 Remote Input).

**Issue:** #288 — branch `feature/issue-288-msg-agent-delivery` (board: In Progress).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending in `(#288)`, English comments. Preserve every existing comment and doc comment unless the change makes it false; then rewrite it, never delete it silently.
- Source file size limit: ~1,000 lines (#77). `app/terminal_ipc.rs` is at 837 lines: add calls there, not logic.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings; `cargo fmt --all --check` clean.
- No `#[allow(dead_code)]`, no weakened assertions. A type or function introduced in one task and first used by a later task is exercised by that task's own tests; if the compiler still reports it as unused, make the item `pub(crate)` and use it from the test module, never silence the lint.
- Byte strings and string literals in Rust sources use escape text (`\x1b`, `\r`), never a raw ESC byte (0x1B). Check every changed file at byte level before committing: `python -c "import sys;print(open(sys.argv[1],'rb').read().count(bytes([27])))" <file>` must print 0.
- A worker sends its "ready" status only after its commit exists (`git log -1` shows it, `git status` is clean) and its report is written.
- Tests are hermetic: `FakePty` and the loopback listener only; no real shell, no real agent CLI, no user config. Never log message text.
- The UI thread never sleeps or blocks for a delivery (invariants §13 UI Thread Non-Blocking).
- The same branch is worked on from several PCs: `git fetch origin` and integrate before every push; never force-push.
- Never stop or touch a process named exactly `noriba.exe`.

## Facts established while planning
- `paste_into(tid, text, trailing, allow_newlines)` (`crates/noriba-gui/src/app/input/dnd.rs:84`) writes paste and `trailing` in one `session.send`. Its three callers: `send_as_paste` (`dnd.rs:73`, `trailing = b""`), `sync_messaging_incoming` (`app/messaging.rs:527`, `MESSAGE_ENTER` or `b""`), the remote reply (`app/remote_input_apply.rs:95`, `b"\r"`). One test calls it directly: `app/tests/remote_input.rs:87`.
- Phase A order (`app/render.rs:396-399`): `sync_viewer_requests`, `sync_messaging_incoming`, `sync_remote_input`, `sync_remote_seen`, `sync_mirror_publish`. Phase A runs before the hidden-window bypass.
- A hidden window presents no frame; `InputRouter::on_deadline` (`app/frame_deadlines.rs:346`) calls `App::wake_hidden_for_phase_a_deadlines` (`app/status_item.rs:103`), which today handles `Mirror` and `StatusItemAge` and asks for Phase A with `request_frame_after_render`.
- `FrameDeadlines` has one `Option<Instant>` slot per kind; `arm`, `disarm`, `rendered`, `deadline_of`, `earliest` each list every kind, and the test `expected` in `frame_deadlines.rs` (around line 640) classifies every kind with no wildcard.
- `app/tests/messaging_inject.rs` delivers over the real loopback listener; its `settle()` calls `sync_messaging_incoming` for 400 ms and then compares the PTY bytes with `[text, ENTER].concat()`. If `sync_messaging_incoming` also steps the queue, those tests keep passing unchanged because 400 ms > `ENTER_DELAY`.
- `Session::pump` (`session.rs:306`) returns `PumpOutcome { bytes_fed, .. }`; `Session::bracketed_paste_active()` (`session.rs:190`) reads the terminal's `?2004` state.
- `answer_terminal_open` (`app/terminal_ipc.rs:57`) knows whether `command` is empty and gets the new id from `spawn_terminal_custom`.
- Sessions are removed in `app/terminal_ops.rs:323` (`close_terminal`) and `app/modal_ops.rs:696` / `:738`.
- `docs/qa/messaging.toml` ends at `MSG-054`; new items start at `MSG-055`.
- Measured 2026-11-28 (spec §1.5): Codex 0.171.0 on Windows keeps a prompt in its composer when Enter is in the same write and submits it with Enter 150 ms or 300 ms later; `agy` 1.5.18 loses a paste that arrives before it turns `?2004h` on, on Windows and macOS; both engines turn `?2004h` on within 0.4 s of process start.
- Claude Code's auto mode classifier refused `codex --dangerously-bypass-approvals-and-sandbox` and `agy --dangerously-skip-permissions`; `agy --mode auto` and `codex` without the flag started. `codex doctor` reports `-c reasoning_effort=` as an unrecognized setting; `-c model_reasoning_effort=` is accepted. `-c check_for_update_on_startup=false` removes Codex's startup update prompt.

## Changes made during execution
- **Task 1 (ruling):** the queue has no non-test caller before Task 4, so `mod delivery_queue;` is declared under `#[cfg(test)]` (with a comment naming Task 4) until Task 4 wires it and removes the cfg. The Global Constraints fallback ("make the item `pub(crate)` and use it from the test module") cannot satisfy the dead-code lint of the non-test build; no `allow` / `expect` is used.
- **Task 2 (ruling, from the Task 1 spec review):** spec section 4 item 3 wins over Task 1's `drop_source` text: a `msg leave` also drops a pending Enter whose paste came from a message. The queue remembers the source of the pending Enter, `pasted` takes the popped `&Delivery` (so the same flag and source govern the paste and its Enter, audit criterion 1), and a remote reply's pending Enter survives a leave. The Task 1 test `drop_source_removes_only_that_source_and_keeps_a_pending_enter` is replaced accordingly in Task 2.
- **Task 4 (ruling):** five existing `messaging_inject` tests asserted text + CR right after `pump_until`, not after `settle()`; each got one queue step (`Fixture::step_enter`) before its assertion, expected bytes unchanged. The planning fact "existing tests pass unchanged" held only for `settle()` users.
- **Tasks 4-6 (ruling):** Tasks 5 and 6 were folded into Task 4 (one review unit, commit `7701bcbf`). With the queue in the non-test build, `DeliverySource::RemoteReply` and the gate API had no caller until Tasks 5 / 6, and the dead-code lint is never silenced. `enqueue_delivery` returns `Enqueued::{Queued, NotRunning, Full}`.
- **Task 4 (ruling S1, replaces the Task 2 sentence "a remote reply's pending Enter survives a leave"):** a queued delivery is written only while its precondition still holds, re-checked in `sync_deliveries` before every step: a message needs the terminal joined; a remote reply needs it joined and sharing its screen (invariants §13 Remote Input). Otherwise that source is dropped with its pending Enter. This covers `msg leave`, a re-join with `--no-screen` and a dropped host. Wherever this plan says a leave drops only messages (Task 1 `drop_source` text, Task 4 Step 3, the §13 wording in Task 8), S1 applies instead.
- **Task 4 (tests added in review):** the hidden-window route, the reply's `Delivered` / `NotRunning` outcomes, the host-dropped path, and the gate's output tracking through the real `render()` and `paste_into` paths (each checked by mutation).
- **Task 8 (ruling):** the QA Rule of Proof showed that "a queued delivery is dropped when its terminal dies" was proven only at queue level. Two app-level tests were added in this docs task (test code only): a pending Enter and a held delivery are dropped when the terminal is no longer alive, each failing when `sync_deliveries` ignores the alive check. The Windows-only `on_deadline` tests (two, not four as the brief said) got their own item `MSG-064`; manual items are `MSG-061`..`063`.
- **Ruling S2 (security review round 2, finding R1; the owner chose option b):** a lost precondition drops only deliveries NOT YET PASTED; the Enter of a written paste is always written `ENTER_DELAY` later, and only the terminal dying, exiting or closing drops it (a failed paste still has no Enter). This replaces the pending-Enter part of ruling S1 (a lost precondition dropped the source's pending Enter), the pending-Enter drop of F1 (a re-join without auto-enter), and all of F3 (`clear_waiting` and the `Dropped.enter` flag are removed). Why: a dropped Enter leaves its text on the input line and the next delivery's Enter submits both (probe: `golater\r`). Wherever this plan or an earlier ruling says a leave or a lost precondition drops a pending Enter, S2 applies instead.

## Review Focus (every reviewer)
- Every caller and every test of `paste_into`, `MESSAGE_ENTER`, `sync_messaging_incoming` and `sync_remote_input` (grep `crates/noriba-gui/src` and `crates/noriba-gui/tests`), including `app/tests/messaging_inject.rs`, `remote_input.rs`, `remote_input_apply.rs`, `remote_input_panel.rs`.
- Every `match` over `DeadlineKind` (grep `DeadlineKind::`), including the exhaustive test and `wake_hidden_for_phase_a_deadlines`.
- The eight audit criteria above.

---

## Phase 1: The queue (pure)

### Task 1: Delivery queue with a split Enter

**Files:**
- Create: `crates/noriba-gui/src/app/delivery_queue.rs`
- Create: `crates/noriba-gui/src/app/delivery_queue/tests.rs`
- Modify: `crates/noriba-gui/src/app/mod.rs` (`mod delivery_queue;` among the `mod` lines, alphabetical)

**Interfaces:**
- Produces (all `pub(crate)`, in `crate::app::delivery_queue`):

```rust
/// How long after a paste its Enter is written, as its own write (#288):
/// Codex takes an Enter within 120 ms of a fast run of characters as a newline.
pub(crate) const ENTER_DELAY: Duration = Duration::from_millis(300);
/// Most deliveries one terminal's queue holds.
pub(crate) const MAX_QUEUED_DELIVERIES: usize = 16;
/// Most text bytes one terminal's queue holds.
pub(crate) const MAX_QUEUED_BYTES: usize = 256 * 1024;

/// Who queued a delivery (a `msg leave` drops only `Message` ones).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DeliverySource { Message, RemoteReply }

/// One text to paste into a terminal, with an optional Enter after it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Delivery {
    pub text: String,
    pub enter: bool,
    pub allow_newlines: bool,
    pub source: DeliverySource,
}

/// What the caller must do next for one terminal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    /// Write this paste now, then call `pasted` or `paste_failed`.
    Paste(Delivery),
    /// Write `\r` now.
    Enter,
    /// Nothing to write before this time.
    Wait(Instant),
    /// Nothing queued.
    Idle,
}

#[derive(Default, Debug)]
pub(crate) struct TerminalQueue { /* waiting, queued_bytes, enter_due */ }

impl TerminalQueue {
    /// Queue `d`; `false` (and nothing queued) when a limit would be exceeded.
    pub(crate) fn push(&mut self, d: Delivery) -> bool;
    /// The next action at `now`. `alive == false` empties the queue and returns `Idle`.
    pub(crate) fn step(&mut self, now: Instant, alive: bool) -> Step;
    /// The paste returned by `step` was written at `now`.
    pub(crate) fn pasted(&mut self, enter: bool, now: Instant);
    /// The paste returned by `step` could not be written: no Enter follows.
    pub(crate) fn paste_failed(&mut self);
    /// Drop queued deliveries of `source` (a pending Enter stays: its paste is already in the terminal).
    pub(crate) fn drop_source(&mut self, source: DeliverySource);
    /// Nothing queued and no Enter pending.
    pub(crate) fn is_idle(&self) -> bool;
}
```

- [x] **Step 1: Write the failing tests** in `delivery_queue/tests.rs` (declare `#[cfg(test)] mod tests;` at the end of `delivery_queue.rs`). Use a fixed `t0 = Instant::now()` and add `Duration`s; never sleep. One test per behaviour:
  - `a_paste_is_stepped_at_once_and_its_enter_300_ms_later`: push `enter: true`; `step(t0, true)` is `Paste`; after `pasted(true, t0)`, `step(t0, true)` and `step(t0 + 299 ms, true)` are `Wait(t0 + ENTER_DELAY)`; `step(t0 + 300 ms, true)` is `Enter`; the next `step` is `Idle` and `is_idle()` holds.
  - `a_delivery_without_enter_goes_straight_to_the_next`: push two with `enter: false`; `step`, `pasted(false, t0)`, `step` gives the second `Paste` at the same `t0`.
  - `the_second_paste_waits_for_the_first_enter`: push two with `enter: true`; after the first `pasted`, `step(t0 + 100 ms)` is `Wait`, never the second `Paste`; after `Enter` at `t0 + 300 ms` the next `step` is the second `Paste`.
  - `deliveries_come_out_in_the_order_pushed`.
  - `a_failed_paste_leaves_no_enter`: `step` → `Paste`, `paste_failed()`, `step` → the next delivery or `Idle`, never `Enter`.
  - `a_dead_terminal_drops_everything_including_a_pending_enter`: after `pasted(true, t0)`, `step(t0 + 300 ms, false)` is `Idle` and `is_idle()` holds.
  - `push_refuses_the_17th_delivery` and `push_refuses_text_over_256_kib_in_total` (the refused push returns `false` and changes nothing; after a `Paste` is taken out, bytes are freed).
  - `drop_source_removes_only_that_source_and_keeps_a_pending_enter`.
- [x] **Step 2: Run the tests and see them fail** — `cargo test -p noriba-gui --lib delivery_queue` (does not compile: the module is empty).
- [x] **Step 3: Implement** `TerminalQueue` with `waiting: VecDeque<Delivery>`, `queued_bytes: usize`, `enter_due: Option<Instant>`. `step` order: not alive → clear everything, `Idle`; `enter_due` reached → clear it, `Enter`; `enter_due` ahead → `Wait(at)`; front of `waiting` → pop, subtract its bytes, `Paste`; else `Idle`. `pasted(true, now)` sets `enter_due = now + ENTER_DELAY`. Start the file with a `//!` comment that says what the queue is for and names #288.
- [x] **Step 4: Run** `cargo test -p noriba-gui --lib delivery_queue`, `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit and create the draft PR**
  Commit: `feat(gui): add a per-terminal delivery queue that writes Enter 300 ms after the paste (#288)`
  Push: `git fetch origin && git push -u origin feature/issue-288-msg-agent-delivery`
  Draft PR: `gh pr create --draft --title "msg: deliver messages reliably to Codex and Antigravity agent terminals" --body "Closes #288. ..."` (body: the goal, a link to the spec and this plan, `Security Review: Required`).

### Task 2: Startup gate

**Files:**
- Modify: `crates/noriba-gui/src/app/delivery_queue.rs`
- Modify: `crates/noriba-gui/src/app/delivery_queue/tests.rs`

**Interfaces:**
- Consumes: `TerminalQueue`, `Step` (Task 1).
- Produces:

```rust
/// A terminal counts as ready once `?2004h` is on and it has printed nothing for this long.
pub(crate) const READY_QUIET: Duration = Duration::from_secs(1);
/// A terminal that is still not ready this long after it was opened gets its deliveries anyway.
pub(crate) const GATE_TIMEOUT: Duration = Duration::from_secs(30);

impl TerminalQueue {
    /// A queue for a terminal opened at `now` by `terminal open` with a command:
    /// deliveries are held until the terminal is ready.
    pub(crate) fn gated(now: Instant) -> Self;
    /// The terminal printed something at `now` (ignored once the gate is gone).
    pub(crate) fn note_output(&mut self, now: Instant);
    /// Whether the startup gate is still up.
    pub(crate) fn is_gated(&self) -> bool;
}
```

  `step` gains the bracketed-paste state: `pub(crate) fn step(&mut self, now: Instant, alive: bool, bracketed: bool) -> Step`. Update Task 1's tests to pass `true`.
  `is_idle()` is `false` while the gate is up, so the caller keeps the queue of a terminal that has not been written to yet.

- [x] **Step 1: Write the failing tests**
  - `a_gated_queue_holds_until_bracketed_paste_is_on`: `gated(t0)`, push; `step(t0 + 5 s, true, false)` is `Wait`, not `Paste`.
  - `a_gated_queue_holds_until_output_has_been_quiet_for_1_s`: `note_output(t0 + 2 s)`; `step(t0 + 2.9 s, true, true)` is `Wait(t0 + 3 s)`; `step(t0 + 3 s, true, true)` is `Paste`.
  - `output_during_the_hold_moves_the_ready_time`.
  - `the_gate_opens_after_30_s_even_without_bracketed_paste`: `step(t0 + 30 s, true, false)` is `Paste`.
  - `a_wait_never_points_past_the_timeout`: with `bracketed == false` the `Wait` is `t0 + GATE_TIMEOUT`.
  - `an_opened_gate_stays_open`: after the first `Paste`, `step(.., true, false)` right after `note_output` still pastes the next delivery.
  - `an_empty_gated_queue_opens_its_gate_when_ready_and_then_is_idle`: no delivery queued; `step` at a ready time returns `Idle`, `is_gated()` is `false`, `is_idle()` is `true`.
  - `an_empty_gated_queue_waits_while_not_ready`: `step` returns `Wait(..)`, `is_idle()` is `false`.
  - `a_dead_gated_terminal_is_idle`.
- [x] **Step 2: Run and see them fail.**
- [x] **Step 3: Implement** `gate: Option<StartupGate { opened_at, last_output_at }>` (`last_output_at` starts at `opened_at`). In `step`, after the `enter_due` checks and before popping: if the gate is up, compute `timeout = opened_at + GATE_TIMEOUT`; when `now >= timeout`, drop the gate and log `tracing::warn!` once ("delivery gate timed out", no text); else when `bracketed && now >= last_output_at + READY_QUIET`, drop the gate; else return `Wait(min(timeout, if bracketed { last_output_at + READY_QUIET } else { timeout }))`.
- [x] **Step 4: Run** the module's tests, fmt, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment**
  Commit: `feat(gui): hold deliveries for a terminal opened with a command until it is ready (#288)`

---

## Phase 2: Wiring

### Task 3: `DeadlineKind::Delivery`

**Files:**
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs`
- Modify: `crates/noriba-gui/src/app/status_item.rs`
- Test: the `tests` module of `frame_deadlines.rs`; the test file that covers `wake_hidden_for_phase_a_deadlines` today (grep the name under `app/tests/`)

**Interfaces:**
- Produces: `DeadlineKind::Delivery` (last variant), documented as `/// #288: write the next step of a queued delivery (a held paste, or the Enter of one); only needs Phase A, which runs whether or not the window is hidden.` Not ambient. A `delivery: Option<Instant>` slot handled in `arm`, `disarm`, `rendered` (cleared once due, like `mirror`), `deadline_of`, `earliest`.

- [x] **Step 1: Write the failing tests**
  - Add `Delivery` to the non-ambient arm of `expected` and to the list in the exhaustive test.
  - `delivery_deadline_is_armed_reported_and_disarmed` (model: `rail_auto_scroll_deadline_is_armed_reported_and_disarmed`).
  - Hidden window: with the window hidden and a due `Delivery`, `wake_hidden_for_phase_a_deadlines(now)` returns `true` and disarms it; a `Delivery` not due yet is asked for (`request_frame_at`) and the function returns `false` when nothing else is due. Follow the existing `Mirror` tests for how the hidden state and the fake window are set up.
- [x] **Step 2: Run and see them fail.**
- [x] **Step 3: Implement.** In `wake_hidden_for_phase_a_deadlines` treat `Delivery` exactly like `Mirror` (disarm when due, Phase A re-arms it; otherwise ask for it) and include it in the final `if`. Update that function's doc comment and the comment in `on_deadline` to name #288.
- [x] **Step 4: Run** `cargo test -p noriba-gui --lib frame_deadlines`, the hidden-window test file, fmt, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment**
  Commit: `feat(gui): add the Delivery frame deadline, served by Phase A on a hidden window too (#288)`

### Task 4: Send messaging deliveries through the queue

**Files:**
- Create: `crates/noriba-gui/src/app/deliveries.rs` (the `impl App` glue)
- Modify: `crates/noriba-gui/src/app/mod.rs` (field `deliveries: HashMap<TerminalId, TerminalQueue>`, `mod deliveries;`)
- Modify: `crates/noriba-gui/src/app/input/dnd.rs` (`paste_into` loses `trailing`)
- Modify: `crates/noriba-gui/src/app/messaging.rs` (`sync_messaging_incoming`, `MsgLeave` handling; remove `MESSAGE_ENTER` if nothing uses it any more)
- Modify: `crates/noriba-gui/src/app/remote_input_apply.rs` (keep it compiling: write the paste, then `\r` through the new Enter writer in the same call for now; Task 5 moves it to the queue)
- Modify: `crates/noriba-gui/src/app/render.rs` (Phase A)
- Modify: `crates/noriba-gui/src/app/terminal_ops.rs`, `crates/noriba-gui/src/app/modal_ops.rs` (drop the queue where the session is removed)
- Test: `crates/noriba-gui/src/app/tests/messaging_inject.rs`, `crates/noriba-gui/src/app/tests/remote_input.rs`

**Interfaces:**
- Consumes: `TerminalQueue`, `Delivery`, `DeliverySource`, `Step` (Tasks 1-2), `DeadlineKind::Delivery` (Task 3).
- Produces:

```rust
impl App {
    /// Queue `d` for `tid` and step the queues at once; `false` when the
    /// terminal is remote, not alive, or its queue is full.
    pub(in crate::app) fn enqueue_delivery(&mut self, tid: TerminalId, d: Delivery) -> bool;
    /// Phase A: write every delivery step that is due at `now` and arm
    /// `DeadlineKind::Delivery` for the earliest one still ahead.
    pub(crate) fn sync_deliveries(&mut self, now: Instant);
}
```
  `paste_into(&mut self, tid: TerminalId, text: &str, allow_newlines: bool) -> bool` (paste only).

- [x] **Step 1: Write the failing tests** in `messaging_inject.rs`:
  - `the_enter_is_a_separate_write_after_the_paste`: join `t1` raw with auto-enter, deliver `"echo hi"`, `pump_until` the PTY is not empty; the bytes are exactly `b"echo hi"` (no `\r`). Then `f.app.sync_deliveries(Instant::now() + ENTER_DELAY)`; the bytes are `b"echo hi\r"`.
  - `no_enter_follows_a_no_enter_message_or_a_join_without_auto_enter`: after `sync_deliveries(now + 1 s)` the bytes still have no `\r`.
  - `with_bracketed_paste_the_enter_comes_after_the_closing_bracket`: push `\x1b[?2004h` into the `FakePty` first (`push_incoming`), deliver; the bytes are `\x1b[200~echo hi\x1b[201~`, then `\r` after `sync_deliveries(later)`.
  - `two_messages_are_written_paste_enter_paste_enter`: deliver two; step with explicit times; assert the byte order.
  - `closing_the_terminal_before_the_enter_drops_it`: after the paste, close `t1`; `sync_deliveries(later)` writes nothing and `app.deliveries` has no entry for `t1`.
  - `leaving_messaging_drops_a_held_message` is added in Task 6 (it needs the gate); note it there.
  - Change `remote_input.rs:87` to the new `paste_into` signature (`assert!(!app.paste_into(rid, "echo hi", true))`).
- [x] **Step 2: Run and see them fail** — `cargo test -p noriba-gui --lib messaging_inject`.
- [x] **Step 3: Implement.**
  - `paste_into`: remove `trailing`; rewrite its doc comment (it now writes the paste only; the Enter of a delivery is written by `sync_deliveries`). `send_as_paste` passes `(tid, text, true)`.
  - `deliveries.rs`: `enqueue_delivery` refuses a remote or not-alive terminal, pushes into `self.deliveries.entry(tid).or_default()`, logs a refused push with the terminal id and the text length only, then calls `self.sync_deliveries(Instant::now())`. `sync_deliveries` loops over the queued terminal ids; for each, repeat: `alive` = the terminal exists with `TerminalStatus::Alive` and has a session, `bracketed` = `session.bracketed_paste_active()`; `match queue.step(now, alive, bracketed)`: `Paste(d)` → `if self.paste_into(tid, &d.text, d.allow_newlines) { queue.pasted(d.enter, now) } else { queue.paste_failed() }` and continue; `Enter` → write `b"\r"` with `session.send`, `self.note_user_input(tid)`, continue; `Wait(at)` → remember the minimum and stop; `Idle` → stop. Remove queues that are idle. Then `frame_deadlines.disarm(DeadlineKind::Delivery)` and, if a minimum exists, `arm_frame_deadline(DeadlineKind::Delivery, at)`. When anything was written, `mark_dirty()` and `invalidate()` as `sync_messaging_incoming` did. Borrow note: collect the ids first, and take the queue out of the map (`remove`) while stepping it, putting it back if not idle.
  - `sync_messaging_incoming`: build `Delivery { text: content, enter: execute, allow_newlines: execute, source: DeliverySource::Message }` and call `enqueue_delivery`; end the function with `self.sync_deliveries(Instant::now())` so a caller that only runs this function (the existing tests' `settle`) still gets the Enter. Rewrite the comment above the loop ("the Enter goes after the paste bracket, as its own write `ENTER_DELAY` later").
  - `MsgLeave` (grep `IpcRequest::MsgLeave` in `app/messaging.rs`): `drop_source(DeliverySource::Message)` for that terminal.
  - `render.rs`: call `self.sync_deliveries(Instant::now());` right after `self.sync_remote_input();`.
  - Session removal sites: `self.deliveries.remove(&tid);` next to each `sessions.remove(&tid)`.
- [x] **Step 4: Run** `cargo test -p noriba-gui --lib messaging`, `cargo test -p noriba-gui --lib remote_input`, then `cargo test -p noriba-gui`, fmt, `cargo check-win`, `cargo check-mac`. The existing `messaging_inject` tests must pass without edits to their assertions.
- [x] **Step 5: Commit, push, PR comment**
  Commit: `fix(gui): write a delivered message's Enter as its own write 300 ms after the paste (#288)`

### Task 5: Send the remote reply through the queue

**Files:**
- Modify: `crates/noriba-gui/src/app/remote_input_apply.rs`
- Test: `crates/noriba-gui/src/app/tests/remote_input_apply.rs`

**Interfaces:**
- Consumes: `enqueue_delivery`, `sync_deliveries`, `DeliverySource::RemoteReply` (Task 4).

- [x] **Step 1: Write the failing tests** (follow the fixture already in `remote_input_apply.rs`):
  - `a_reply_text_is_pasted_first_and_entered_300_ms_later`: after `sync_remote_input()` the PTY has the text without `\r` and the result is `InputOutcome::Delivered`; after `sync_deliveries(now + ENTER_DELAY)` the `\r` is there.
  - `a_reply_to_a_full_queue_is_refused`: fill the queue to `MAX_QUEUED_DELIVERIES` (use a gated queue inserted by the test so nothing drains), send one more reply, expect `InputOutcome::Refused`.
  - Update existing assertions that expect `text + "\r"` right after `sync_remote_input()`: step the queue first, keeping what each test checks.
- [x] **Step 2: Run and see them fail.**
- [x] **Step 3: Implement.** In the `InputAction::Text` arm, replace the direct write with `enqueue_delivery(tid, Delivery { text: clean, enter: true, allow_newlines: false, source: DeliverySource::RemoteReply })`: `true` → `Delivered` (and the existing `schedule_frame_after_key` for the active terminal); `false` → `NotRunning` when the terminal is not alive, `Refused` when the queue was full (have `enqueue_delivery` return an enum `Queued | NotRunning | Full` if a `bool` cannot tell these apart, and update Task 4's caller). Keep the comment "Enter goes after the closing bracket, never inside it" and extend it with the delay. The log line keeps the text length only.
- [x] **Step 4: Run** `cargo test -p noriba-gui --lib remote_input`, `cargo test -p noriba-gui`, fmt, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment**
  Commit: `fix(gui): write a remote reply's Enter 300 ms after its paste (#288)`

### Task 6: Gate a terminal opened with a command

**Files:**
- Modify: `crates/noriba-gui/src/app/terminal_ipc.rs` (one call in `answer_terminal_open`)
- Modify: `crates/noriba-gui/src/app/deliveries.rs` (`gate_terminal`, `note_delivery_output`)
- Modify: the Phase A loop that pumps every session (grep `.pump()` in `app/render.rs` and its helpers)
- Test: the `tests` of `terminal_ipc.rs` (or a new `app/tests/delivery_gate.rs` if that module is near the size limit), `app/tests/messaging_inject.rs`

**Interfaces:**
- Consumes: `TerminalQueue::gated`, `note_output`, `is_gated` (Task 2), `sync_deliveries` (Task 4).
- Produces:

```rust
impl App {
    /// A terminal opened by `terminal open` with a command: hold its deliveries until it is ready.
    pub(in crate::app) fn gate_terminal(&mut self, tid: TerminalId, now: Instant);
    /// `tid` printed something at `now` (Phase A, after its pump).
    pub(in crate::app) fn note_delivery_output(&mut self, tid: TerminalId, now: Instant);
}
```

- [x] **Step 1: Write the failing tests**
  - `a_terminal_opened_with_a_command_holds_a_message_until_it_is_ready`: `TerminalOpen` with `command = ["agent"]`, `role = Some("worker")` (fake spawn on); deliver a message to the new id; after `sync_messaging_incoming` and `sync_deliveries(now + 5 s)` the PTY is still empty. Push `\x1b[?2004h` into the `FakePty`, run the Phase A pump for that session (use the same helper the render tests use; if none exists, call the session's `pump` through a small `#[cfg(test)]` accessor and `note_delivery_output` as Phase A does), then `sync_deliveries(t_output + 999 ms)` writes nothing and `sync_deliveries(t_output + 1 s)` writes the bracketed paste.
  - `a_held_message_is_written_after_30_s_without_bracketed_paste`.
  - `a_terminal_opened_without_a_command_is_not_gated` and `a_terminal_spawned_from_the_gui_is_not_gated`: the paste is written by the first `sync_messaging_incoming`.
  - `leaving_messaging_drops_a_held_message`: held message, `MsgLeave`, open the gate, nothing is written.
  - `closing_a_gated_terminal_drops_its_queue`.
  - `a_gated_terminal_arms_the_delivery_deadline`: `frame_deadlines.deadline_of(DeadlineKind::Delivery)` is `Some` after the open, and is the 30 s timeout while `?2004h` is off.
- [x] **Step 2: Run and see them fail.**
- [x] **Step 3: Implement.** `answer_terminal_open`: after `spawn_terminal_custom` succeeds, `if !command.is_empty() { self.gate_terminal(new_tid, Instant::now()); }` (before the role join, so a join failure still leaves a consistent state; the queue is removed with the terminal). `gate_terminal` inserts `TerminalQueue::gated(now)` and calls `sync_deliveries(now)` to arm the deadline. In the Phase A pump loop, when a session's `bytes_fed > 0` and `self.deliveries` has that id, call `note_delivery_output(tid, now)`; skip the lookup when `self.deliveries` is empty so ordinary frames pay nothing. `paste_into`'s own pump (before it reads the bracketed state) also counts: when it fed bytes, call `note_delivery_output`.
- [x] **Step 4: Run** `cargo test -p noriba-gui`, fmt, `cargo check-win`, `cargo check-mac`. Check `wc -l crates/noriba-gui/src/app/terminal_ipc.rs` stays under 1,000.
- [x] **Step 5: Commit, push, PR comment**
  Commit: `fix(gui): hold messages for a terminal opened with a command until its program reads input (#288)`

---

## Phase 3: Skill and documentation

### Task 7: SDD skill launch commands

**Files:**
- Modify: `skills/noriba-subagent-driven-development/SKILL.md`
- Modify: `skills/noriba-subagent-driven-development/references/model-catalog.md`
- Modify: `skills/noriba-subagent-driven-development/references/messaging-protocol.md`
- Modify: `skills/noriba-messaging/SKILL.md`

- [x] **Step 1: Replace the launch commands** everywhere they appear (SKILL.md §3 table text, Steps 1.2, 1.4, 1.5, 2.3; model-catalog §2 and §3):
  - `agy ... --dangerously-skip-permissions` → `agy ... --mode auto`
  - `codex ... --dangerously-bypass-approvals-and-sandbox` → `codex ... -a on-request -c approvals_reviewer="auto_review" -c check_for_update_on_startup=false`
  - `-c reasoning_effort="<x>"` → `-c model_reasoning_effort="<x>"`
  Verify: `grep -rn "dangerously\|reasoning_effort" skills/noriba-subagent-driven-development` shows no `--dangerously-skip-permissions` / `--dangerously-bypass-approvals-and-sandbox` as a command to run (the Claude note that says not to use the flag stays), and every `reasoning_effort` is `model_reasoning_effort`.
- [x] **Step 2: Rewrite the permission notes.** model-catalog §2: under Antigravity and Codex, replace "Permissions Bypass" with "Permission Mode" and say, as the Claude entry does, that the bypass flag is refused by a Claude Code controller in auto mode; for Codex add that `auto_review` hands approvals to Codex's own reviewer and that `check_for_update_on_startup=false` keeps the startup update prompt (whose first choice runs `npm install -g`) from taking a delivered Enter. messaging-protocol §2: replace "the engine's own bypass flag" accordingly.
- [x] **Step 3: Describe the delivery behaviour.** messaging-protocol §1 / §2 and SKILL.md's NOTE under Step 1.2: noriba holds a message sent to a terminal opened with a command until the program reads input (`?2004h` on and 1 s quiet, 30 s at most), and writes the Enter 300 ms after the paste; the skill adds no wait or retry of its own. `skills/noriba-messaging/SKILL.md` ("Sending"): two sentences with the same facts.
- [x] **Step 4: Sync dotfiles.** For each changed skill directory: `cp -r skills/<name>/. ~/.dotfiles/claude/skills/<name>/` and `diff -r skills/<name> ~/.dotfiles/claude/skills/<name>` prints nothing. Commit the skill files in dotfiles only (single-line English message); do not push dotfiles (wait for the human partner).
- [x] **Step 5: Commit, push, PR comment**
  Commit: `docs(skills): launch Codex and agy subagents with auto-review modes and the right effort key (#288)`

### Task 8: Rules, QA manifest, guides

**Files:**
- Modify: `.agents/rules/invariants.md` (§3, §13, §17)
- Modify: `docs/qa/messaging.toml`
- Modify: `docs/guide/` pages that describe `msg send` / auto-enter / `terminal open` (grep `auto-enter` under `docs/`), and `CLAUDE.md` only if its summary lines mention the changed behaviour

- [x] **Step 1: invariants.** §13 Message Routing & Injection: replace "CR after the bracket only when `auto_enter && !no_enter`" with the queue rules (one paste, then CR as its own write `ENTER_DELAY` later under the same condition; per-terminal order; `MAX_QUEUED_*`; dropped on death / close; `msg leave` drops queued messages). §13 Remote Input: the reply text goes through the same queue; `Delivered` is reported when it is queued. §17: a `terminal open` with a command gates deliveries until `?2004h` is on and the terminal has been quiet for `READY_QUIET`, at most `GATE_TIMEOUT`; never persisted. §3: list `Delivery` among the non-ambient deadlines served by Phase A on a hidden window.
- [x] **Step 2: QA manifest.** Use the `noriba-qa-manifest` skill. Add `MSG-055` (Enter is a separate write after the paste), `MSG-056` (deliveries of one terminal stay in order; queue limits), `MSG-057` (a terminal opened with a command holds deliveries until ready; 30 s timeout), `MSG-058` (remote reply's Enter is delayed) with the test names from Tasks 1-6, and manual items `MSG-059` (Codex tab: `msg send` is submitted and the reply arrives, Windows and macOS), `MSG-060` (`agy` tab opened and messaged at once), `MSG-061` (remote reply to a Codex tab). Run `cargo xtask qa lint`.
- [x] **Step 3: Guides.** Add the two user-visible facts (Enter follows the paste after 300 ms; a just-opened command terminal gets its message when its program is ready) where the guides describe auto-enter; keep English and Japanese pages in step if both exist.
- [x] **Step 4: Run** `cargo xtask qa lint`, `cargo xtask qa run --gates lint,build,test,link`.
- [x] **Step 5: Commit, push, PR comment**
  Commit: `docs: record the delivery queue and the startup gate in the rules, QA manifest and guides (#288)`

---

## Phase 4: Real engines (controller, with the human partner)

### Task 9: Round trips with Codex and agy

Not for a worker subagent: it needs real agent CLIs and a noriba built from this branch. The controller asks the human partner how to run the branch build next to the installed noriba (never stop `noriba.exe`), then, on Windows:

- [ ] **Step 1:** Open a Codex tab with the Task 7 command and `msg send` to it at once; the prompt is submitted without a manual Enter and the reply arrives (`MSG-059`).
- [ ] **Step 2:** The same with `agy` (`MSG-060`).
- [ ] **Step 3:** Record both results (engine versions, pass / fail, what the tab showed) in a PR comment. A failure goes back to `superpowers:systematic-debugging`, not to a guess.
- [ ] **Step 4:** Ask the Mac terminal (role `mac`) for the same two round trips when a macOS build of the branch is available; record the result in the PR.

Then Phase 2 of the SDD skill (security review, whole-branch review) and the release gate (`noriba-release-gate`) follow as usual.
