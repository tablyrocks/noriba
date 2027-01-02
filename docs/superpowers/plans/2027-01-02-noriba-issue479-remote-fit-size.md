# Fit a Remote Terminal to the PC That Is Using It Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A remote terminal takes the size of the PC that operated it last, so an agent running on a 4K PC is readable on a laptop, and it goes back to its own size when its own PC is used or the viewer leaves.

**Architecture:** A new last `MirrorFrame::Fit` variant carries the one terminal a viewer is using and the size it can show. The viewer's UI thread sets a desired fit per peer; the connection's writer sends it (and sends it again after a reconnect). The publisher keeps the newest fit per peer instance; the host's UI thread decides each size from "who operated last", that fit and its own layout size, and applies it in Phase A, so it also works while the window is hidden.

**Tech Stack:** Rust 1.98.1; crates `noriba-messaging` (wire), `noriba-gui` (publisher, watcher, app, drawing), `noriba-gallery` (header sample); postcard wire encoding.

**Spec:** [`docs/superpowers/specs/2027-01-02-noriba-issue479-remote-fit-size-design.md`](../specs/2027-01-02-noriba-issue479-remote-fit-size-design.md)

**Security Review:** Required (Areas: P2P mirror protocol, remote control of a PTY, input from an untrusted peer). Audit criteria (spec section 4):
1. Only a joined, sharing, alive terminal that the subscriber has in its `Wants` can be resized.
2. Never larger than the host's layout, never below 40 x 10 (or the layout itself when that is smaller).
3. However many frames arrive, a peer causes at most one resize per terminal per 200 ms, and only the newest fit per instance is kept.
4. A fit that arrived under an ended credential epoch is not applied.
5. The size comes back at once when sharing or the join ends, and 10 s after a connection is lost.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon. No per-OS branch is expected in this work.
- Single-line English commit messages and English comments. End every commit message with `(#479)`.
- Source file size limit: ~1,000 lines (#77). `app/render.rs` is 944 lines and `messaging/mirror_publish.rs` 828: new logic goes to the new files named below, new tests to new files.
- `cargo check-win`, `cargo check-mac` (zero warnings) and `cargo fmt --all --check` pass before every commit.
- Branch: `feature/issue-479-remote-fit-size`. Fetch and integrate before every push; never force-push. Stage by explicit path.
- Tests are hermetic: no real profile, loopback only, no `sleep` as a proof (poll with a deadline). Time-dependent functions take `now: Instant`.
- Never touch a running `noriba.exe`. Never weaken an invariant or silence a warning; keep comments and docstrings unless the text is now wrong.
- Exact values: `FIT_MIN_VERSION` 1.2.0, minimum 40 columns x 10 rows, resize interval 200 ms, settle time 300 ms, grace after a lost connection 10 s, label `Sized for <host>`. The crates are already at 1.2.0; no version bump.
- Words: "host PC" = where the terminal runs (publisher); "viewing PC" = where it is shown as a remote terminal (watcher).

## Review Focus
1. Two remote terminals of the same peer, switched quickly (A -> B -> A within 300 ms): A is not left at the host's size and B is never resized. Pinned in Task 6.
2. The viewing PC's window is smaller than 40 x 10 cells: the host stops at 40 x 10 and the viewing PC shrinks the drawing as today. Pinned in Task 2 (`decide`).
3. The host window is resized while a terminal is fitted: the new layout size caps it, and it comes back to the new size, not the old one. Pinned in Task 4.
4. A key typed on the host PC while fitted reaches the PTY once, after the resize. Pinned in Task 5.
5. The fitted terminal exits or is closed while fitted: no stale state, no label, no panic. Pinned in Task 4.

## File Structure

| File | Responsibility |
|---|---|
| `crates/noriba-messaging/src/mirror/wire.rs` | `FitTarget`, `MirrorFrame::Fit`, `supports_fit` |
| `crates/noriba-gui/src/messaging/mirror_fits.rs` (new) | `FitSlots`: the publisher's newest fit per peer instance; `DesiredFit`: what a viewer wants sent |
| `crates/noriba-gui/src/app/remote_fit.rs` (new) | Host PC: `decide`, the last operator, applying sizes, taking a size back, the header label |
| `crates/noriba-gui/src/app/remote_fit_viewer.rs` (new) | Viewing PC: when a fit is set, settled or released |

---

## Phase 0: The premise

### Task 1: See that the agents redraw well (needs 洋一郎さん)

**Files:** Modify: the spec (a short "確認の結果" under section 6)

`Session::resize` is the same call a window resize makes, so an installed noriba shows the effect without any new code.

- [x] **Step 1: Ask 洋一郎さん to run this** on Windows (4K) and on macOS, once with Claude Code and once with Antigravity CLI: have the agent print a long answer with a table, in a maximized window; narrow the window to about 160 columns; scroll back through the history; maximize again; type a prompt.
- [x] **Step 2: Record per OS and agent**: is the live screen redrawn correctly at both sizes; what is broken in the history (boxes, wrapped lines, duplicated blocks).
- [x] **Step 3: Gate.** If the live screen is wrong or the history is unreadable in any of the four, STOP and bring it to 洋一郎さん. Do not start Task 2 without the answer.
- [x] **Step 4: Commit** the result: `docs: record how agents redraw after a width change (#479)`

---

## Phase 1: Wire and host PC

### Task 2: The `Fit` frame and the size decision

**Files:**
- Modify: `crates/noriba-messaging/src/mirror/wire.rs`
- Modify: `crates/noriba-gui/src/messaging/mirror_watch_client.rs` (add `MirrorFrame::Fit { .. }` to the arm that refuses `Input` / `Seen` from a host)
- Create: `crates/noriba-gui/src/app/remote_fit.rs` (declared in `app/mod.rs`; only `decide` and its tests in this task)

**Interfaces:**
- Produces:
  ```rust
  /// The terminal a viewer is using and the grid its main area shows unscaled.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
  pub struct FitTarget { pub terminal: TerminalUuid, pub cols: u16, pub lines: u16 }

  // The last variant of MirrorFrame (postcard tag 11). `operated`: a person's action, not a reconnect or a layout change.
  Fit { target: Option<FitTarget>, operated: bool },

  /// First app version that understands `Fit` (#479).
  pub const FIT_MIN_VERSION: (u64, u64, u64) = (1, 2, 0);
  pub fn supports_fit(app_version: &str) -> bool;

  // app/remote_fit.rs
  pub(crate) const MIN_FIT: (u16, u16) = (40, 10);
  /// The size of a terminal whose layout is `layout` while `wish` is in force (`None`: nobody's).
  pub(crate) fn decide(layout: (u16, u16), wish: Option<(u16, u16)>) -> (u16, u16);
  ```

- [x] **Step 1: Write failing tests** in `wire.rs`:
  - `fit_round_trips_and_is_the_last_variant`: `Some` / `None` target with both `operated` values; `encode()[0] == 11`.
  - `a_fit_without_a_target_pins_its_bytes`: `Fit { target: None, operated: false }.encode() == [11, 0, 0]`.
  - `supports_fit_accepts_1_2_0_and_up`: same lists as `supports_list_accepts_1_2_0_and_up`.
- [x] **Step 2: Write failing tests** in `remote_fit.rs`:
  ```rust
  assert_eq!(decide((400, 100), None), (400, 100));
  assert_eq!(decide((400, 100), Some((160, 45))), (160, 45));
  assert_eq!(decide((160, 45), Some((400, 100))), (160, 45)); // never larger
  assert_eq!(decide((400, 40), Some((160, 60))), (160, 40));  // each axis on its own
  assert_eq!(decide((400, 100), Some((5, 2))), (40, 10));
  assert_eq!(decide((400, 100), Some((0, 0))), (40, 10));
  assert_eq!(decide((30, 8), Some((5, 2))), (30, 8));         // the layout is below the minimum
  ```
- [x] **Step 3: Run** `cargo test -p noriba-messaging mirror::wire` and `cargo test -p noriba-gui --lib app::remote_fit`; expect compile failures.
- [x] **Step 4: Implement**, with the `kind_name` arm `"Fit"`. `existing_variants_keep_their_v0_5_16_bytes` must pass unchanged. So that `decide` is not dead code, this task also makes `resize_all_project_sessions_to_layout` call `decide((cols, rows), None)`.
- [x] **Step 5: Verify**: both test commands pass; `cargo check-win`, `cargo check-mac`, `cargo fmt --all --check`.
- [x] **Step 6: Commit, push, create the draft PR**
  Commit: `feat(messaging): add the Fit mirror frame and its version gate (#479)`
  `gh pr create --draft --title "Fit a remote terminal to the PC that is using it (#479)" --body "Closes #479. ..."` (link the spec and this plan).

### Task 3: The publisher keeps the newest fit per instance

**Files:**
- Create: `crates/noriba-gui/src/messaging/mirror_fits.rs` (declared in `messaging/mod.rs`)
- Modify: `messaging/mirror_publish.rs` (field `fits: Mutex<FitSlots>`, `unregister`, `set_sharing`, `publish_gone`), `messaging/mirror_publish_serve.rs` (`read_loop`), `messaging/host_mirror.rs` (wrapper), `messaging/remote_input.rs` (`IncomingInput.instance`)
- Test: create `messaging/mirror_publish_fits_tests.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub(crate) struct FitSlot {
      pub(crate) instance: [u8; 16],
      pub(crate) host: String,          // through `clean_host`
      pub(crate) target: Option<FitTarget>,
      /// A person operated it since the last `take`.
      pub(crate) operated: bool,
      pub(crate) epoch: u64,
      /// When its connection ended; `None` while connected.
      pub(crate) lost_at: Option<Instant>,
  }
  pub(crate) const FIT_GRACE: Duration = Duration::from_secs(10);
  pub(crate) const MAX_FIT_SLOTS: usize = 64;

  #[derive(Default)]
  pub(crate) struct FitSlots { /* by instance */ }
  impl FitSlots {
      /// The newest fit replaces the older; `operated` is kept while the terminal stays the same.
      pub(crate) fn put(&mut self, slot: FitSlot);
      pub(crate) fn lost(&mut self, instance: &[u8; 16], now: Instant);
      /// Forget the target of `instance` unless it is in `wants`.
      pub(crate) fn retain_wanted(&mut self, instance: &[u8; 16], wants: &HashSet<TerminalUuid>);
      pub(crate) fn drop_terminal(&mut self, id: &TerminalUuid);
      /// Every slot, `operated` cleared behind it; slots lost for `FIT_GRACE` are removed first.
      pub(crate) fn take(&mut self, now: Instant) -> Vec<FitSlot>;
  }
  impl MessagingHost { pub(crate) fn take_remote_fits(&self, now: Instant) -> Vec<FitSlot>; }
  // IncomingInput gains: pub instance: [u8; 16]  (the authenticated peer instance)
  ```

- [x] **Step 1: Write failing unit tests** for `FitSlots`:
  - `a_newer_fit_of_the_same_terminal_keeps_operated`: put `true` at 160x45, then `false` at 150x45 -> one slot, 150x45, `operated`.
  - `a_fit_of_another_terminal_does_not_inherit_operated`.
  - `take_clears_operated_and_keeps_the_target`.
  - `a_lost_slot_stays_for_ten_seconds`: present at 9.9 s, gone at 10 s; a `put` in between clears `lost_at`.
  - `a_full_table_drops_the_longest_lost_slot_first` (65 puts -> 64 slots, connected ones kept).
- [x] **Step 2: Write failing tests over a real connection** (fixture style of `mirror_publish_lists_tests.rs`, with `TestMirrorClient`):
  - `a_fit_for_a_wanted_terminal_reaches_the_slots_and_wakes_the_ui`
  - `a_fit_for_an_unwanted_or_no_screen_terminal_is_ignored`
  - `dropping_the_terminal_from_wants_clears_its_fit_and_wakes_the_ui`
  - `stopping_to_share_clears_its_fit_at_once`
  - `a_closed_connection_marks_the_slot_lost_and_wakes_the_ui`
  - `a_replaced_connection_of_the_same_instance_does_not_mark_the_new_one_lost`
  - `a_fit_under_an_ended_epoch_is_not_stored`
- [x] **Step 3: Run** `cargo test -p noriba-gui --lib messaging::mirror_fits messaging::mirror_publish`; expect failures.
- [x] **Step 4: Implement.** In `read_loop`: store the `Fit` only when its target is `None` or in `wants`, and `!guard.is_stale()` (checked under the `fits` lock, like `push_input`); then wake. No rate limit here: the slot is one value, and Task 4 limits the resizes. `unregister(id)` marks the slot lost only when no other subscriber of the same instance is registered, then wakes. Lock order: `fits` is never held together with `inner`, `sharing` or a subscriber's `wants`; say so in the field's comment.
- [x] **Step 5: Verify**: the same command, `cargo test -p noriba-gui --lib app::tests::remote_input_apply` (the new field), both checks, fmt.
- [x] **Step 6: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): keep the newest fit of each viewing PC in the publisher (#479)`

### Task 4: The host PC applies the size

**Files:**
- Modify: `app/remote_fit.rs`, `app/mod.rs` and `app/lifecycle/mod.rs` (field `remote_fits: RemoteFits`), `app/render.rs` (Phase A call, layout pass), `app/frame_deadlines.rs` (`DeadlineKind::RemoteFit`), `app/status_item.rs` (`wake_hidden_for_phase_a_deadlines`), `app/remote_input_apply.rs`, `app/terminal_ops.rs` and `app/terminal_ipc.rs` (spawn size, forgetting a closed terminal), `crates/noriba-pty/src/fake.rs` (`FakePty` records its resizes)
- Test: create `app/tests/remote_fit.rs`

**Interfaces:**
- Consumes: `decide`, `take_remote_fits`, `FitSlot`, `IncomingInput.instance`
- Produces:
  ```rust
  pub(crate) enum Operator { Owner, Viewer([u8; 16]) }
  #[derive(Default)]
  pub(super) struct RemoteFits {
      /// The grid of the main area as of the last layout pass (one per app).
      pub(super) layout: Option<(u16, u16)>,
      /* per project: the slots last taken; per terminal: operator, the wish in force, its host name, when it last changed */
  }
  // FakePty: every resize, with how many bytes had been written before it (proves counts and order)
  pub fn resizes(&self) -> &[(u16, u16, usize)];

  pub(crate) const FIT_RESIZE_INTERVAL: Duration = Duration::from_millis(200);
  impl App {
      /// Phase A, before `sync_remote_input`: take the fits and resize what changed.
      pub(crate) fn sync_remote_fit(&mut self, now: Instant);
      /// The size `tid` has now: `decide` of the layout and the wish in force.
      pub(super) fn fitted_size(&self, tid: TerminalId, layout: (u16, u16)) -> (u16, u16);
      /// The layout size, else the active session's, else 80 x 24.
      pub(super) fn spawn_grid_size(&self) -> (u16, u16);
      /// The viewing PC `tid` is sized for, while that makes it smaller than the layout.
      pub(crate) fn sized_for(&self, tid: TerminalId) -> Option<&str>;
  }
  ```
- Rules: a wish is in force when the operator is `Viewer(i)` and the slot of `i` targets the terminal. An `operated` slot, or an applied `Input` from `i`, sets `Viewer(i)`. The operator outlives the connection. The 200 ms interval limits changes of the *wish in force*; the layout pass uses the wish in force, never a waiting one, so it cannot skip the interval.

- [x] **Step 1: Write failing tests** (a joined, sharing fake session laid out at 400x100 through the layout pass; fits through `TestMirrorClient` announcing 1.2.0). Assert `session.cols()/rows()` and `FakePty::resizes()`:
  - `an_operated_fit_resizes_the_terminal_in_phase_a_while_minimized`
  - `the_layout_pass_keeps_the_fitted_size`
  - `a_host_window_resize_caps_the_fit_and_is_what_comes_back` (400x100 -> 120x30 while fitted to 160x45 gives 120x30; after `None`, 120x30)
  - `a_fit_that_is_not_operated_never_takes_over_from_the_owner`
  - `a_reconnect_within_ten_seconds_causes_no_resize`; `ten_seconds_after_the_connection_is_lost_the_size_comes_back`
  - `a_reconnect_after_the_owner_operated_does_not_take_the_size`
  - `a_second_viewer_that_operates_takes_the_size`; `input_from_a_viewer_takes_the_size_back`
  - `a_scroll_right_after_a_fit_is_not_cancelled` (fit and `ScrollUp` in one drain: `is_scrolled()` afterwards)
  - `twenty_fits_in_200_ms_resize_once_and_the_newest_wins_at_the_deadline`
  - `a_due_remote_fit_deadline_runs_on_a_hidden_window`
  - `a_fit_from_an_ended_epoch_is_not_applied`; `leaving_messaging_restores_the_size_at_once`
  - `a_terminal_of_a_project_never_shown_is_fitted_within_the_window_layout` (80x24 at launch, layout 400x100, wish 160x45 -> 160x45)
  - `a_new_terminal_starts_at_the_layout_size_while_the_active_one_is_fitted` (button and `noriba-cli terminal open`)
  - `closing_or_exiting_a_fitted_terminal_forgets_it`
- [x] **Step 2: Run** `cargo test -p noriba-gui --lib app::tests::remote_fit`; expect failures.
- [x] **Step 3: Implement.** `render` calls `sync_remote_fit(Instant::now())` just before `sync_remote_input`. `apply_remote_input` sets the operator after its checks and, when that changes the wish in force, resizes before it applies the input. `resize_all_project_sessions_to_layout` records `layout` before it looks at the active project, then resizes to `fitted_size`. Arm `DeadlineKind::RemoteFit` for the earliest of a held-back resize and a slot's `lost_at + FIT_GRACE`; serve it for hidden windows exactly like `Mirror`. Log host and short terminal id at info on a change of the size in force.
- [x] **Step 4: Verify**: the same command, `cargo test -p noriba-gui`, both checks, fmt.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): size a terminal for the PC that operated it last (#479)`

### Task 5: Using the terminal on its own PC takes the size back

**Files:**
- Modify: `app/remote_fit.rs`, `app/input/keyboard.rs` (`KeyInput::Local` path, `commit_composition`), `app/input/dnd.rs` (`send_as_paste`), `app/input/mouse.rs` (`handle_wheel`), `app/input/router.rs` (`on_mouse_down`, the two scroll-page shortcuts), `app/widget_dispatch.rs`, `app/os_notify.rs` (`activate_from_outside`), `app/attention.rs` (`jump_to_next_waiting`), `app/input/project_cycle.rs`, `app/lifecycle/window_state.rs` (`set_window_focus`)
- Test: create `app/tests/remote_fit_owner.rs`

**Interfaces:**
- Produces:
  ```rust
  impl App {
      /// A person used the local terminal `tid` here: its own layout size is back at once. `true` when it was fitted.
      pub(in crate::app) fn take_back_size(&mut self, tid: TerminalId) -> bool;
      /// A person (never a CLI request, an exit or a fallback) made the active terminal active, or came back to the window.
      pub(in crate::app) fn note_user_selected(&mut self);
  }
  ```
  In this task `note_user_selected` calls `take_back_size` for a local active terminal; Task 6 adds the remote half.

- [x] **Step 1: Write failing tests**, each starting from a terminal fitted to 160x45 in a 400x100 layout:
  - `a_local_key_restores_the_size_then_reaches_the_pty_once` (`FakePty::resizes()` shows the resize before the one write)
  - `ime_commit_paste_drop_and_wheel_restore_the_size` (one assertion each)
  - `the_first_press_only_restores_the_size`: through `InputRouter::on_mouse_down`, left and right: no selection, no PTY byte, no clipboard paste, and the release does nothing; the second press selects.
  - `selecting_it_by_click_shortcut_or_notification_restores_the_size`
  - `window_focus_coming_back_restores_the_active_terminal`
  - `cli_open_and_close_that_activate_it_do_not_restore_it` (open a tab with `noriba-cli terminal open`, close it; the neighbour that becomes active stays 160x45)
  - `a_delivered_message_and_a_mouse_move_do_not_restore_it`
- [x] **Step 2: Run** `cargo test -p noriba-gui --lib app::tests::remote_fit_owner`; expect failures.
- [x] **Step 3: Implement.** Hook the person's entry points, not `note_user_input` (deliveries call it) and not `set_active_terminal` (fallbacks call it). For keyboard selection, compare `active_terminal` before and after `handle_key_shortcut`. In `on_mouse_down`, when a press on the main terminal body finds `take_back_size` true, set `pressed_route[button] = None` and `dragging = false`, reset `last_click_at`, invalidate and return.
- [x] **Step 4: Verify**: the same command, `cargo test -p noriba-gui`, both checks, fmt.
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): give a terminal its own size back when its PC is used (#479)`

---

## Phase 2: Viewing PC

### Task 6: The viewing PC sends its size

**Files:**
- Create: `app/remote_fit_viewer.rs`
- Modify: `messaging/mirror_fits.rs` (`DesiredFit`), `messaging/mirror_watch.rs` (`Shared.desired_fits`, `set_fit`, `settle_fit`, `forget_peer`), `messaging/mirror_outbox.rs` (`supports_fit` on `Conn`, `Outbox::open`), `messaging/mirror_watch_client.rs` (`write_loop`, `next_frame`), `messaging/host_mirror.rs`, `app/render.rs`, `app/input/remote_scroll.rs`, `app/remote_input_panel.rs` (`send_remote_input_action`), `app/input/router.rs` (press on a remote body), `app/lifecycle/window_state.rs`
- Test: create `app/tests/remote_fit_viewer.rs` and `messaging/mirror_watch_fits_tests.rs`

**Interfaces:**
- Consumes: `RemoteFits.layout` (the same main-area grid), `note_user_selected`, `DeadlineKind::RemoteFit`
- Produces:
  ```rust
  /// What a peer is to be told; the writer sends it when `rev` differs from the last one this connection sent.
  pub(crate) struct DesiredFit { pub(crate) target: Option<FitTarget>, pub(crate) operated: bool, pub(crate) rev: u64 }
  impl MirrorWatcher {
      pub fn set_fit(&self, peer: &PeerKey, target: Option<FitTarget>, operated: bool);
      /// The window lost the focus: an operated fit that has not gone out is no longer a person's.
      pub fn settle_fit(&self, peer: &PeerKey);
  }
  // wrapped by MessagingHost as set_remote_fit / settle_remote_fit
  pub(crate) const FIT_SETTLE: Duration = Duration::from_millis(300);
  impl App {
      /// After the layout pass and in Phase A: follow the shown remote terminal and its size.
      pub(crate) fn sync_viewer_fit(&mut self, now: Instant);
      /// Send a waiting fit at once as operated, before an input; nothing when none waits.
      pub(in crate::app) fn flush_viewer_fit(&mut self);
      /// Test seam, like `test_record_remote_seen`.
      pub fn test_record_remote_fit(&mut self);
      pub fn test_remote_fit_sent(&self) -> Vec<(PeerKey, Option<FitTarget>, bool)>;
  }
  ```

- [x] **Step 1: Write failing writer tests** (`mirror_watch_fits_tests.rs`, with the fake host of `mirror_watch_fake.rs`):
  - `wants_then_fit_then_input`: with the writer held, set wants, fit and queue an input; the host reads them in that order.
  - `a_fit_set_after_the_writer_took_an_input_still_goes_first` (drive `next_frame` / the pop path directly)
  - `a_reconnect_sends_the_target_again_as_not_operated`
  - `an_operated_fit_set_while_disconnected_goes_out_operated`; `after_settle_fit_it_goes_out_as_not_operated`
  - `a_peer_at_1_1_0_gets_no_fit`; `a_new_connection_without_a_target_sends_no_fit`
- [x] **Step 2: Write failing app tests** (setup style of `remote_seen_viewer.rs`, layout 160x45, explicit `now`):
  - `a_selected_remote_terminal_is_sent_after_300_ms_as_operated` (nothing at 299 ms)
  - `terminals_passed_over_quickly_are_never_sent`; `a_to_b_and_back_within_300_ms_sends_a_again`
  - `a_press_on_the_remote_body_sends_at_once`
  - `a_scroll_or_reply_sends_the_waiting_fit_first`; `a_scroll_with_nothing_waiting_sends_no_fit`
  - `a_layout_change_is_sent_after_300_ms_as_not_operated`
  - `an_automatic_switch_to_a_remote_terminal_is_not_operated`
  - `focus_coming_back_is_operated_and_losing_it_sends_no_none`
  - `another_terminal_or_minimizing_sends_none_at_once` (minimizing without a frame); `restoring_without_focus_is_not_operated`
  - `occlusion_sends_nothing`; `a_preview_card_alone_sends_nothing`
  - `a_no_screen_terminal_sends_nothing_until_it_shares`
- [x] **Step 3: Run** `cargo test -p noriba-gui --lib remote_fit_viewer mirror_watch`; expect failures.
- [x] **Step 4: Implement.** `write_loop` takes an input from the queue first, and before writing it writes a changed `Wants` and then a pending `Fit`; the UI sets the fit before it queues the input, so this order is enough. `operated` is cleared once that `rev` is written. `flush_viewer_fit` calls `push_wants` before `set_fit`. A terminal left for another one of the same peer gets `None` at once, then the new target after `FIT_SETTLE`. `set_window_minimized(true)` releases directly, without waiting for a frame.
- [x] **Step 5: Verify**: the same command, `cargo test -p noriba-gui`, both checks, fmt.
- [x] **Step 6: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): tell the host PC which size the viewing PC can show (#479)`

### Task 7: The header label and the preview card

**Files:**
- Modify: `app/remote_fit.rs` (`mark_remote_fit`), `app/render.rs` and `app/lifecycle/test_support.rs` (call it after `mark_held_deliveries`), `widget_tree/draw/preview.rs`
- Modify: the gallery section that shows `MainTerminalContainer` status labels (one more sample: `Running — 12s · Sized for laptop`)
- Test: `app/tests/remote_fit.rs`, `widget_tree/draw/tests.rs`

**Interfaces:**
- Consumes: `sized_for`
- Produces: `pub(super) fn mark_remote_fit(&self, tree: &mut WidgetTree)`; in `preview.rs`, `fn card_scale(area: Rect, cols: u16, lines: u16, cell: (f32, f32)) -> f32` (the smaller of the two axes, at least 0.01).

- [x] **Step 1: Write failing tests**:
  - `a_fitted_terminal_names_its_pc_in_the_header`: the label's last text part is ` · Sized for laptop`; with no other label it is `Sized for laptop`, tone `Running`; gone after `take_back_size`; absent when the wish does not make it smaller than the layout.
  - `card_scale_fits_both_axes`: an 800 x 400 area, 10 x 20 cells: 160 x 20 gives 0.5 (the height alone would give 1.0); 80 x 40 gives 0.5.
- [x] **Step 2: Run** `cargo test -p noriba-gui --lib`; expect these to fail.
- [x] **Step 3: Implement**, including the gallery sample.
- [x] **Step 4: Verify**: the same command, `cargo test -p noriba-gallery`, both checks, fmt. The gallery page changes, so Gate 1 needs a bless on both OSes (not here).
- [x] **Step 5: Commit, push, post the review verdict to the PR**
  Commit: `feat(gui): name the PC a terminal is sized for in its header (#479)`

---

## Phase 3: End to end, documents, the look

### Task 8: Two and three PCs over loopback

**Files:** Create: `crates/noriba-gui/tests/remote_fit_e2e.rs` (the `Publisher` / `viewer` pattern of `remote_view_e2e.rs`, two `App`s over loopback)

- [ ] **Step 1: Write the tests**:
  - `selecting_shrinks_and_a_host_key_restores`: host layout larger than the viewer's; after selecting, the host session and the viewer's `RemoteTerminal.cols/lines` equal the viewer's grid and `remote_scale` is 1.0; a key on the host brings the layout size back.
  - `a_woken_viewer_does_not_steal_the_size`: fit, cut the connection, a host key, reconnect -> still the layout size; a scroll on the viewer then fits it.
  - `the_last_of_two_viewers_wins`.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --test remote_fit_e2e`; expect PASS. A failure here is a bug in Tasks 3-6: fix it there, with a unit test.
- [ ] **Step 3: Commit, push, post the review verdict to the PR**
  Commit: `test(gui): cover fitting a remote terminal across two and three PCs (#479)`

### Task 9: ADR, rules, guides and the QA manifest

**Files:**
- Create: `docs/adr/0053-last-operating-pc-sizes-a-terminal.md` (format of `docs/adr/README.md`; alternatives B, C and local re-wrapping from spec section 3)
- Modify: `docs/adr/README.md` (index), `docs/adr/0003-*.md` and `0004-*.md` ("Later changes", dated 2027-01-02, and the Status lines), `.agents/rules/invariants.md` section 13 (frame and gate, slots and grace, last operator, Phase A order, the 200 ms interval, which entry points count as a person, `Wants` -> `Fit` -> `Input`), `docs/security/threat-model.md` (what a passcode holder can do: change a shared terminal's size, within its layout), `docs/guide/en/messaging.md` section 8 (a new subsection: when the size changes, `Sized for`, the first click, up to about 25 s after a PC vanishes, both PCs need 1.2.0), `docs/qa/messaging.toml`

- [ ] **Step 1: Write the documents** in plain English.
- [ ] **Step 2: Register QA items** from `MSG-211` on, `introduced = "v1.2.0"`, both OSes: one `auto` item each for the wire, the slots, the host size, the owner's take-back, the viewer's sending, the label and preview, and the e2e; list every test of Tasks 2-8. Add one `manual` item with the steps of Task 10.
- [ ] **Step 3: Run** `cargo xtask qa lint`; expect no errors.
- [ ] **Step 4: Commit, push, post the review verdict to the PR**
  Commit: `docs: describe sizing a remote terminal for the PC in use (#479)`

### Task 10: Look at it on the real PCs (needs 洋一郎さん)

Each PC runs the branch build with its own throwaway profile: `NORIBA_DEV_PROFILE=<absolute folder> cargo run -p noriba-gui`, same project name and passcode. Every PC needs this branch.

- [ ] **Step 1**: On the 4K PC, run Claude Code in a joined, maximized terminal. Select it on the laptop. Expected: within about a second it is redrawn at the normal text size and fills the laptop; the 4K PC shows it centred with `Sized for <laptop>`.
- [ ] **Step 2**: Scroll, reply and use the arrow keys from the laptop. Expected: as before this change, without jumping back to the live end.
- [ ] **Step 3**: Click once on the 4K PC. Expected: full size again, nothing selected. Scroll on the laptop: fitted again.
- [ ] **Step 4**: Step quickly through several remote terminals. Expected: only the one you stop on changes.
- [ ] **Step 5**: Put the laptop to sleep, use the 4K PC, wake the laptop without touching noriba. Expected: the 4K PC keeps its size. Repeat without using the 4K PC: its size comes back within about 25 s.
- [ ] **Step 6**: Minimize the 4K PC's window and select the terminal on the laptop. Expected: it is still fitted.
- [ ] **Step 7**: Repeat steps 1-3 with Antigravity CLI, with the MacBook Pro as the viewer, and with the MacBook Pro as the host seen from the 4K PC (expected there: the size does not change).
- [ ] **Step 8**: Record the results in the PR. Then the whole-branch review against the security audit criteria above, and `noriba-doc-sync`.
