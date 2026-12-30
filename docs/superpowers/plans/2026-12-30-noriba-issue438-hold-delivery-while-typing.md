# Hold Deliveries While a Person Is Typing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In a terminal that sends OSC 7501, a delivery (message or remote reply) waits while a person has unfinished input there, and is written when the input is submitted, after 3 minutes, on the header's `Deliver` button, or when 8 deliveries / 128 KiB have piled up.

**Architecture:** A pure `InputLedger` inside `Session` records whether text may sit on the program's input line: any input other than Enter sets it, and only a submit that OSC 7501 confirms clears it. `sync_deliveries` turns the ledger (and an active IME composition) into a `hold_until` instant and passes it to `TerminalQueue::step`, next to the existing `bracketed` argument; the queue itself only learns "hold until" and "hold released". The header (an hourglass icon and a `Deliver` pill) and the sidebar mark (`BadgeKind::MsgHeld`) read the held count from `App`.

Changed during implementation (a released hold ends once nothing waits; the parked state): see spec section 9.

**Tech Stack:** Rust 1.98.1; crates `noriba-gui` (session, delivery queue, input, widget tree, dispatch), `noriba-gallery` (icon, badge, header widget, showcase); Canvas drawing shared by Direct2D and Metal; `FakePty` for App tests.

**Spec:** [`docs/superpowers/specs/2026-12-30-noriba-issue438-hold-delivery-while-typing-design.md`](../specs/2026-12-30-noriba-issue438-hold-delivery-while-typing-design.md). Evidence: [`docs/superpowers/spikes/2026-12-30-issue-438-typing-hold-spike.md`](../spikes/2026-12-30-issue-438-typing-hold-spike.md).

**Security Review:** Required (Areas: messaging delivery queue, PTY writes, remote input). Audit criteria (spec section 4):
1. The precondition re-check before a paste (joined, auto-enter, sharing) still runs for a held delivery; a terminal that left messaging while a delivery was held gets nothing.
2. The Enter of a written paste is always written (ADR 0023 rule S2); the hold only delays pastes.
3. Neither the text nor the sender of a message reaches a log or the held indicator; only a count does.
4. What the hold can keep is limited (the pile-up release: 8 deliveries or 128 KiB), and it ends by timeout once input stops (`HOLD_TIMEOUT`). There is no absolute time limit: a remote peer that keeps sending keys can delay fewer than 8 deliveries until it stops or someone presses `Deliver`. The 8 / 128 KiB release and the timeout hold only while the program is there: a parked queue keeps up to 16 deliveries / 256 KiB and has no timeout.
5. No new IPC op, wire field or key handling.
6. `sanitize_content` and the bracketed paste handling are unchanged.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments. End every commit message with `(#438)`.
- Source file size limit: ~1,000 lines (#77). `crates/noriba-gallery/src/widgets/main_terminal_container.rs` is 856 lines: the held element goes to a new file (Task 5). `session.rs` is 763 lines: the ledger goes to its own file (Task 1).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- Branch: `feature/issue-438-hold-delivery-while-typing` (exists, not pushed; holds the spike record and the spec). Fetch and integrate before every push; never force-push.
- Stage files by explicit path and read `git status --short` before each commit.
- Tests are hermetic: no real profile, no network. Times are passed in as `Instant` values; no test sleeps for the hold.
- Do not run binaries straight from `target/`; use `cargo run` / `cargo test`.
- Exact values from the spec: `SUBMIT_WINDOW` 1 s, `HOLD_TIMEOUT` 3 min, `HOLD_RELEASE_DELIVERIES` 8, `HOLD_RELEASE_BYTES` 128 KiB (`128 * 1024`). `MAX_QUEUED_DELIVERIES` (16) and `MAX_QUEUED_BYTES` (256 KiB) do not change.
- The hold applies only while `Session::is_osc7501_active()` is true.
- Enter means exactly the bytes `b"\r"`. Shift / Ctrl+Enter (LF) and Alt+Enter are "other input".
- Before changing a signature or adding an enum variant, grep the whole workspace, `crates/*/tests` included, for callers and exhaustive matches (`TerminalQueue::step`, `BadgeKind`, `IconName`, `WidgetId`, `WidgetAction`, `MainTerminalContainerHit`). `sdd/wait.rs` has an unrelated `.step(`.

## Review Focus

Conditions the spec implies and that are most likely to bite a person; each has its test in the task named.

1. Enter on an empty prompt, with nothing typed since the last submit, must not start a hold (Task 1, `enter_without_input_sets_nothing`).
2. A terminal that stops being an OSC 7501 session while a delivery is held (`state=clear`, a return to the shell prompt) must not write it to what comes next: the delivery stays held until OSC 7501 is active again or `Deliver`; death drops it (Task 2 `clearing_osc7501_resets_the_ledger`, `a_held_message_stays_held_when_the_program_exits_with_clear`).
3. An IME composition in another terminal must not hold this terminal (Task 4, `a_composition_in_another_terminal_does_not_hold`).
4. `msg leave` while a delivery is held drops it and leaves no indicator behind (Task 4 `leaving_messaging_drops_a_message_held_for_input`, Task 6 `the_held_indicator_goes_when_the_queue_is_dropped`).
5. A click on `Deliver` that arrives after the hold already ended must do nothing (Task 6, `a_stale_deliver_click_is_a_no_op`).

---

## Phase 1: Ledger, Queue and App Glue

### Task 1: `InputLedger`

**Files:**
- Create: `crates/noriba-gui/src/session_input_ledger.rs` (tests in the same file)
- Modify: `crates/noriba-gui/src/session.rs` (module declaration only, next to `mod generation;`, with `#[path = "session_input_ledger.rs"]`)

**Interfaces:**
- Produces:
  ```rust
  pub(crate) const SUBMIT_WINDOW: Duration = Duration::from_secs(1);
  pub(crate) const HOLD_TIMEOUT: Duration = Duration::from_secs(180);

  #[derive(Debug, Default)]
  pub(crate) struct InputLedger { /* present, last_input_at, enter_at */ }

  impl InputLedger {
      /// Bytes of input were written to the PTY at `now`; `working` is whether OSC 7501 says the program works.
      pub(crate) fn note_written(&mut self, bytes: &[u8], now: Instant, working: bool);
      /// OSC 7501 `working` arrived at `now`.
      pub(crate) fn note_working(&mut self, now: Instant);
      /// Back to the initial state.
      pub(crate) fn reset(&mut self);
      /// `last input + HOLD_TIMEOUT` while input may be present.
      pub(crate) fn hold_until(&self) -> Option<Instant>;
  }
  ```

- [x] **Step 1: Write the failing tests** (one per row of spec 5.1; `t0` is any `Instant`, `ms(n)` a `Duration`)

  | Test | Sequence | Assertion |
  |---|---|---|
  | `other_input_sets_present` | `note_written(b"a", t0, false)` | `hold_until() == Some(t0 + HOLD_TIMEOUT)` |
  | `enter_without_input_sets_nothing` | `note_written(b"\r", t0, false)` | `hold_until() == None` |
  | `a_later_input_moves_the_hold` | `a` at `t0`, `b` at `t0 + 10 s` | `Some(t0 + 10 s + HOLD_TIMEOUT)` |
  | `enter_then_working_within_the_window_clears` | `a`, `\r` at `t0`, `note_working(t0 + ms(110))` | `None` |
  | `working_exactly_at_the_window_clears` | `a`, `\r` at `t0`, `note_working(t0 + SUBMIT_WINDOW)` | `None` |
  | `working_after_the_window_does_not_clear` | `a`, `\r` at `t0`, `note_working(t0 + SUBMIT_WINDOW + ms(1))` | `Some(..)` |
  | `working_without_an_enter_does_not_clear` | `a`, `note_working` | `Some(..)` |
  | `input_after_the_enter_cancels_the_pending_submit` | `a`, `\r`, `b`, `note_working` within the window | `Some(..)` (agy completes `/help` on Enter, spike 3.3) |
  | `enter_while_working_clears` | `a` (working false), `note_written(b"\r", t0, true)` | `None` |
  | `ctrl_c_ctrl_u_backspace_and_esc_only_set` | each of `\x03`, `\x15`, `\x7f`, `\x1b` after `a` | `Some(..)`; each alone from the initial state also gives `Some(..)` |
  | `a_line_feed_is_other_input` | `note_written(b"\n", t0, false)` | `Some(..)` |
  | `a_paste_is_other_input` | `note_written(b"\x1b[200~hi\x1b[201~", t0, false)` | `Some(..)` |
  | `reset_clears_everything` | `a`, `\r`, `reset()`, `note_working` | `None`, and a later `a` holds again |

- [x] **Step 2: Run `cargo test -p noriba-gui session_input_ledger` and see it fail to compile**
- [x] **Step 3: Implement `InputLedger`** with the three fields of spec 5.1. An empty `bytes` changes nothing.
- [x] **Step 4: Run the tests, `cargo check-win` and `cargo check-mac`**
- [x] **Step 5: Commit, push and open the draft PR**
  Commit: `feat(session): add the input ledger that tells unfinished input from a confirmed submit (#438)`
  Push: `git push -u origin feature/issue-438-hold-delivery-while-typing`
  PR: `gh pr create --draft --title "msg: hold an incoming message while a person is typing in the terminal (#438)" --body "Closes #438. ..."` (body: the goal, the spec and spike links, the limits of spec 5.8, `Security Review: Required`).

### Task 2: `Session` owns the ledger

**Files:**
- Modify: `crates/noriba-gui/src/session.rs`
- Test: `crates/noriba-gui/src/session_tests.rs` (611 lines)

**Interfaces:**
- Consumes: `InputLedger` (Task 1).
- Produces:
  ```rust
  impl Session {
      /// `send`, and the bytes are recorded as input of a person (or of a delivery) at `now`.
      pub fn send_input(&mut self, bytes: &[u8], now: Instant) -> Result<(), PtyError>;
      /// Until when deliveries wait for unfinished input: `None` unless OSC 7501 is active.
      pub fn input_hold_until(&self) -> Option<Instant>;
  }
  ```
- `apply_program_status_event`: `Working` calls `ledger.note_working(Instant::now())`; `Clear` calls `ledger.reset()`. `clear_osc7501` (and so `settle_dead`) calls `ledger.reset()`.
- `send_input` passes `working = osc7501_state == Some(ProgramState::Working)` as it is before the write.

- [x] **Step 1: Write the failing tests** in `session_tests.rs`, with the file's existing `FakePty` session helper
  - `input_holds_only_when_osc7501_is_active`: `send_input(b"a", t0)` gives `input_hold_until() == None`; after an `idle` event it is `Some(t0 + HOLD_TIMEOUT)`.
  - `a_confirmed_submit_ends_the_hold`: `idle`, `a`, `\r`, then a `working` event: `None`.
  - `enter_while_working_ends_the_hold`: `working`, `a`, `\r`: `None`.
  - `clearing_osc7501_resets_the_ledger`: `idle`, `a`, then `state=clear`, then `idle` again: `None`. The same through `clear_osc7501()` and `settle_dead()`.
  - `plain_send_is_not_input`: `idle`, `send(b"a")`: `None` (mouse reports and replies stay out).
- [x] **Step 2: Run `cargo test -p noriba-gui session_tests` and see them fail**
- [x] **Step 3: Add the `ledger: InputLedger` field and the two methods; wire the three hooks**
- [x] **Step 4: Run the tests and both cross-target checks**
- [x] **Step 5: Commit, push, post the review verdict as a PR comment**
  Commit: `feat(session): record input in the ledger and expose the delivery hold time (#438)`

### Task 3: The queue holds until told otherwise

**Files:**
- Modify: `crates/noriba-gui/src/app/delivery_queue.rs` (233 lines)
- Modify: `crates/noriba-gui/src/app/delivery_queue/tests.rs` (44 `step` calls gain a fourth argument `None`)
- Modify: `crates/noriba-gui/src/app/tests/messaging_epoch.rs` (1 `step` call), `crates/noriba-gui/src/app/deliveries.rs` (pass `None` for now)

**Interfaces:**
- Produces:
  ```rust
  pub(crate) const HOLD_RELEASE_DELIVERIES: usize = 8;
  pub(crate) const HOLD_RELEASE_BYTES: usize = 128 * 1024;

  impl TerminalQueue {
      pub(crate) fn step(&mut self, now: Instant, alive: bool, bracketed: bool, hold_until: Option<Instant>) -> Step;
      /// Stop holding for input until the queue is empty again.
      pub(crate) fn release_hold(&mut self);
      /// How many deliveries wait because of `hold_until` at `now` (0 when none, when released, or while an Enter or the startup gate is what they wait for).
      pub(crate) fn held_len(&self, now: Instant, hold_until: Option<Instant>) -> usize;
  }
  ```
- Order inside `step`: not alive, pending Enter, startup gate, **input hold**, next paste. The input hold returns `Step::Wait(hold_until)` when a delivery waits, `hold_until` is in the future and the hold is not released.
- `push` sets the released flag when, after the push, `waiting.len() >= HOLD_RELEASE_DELIVERIES` or `queued_bytes >= HOLD_RELEASE_BYTES`. The flag lives in the queue, so it is gone when the idle queue is dropped.
- Changed during implementation (a released hold ends once nothing waits; the parked state): see spec section 9.

- [x] **Step 1: Update the existing `step` calls to pass `None`, then write the failing tests** (`t0`, a delivery `d(text, enter)`)
  - `a_delivery_waits_for_the_input_hold`: push, `step(t0, true, true, Some(t0 + 60 s))` is `Step::Wait(t0 + 60 s)`; `held_len` is 1.
  - `the_hold_ends_at_its_time`: `step(t0 + 60 s, true, true, Some(t0 + 60 s))` is `Step::Paste`.
  - `no_hold_time_pastes_at_once`: `step(.., None)` is `Step::Paste`.
  - `a_pending_enter_is_written_during_a_hold`: paste one with Enter, then `step(due, true, true, Some(far))` is `Step::Enter`; `held_len` counts only the deliveries still waiting.
  - `the_startup_gate_comes_before_the_input_hold`: a gated queue returns the gate's time, not the hold's, and `held_len` is 0 while gated.
  - `eight_deliveries_release_the_hold`: seven pushes still wait; the eighth makes `step(.., Some(far))` a `Step::Paste`, and the next steps keep pasting until the queue is empty.
  - `128_kib_release_the_hold`: two deliveries of 64 KiB.
  - `release_hold_pastes_everything_queued`: push two, `release_hold()`, both paste; a queue built anew holds again.
  - `an_empty_queue_never_waits_for_the_hold`: `step(.., Some(far))` on an empty queue is `Step::Idle`.
- [x] **Step 2: Run `cargo test -p noriba-gui delivery_queue` and see them fail**
- [x] **Step 3: Implement the argument, the flag and the two methods**
- [x] **Step 4: Run the tests and both cross-target checks**
- [x] **Step 5: Commit, push, post the review verdict**
  Commit: `feat(msg): let a terminal queue hold its pastes until a given time (#438)`

### Task 4: Input sites, `sync_deliveries` and the manual release

**Files:**
- Modify: `crates/noriba-gui/src/app/input/keyboard.rs` (`send_key_to`: `session.send` becomes `send_input`; `commit_composition`: the same), `crates/noriba-gui/src/app/input/dnd.rs` (`paste_into`), `crates/noriba-gui/src/app/deliveries.rs` (`write_enter`, `sync_deliveries`)
- Create: `crates/noriba-gui/src/app/tests/delivery_hold.rs` (register it where `delivery_gate.rs` is registered)

**Interfaces:**
- Consumes: `Session::send_input`, `Session::input_hold_until` (Task 2); `TerminalQueue::{step, release_hold, held_len}` (Task 3); `HOLD_TIMEOUT` (Task 1).
- Produces:
  ```rust
  impl App {
      /// Until when `tid`'s deliveries wait for unfinished input at `now`.
      pub(in crate::app) fn delivery_hold_until(&self, tid: TerminalId, now: Instant) -> Option<Instant>;
      /// How many deliveries of `tid` wait for unfinished input.
      pub(crate) fn held_deliveries(&self, tid: TerminalId, now: Instant) -> usize;
      /// The `Deliver` button: stop holding `tid`'s queue and step it. `false` when nothing was held.
      pub(crate) fn deliver_held_now(&mut self, tid: TerminalId) -> bool;
  }
  ```
- `delivery_hold_until`: `None` unless the session's OSC 7501 is active; `Some(now + HOLD_TIMEOUT)` while an IME composition is active and `tid` is the active terminal and the terminal (not a text field) has the keyboard focus; otherwise `Session::input_hold_until()`.
- The mouse path (`app/input/mouse.rs`) keeps plain `send`.
- A wake-up for the hold's end uses the existing `DeadlineKind::Delivery` arming at the end of `sync_deliveries`; nothing new is armed.

- [x] **Step 1: Write the failing tests** in `delivery_hold.rs`, with a harness like `G` of `delivery_gate.rs` (a GUI-spawned terminal joined with auto-enter; `osc(tid, b"\x1b]7501;state=idle\x07")` pushes to the `FakePty` and pumps; `key(tid, ev)` calls `send_key_to`)
  - `typing_holds_a_message_until_a_confirmed_submit`: `idle`, type `a`, deliver `hello`: nothing with `hello` is written and `held_deliveries == 1`. Then Enter and `state=working`, `sync_deliveries`: the paste is written, then its Enter after `ENTER_WAIT`; `held_deliveries == 0`.
  - `a_terminal_without_osc7501_is_not_held`: type `a`, deliver: written at once.
  - `the_hold_ends_after_three_minutes`: `sync_deliveries(t + HOLD_TIMEOUT)` writes the paste; one millisecond earlier it does not. The `Delivery` deadline is armed for that time.
  - `ctrl_c_does_not_end_the_hold`: type `a`, Ctrl+C, deliver: held.
  - `enter_on_an_empty_prompt_does_not_hold`: `idle`, Enter, deliver: written at once.
  - `a_remote_key_holds_a_reply`: a remote `InputAction::Key` (Tab) then a `DeliverySource::RemoteReply`: held. (Replaced on 2026-12-30: a viewer's own keys no longer hold that viewer's reply, see spec section 9.)
  - `a_message_without_enter_holds_the_next_one`: join without auto-enter, deliver two: the first is pasted, the second is held.
  - `leaving_messaging_drops_a_message_held_for_input`: type, deliver, `msg leave`: `held_deliveries == 0` and nothing is ever pasted, also after `HOLD_TIMEOUT`.
  - `a_held_message_stays_held_when_the_program_exits_with_clear`: type, deliver, `state=clear`, `sync_deliveries`: not written (changed after the security review, F1).
  - `a_composition_holds_the_active_terminal` and `a_composition_in_another_terminal_does_not_hold`.
  - `deliver_held_now_writes_the_held_message`: returns `true` and the paste is written; a second call returns `false`.
  - `the_eighth_delivery_releases_the_hold`: seven held, the eighth makes the first paste appear.
  - `a_delivered_text_is_not_logged_or_counted_by_name`: `held_deliveries` is the only read access; assert that no `tracing` field added in this task carries text (review item, criterion 3).
- [x] **Step 2: Run `cargo test -p noriba-gui delivery_hold` and see them fail**
- [x] **Step 3: Switch the four write sites to `send_input`, compute the hold in `sync_deliveries`, add the three `App` methods**
- [x] **Step 4: Run `cargo test -p noriba-gui` (the whole crate: `delivery_gate`, `messaging_inject` and `remote_input_apply` must stay green) and both cross-target checks**
- [x] **Step 5: Commit, push, post the review verdict**
  Commit: `feat(msg): hold deliveries while the terminal has unfinished input (#438)`

---

## Phase 2: Indicator and Button

### Task 5: Gallery: the hourglass, the held mark and the header element

**Files:**
- Modify: `crates/noriba-gallery/src/primitives/icon.rs` (`IconName::Hourglass`, Material Symbols `hourglass_top`, `'\u{ea5b}'`; confirm the glyph draws from the bundled font in the showcase)
- Modify: `crates/noriba-gallery/src/widgets/status_badges.rs` (`BadgeKind::MsgHeld`, glyph `IconName::Hourglass`), and every exhaustive `BadgeKind` match the grep finds
- Create: `crates/noriba-gallery/src/widgets/main_terminal_held.rs` (an `impl MainTerminalContainer` block and its tests); declare it in the widgets module
- Modify: `crates/noriba-gallery/src/widgets/main_terminal_container.rs` (the `held` field, `with_held`, the `Deliver` hit variant, and the calls into the new file from `hit_test`, `draw_above_body` and the label's right limit)
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs` and `crates/noriba-gallery/src/viewer/status_marks_section.rs` (samples)

**Interfaces:**
- Produces:
  ```rust
  pub enum MainTerminalContainerHit { /* existing */ Deliver }

  impl MainTerminalContainer {
      pub const DELIVER_LABEL: &'static str = "Deliver";
      /// `Some(n)`: `n` deliveries wait for the person's input. Drawn only with `HeaderAction::Close`.
      pub fn with_held(mut self, held: Option<usize>) -> Self;
      pub fn held(&self) -> Option<usize>;
      /// The `Deliver` pill, left of the close button; `None` without held deliveries.
      pub fn deliver_button(&self) -> Option<PillButton>;
      /// The hourglass, left of the pill.
      pub fn held_icon_rect(&self) -> Option<Rect>;
  }
  /// "1 message waiting for your input" / "3 messages waiting for your input".
  pub fn held_tooltip(count: usize) -> String;
  ```
- The pill uses the same `PillButton` size and variant as `dead_reconnect_button`. Nothing but the icon and the pill is drawn; no text beside them.
- With `held == None`, or `Some(0)`, the header geometry is exactly what it is today.

- [x] **Step 1: Write the failing tests** in `main_terminal_held.rs`
  - `no_held_deliveries_leave_the_header_as_it_is`: `deliver_button()` and `held_icon_rect()` are `None`; `status_label_rect` equals the one without `with_held`. The same for `Some(0)`.
  - `the_deliver_pill_sits_left_of_the_close_button_and_the_icon_left_of_the_pill`: no overlap; both inside `header_rect()`.
  - `the_status_label_stops_before_the_held_icon`.
  - `a_click_on_the_pill_hits_deliver`: `hit_test(center of the pill) == Some(MainTerminalContainerHit::Deliver)`; the icon is not a hit.
  - `held_is_ignored_for_reply_recover_and_none`: with those header actions `deliver_button()` is `None`.
  - `held_tooltip_counts`: the two strings above.
  - In `status_badges.rs`: `the_held_mark_is_the_hourglass`.
- [x] **Step 2: Run `cargo test -p noriba-gallery` and see them fail**
- [x] **Step 3: Implement, then add the showcase samples** (a header with 1 held delivery, a header with none, a sidebar row and a preview card with `MsgHeld`)
- [x] **Step 4: Run `cargo test -p noriba-gallery` (`no_emoji_in_status_paths` included), `cargo run -p noriba-gallery` to look at the samples in the light and dark themes, and both cross-target checks.** If pixel baselines of the gallery change, list the changed samples in the PR comment; do not bless.
- [x] **Step 5: Commit, push, post the review verdict with a screenshot of the samples**
  Commit: `feat(gallery): add the held-delivery hourglass, mark and Deliver pill (#438)`

### Task 6: GUI wiring

**Files:**
- Modify: `crates/noriba-gui/src/widget_id.rs` (`WidgetId::HeaderDeliverButton(TerminalId)`, `WidgetId::HeaderHeldIcon(TerminalId)`), `crates/noriba-gui/src/dispatch.rs` (`WidgetAction::DeliverHeld(TerminalId)` from the button only), `crates/noriba-gui/src/app/widget_dispatch.rs`
- Modify: `crates/noriba-gui/src/widget_tree/node.rs`, `crates/noriba-gui/src/widget_tree/build.rs`, `crates/noriba-gui/src/widget_tree/draw/main_terminal.rs` (the `held` value, hit rects, hover overlay of the pill)
- Modify: `crates/noriba-gui/src/app/badges.rs` (`messaging_badge` becomes `MsgHeld` while `held_deliveries > 0`, for rows and preview cards of local terminals)
- Modify: `crates/noriba-gui/src/app/input/tooltip.rs` (both ids show `held_tooltip(count)`, `TooltipSide::Below`)
- Test: `crates/noriba-gui/src/app/tests/delivery_hold_ui.rs` (new), `crates/noriba-gui/src/app/badges_tests.rs`

**Interfaces:**
- Consumes: `App::held_deliveries`, `App::deliver_held_now` (Task 4); `MainTerminalContainer::with_held`, `deliver_button`, `held_icon_rect`, `held_tooltip`, `BadgeKind::MsgHeld` (Task 5).
- `WidgetNode::MainTerminalContainer` gains `held: Option<usize>`; it is filled where the other Session-derived fields are (the same pass that sets `messaging_badge`), from `held_deliveries(tid, now)`, only for a local, alive, active terminal.
- `WidgetAction::DeliverHeld(tid)` calls `deliver_held_now(tid)` and invalidates; it returns no follow-up action.
- A frame must be requested when the held count changes without input (a message arrives while held: `enqueue_delivery` already marks dirty on `Queued`; check that the indicator appears in that frame).

- [x] **Step 1: Write the failing tests**
  - `a_held_message_shows_the_indicator_in_the_header`: after typing and a delivery, the built tree's `MainTerminalContainer` has `held == Some(1)` and the hit map has `HeaderDeliverButton(tid)`.
  - `the_sidebar_row_and_the_preview_card_show_the_held_mark`: `messaging_badge == Some(BadgeKind::MsgHeld)`; back to `MsgAutoEnter` after the submit.
  - `clicking_deliver_writes_the_held_message`: dispatching `WidgetAction::DeliverHeld(tid)` writes the paste and the next tree has `held == None`.
  - `a_stale_deliver_click_is_a_no_op`: the action after the hold ended writes nothing and does not panic.
  - `the_held_indicator_goes_when_the_queue_is_dropped`: `msg leave`, then the tree has `held == None` and the badge is gone.
  - `a_background_terminal_shows_only_the_mark`: a held terminal that is not the active one has the row mark, and the active terminal's header has no indicator.
  - `the_tooltip_names_only_the_count`: the tooltip text of both ids is `held_tooltip(1)`.
  - `a_remote_terminal_row_never_shows_the_held_mark`.
- [x] **Step 2: Run `cargo test -p noriba-gui delivery_hold_ui badges` and see them fail**
- [x] **Step 3: Implement the ids, the action, the tree field, the badge override and the tooltip**
- [x] **Step 4: Run `cargo test --workspace` and both cross-target checks**
- [x] **Step 5: Commit, push, post the review verdict**
  Commit: `feat(gui): show held deliveries in the header and the sidebar and deliver them on request (#438)`

### Task 7: ADRs and invariants

**Files:**
- Create: `docs/adr/0051-deliveries-wait-for-unfinished-input.md` (English, the format of `docs/adr/README.md`; decision and rejected alternatives of spec 3 and 7; link the spec and the spike)
- Modify: `docs/adr/README.md` (index), `docs/adr/0023-messages-arrive-as-keyboard-input.md` and `docs/adr/0027-osc7501-single-source-of-agent-status.md` (one "Later changes" line each, as spec 7 says)
- Modify: `.agents/rules/invariants.md` §13 (Delivery Queue: the input hold, its four ends, "Enter means `\r`", "the mouse path is not input", the 8 / 128 KiB release, "only a count is shown")

- [x] **Step 1: Write the ADR and the two notes; update the invariants**
- [x] **Step 2: `cargo xtask qa lint`** (the rule files and manifests still parse)
- [x] **Step 3: Commit, push, post a PR comment that lists the documents**
  Commit: `docs: record the input hold of deliveries in ADR 0051 and the invariants (#438)`

The guides, the `noriba-messaging` skill text and the QA manifest items of spec 5.7 and 6.4 are written in the `noriba-doc-sync` and `noriba-qa-manifest` phases that follow this plan.

### Task 8: Look at it in the app

Run a debug build beside the installed noriba: `NORIBA_DEV_PROFILE=<absolute folder> cargo run -p noriba-gui`, on Windows and on macOS. In the dev profile make a project with a passcode and open two terminals, A and B. In A start Claude Code and run `noriba-cli msg join --role a --auto-enter`; B stays a shell.

| # | Steps | Expected |
|---|---|---|
| 1 | In A type `half` (no Enter). From B: `noriba-cli msg send --role a "say ok"` | B prints `Message delivered to 1 terminal(s)`. Nothing is pasted in A. A's header shows the hourglass and `Deliver`; A's sidebar row shows the hourglass in place of the bolt |
| 2 | Hover the hourglass | Tooltip `1 message waiting for your input` |
| 3 | Finish the line in A and press Enter | The typed line is submitted alone. The indicator goes. When the agent takes input again the message arrives as its own prompt |
| 4 | Type `x` in A, send from B, click `Deliver` | The message is pasted at once (after `x`, as spec 5.8 says) and the indicator goes |
| 5 | Type `x` in A, delete it with Backspace, send from B, wait | The message waits; it is pasted 3 minutes after the last key |
| 6 | With an empty prompt in A, send from B | Pasted at once, no indicator |
| 7 | Type `y` in B and leave A untouched, then send to A | Pasted at once |
| 8 | Type `half` in A, switch to B, send from B | A's row shows the hourglass while B is in front; B's header shows nothing |
| 9 | macOS: start an IME composition in A (do not commit), send from B | The message waits until the composition is committed and submitted |
| 10 | In a plain shell terminal joined with `--auto-enter`, type `ls` (no Enter), send from B | Pasted at once (no OSC 7501: unchanged behaviour) |
| 11 | Quit each CLI (idle and working) with a message held | Idle, no `working`: the message stays held with the indicator in the shell, and `Deliver` types it. Working: see the limit of spec 5.8 (pasted as the agent quits); note what is seen |
| 12 | Check that `agy` sends `state=clear` when it quits: hold a message, quit `agy` | The message stays parked in the shell; nothing is written after 3 minutes |
| 13 | Answer a permission dialog in A with one key (no Enter), then send from B | As the limit of spec 5.8 says: the message waits until 3 minutes after that key; note what is seen |
| 14 | Start from a terminal whose last local input was submitted. From another PC's reply panel on A: press Esc, then send a text | The reply arrives at once (spec 5.1); note whether the CLI put text back on the input line after Esc (limit of spec 5.8) |
| 15 | Hold a message in A; with the tooltip showing over the hourglass, quit the agent; then move the pointer away and back | The message stays parked; after the pointer comes back the tooltip reads `1 message held for a program that has ended; Deliver types it here`. Note what the tooltip showed before that |

Repeat rows 1 to 4 with Codex CLI and Antigravity CLI where they are installed. Write what was seen on each OS in a PR comment.
